use alloc::{borrow::Cow, sync::Arc};
use core::sync::atomic::{AtomicBool, Ordering};
use std::{
    collections::HashSet,
    io::{self, Write},
    path::PathBuf,
    sync::{Mutex, mpsc::SyncSender},
};

use anyhow::Result;
use directories::UserDirs;
use ql_zmq::{
    ColorChoice,
    console::{Knowledge, SessionFiles},
    quake_colors::{ql_rgb, split_ql_colors},
    with_timestamp,
};
use reedline::{
    ColumnarMenu, Completer, CompletionResult, DefaultHinter, Emacs, ExternalPrinter,
    FileBackedHistory, History, HistoryItem, KeyCode, KeyModifiers, MenuBuilder, Prompt,
    PromptEditMode, PromptHistorySearch, Reedline, ReedlineEvent, ReedlineMenu, SearchDirection,
    SearchQuery, Signal, Span, Suggestion, default_emacs_keybindings,
};
use termcolor::{Buffer, Color, ColorSpec, WriteColor};
use tokio::{
    sync::mpsc::{UnboundedReceiver, UnboundedSender},
    task,
};
use tokio_util::sync::CancellationToken;

use crate::cmd_line::CommandLineOptions;

/// The history, newest entry first, shared between the editor loop and the completer.
type SharedHistory = Arc<Mutex<Vec<String>>>;

/// The files of the session that the options describe.
pub(crate) fn session_files(options: &CommandLineOptions) -> SessionFiles {
    SessionFiles::of_zmq_tools(options.host.clone(), options.profile.clone())
}

struct ServerCompleter {
    session: SessionFiles,
    history: SharedHistory,
}

impl Completer for ServerCompleter {
    fn complete(&mut self, line: &str, pos: usize) -> CompletionResult {
        let typed = line.get(..pos).unwrap_or(line);
        let history = self
            .history
            .lock()
            .map(|history| history.clone())
            .unwrap_or_default();
        let completion = Knowledge::load(core::slice::from_ref(&self.session))
            .complete(typed, history.iter().map(String::as_str));
        let span = Span::new(completion.start, pos);

        let suggestions: Vec<Suggestion> = completion
            .suggestions
            .into_iter()
            .map(|found| Suggestion {
                value: found.value,
                display_override: found.display,
                description: found.description,
                span,
                ..Suggestion::default()
            })
            .collect();
        CompletionResult::fresh(suggestions)
    }
}

struct EmptyPrompt;

impl Prompt for EmptyPrompt {
    fn render_prompt_left(&self) -> Cow<'_, str> {
        Cow::Borrowed("")
    }

    fn render_prompt_right(&self) -> Cow<'_, str> {
        Cow::Borrowed("")
    }

    fn render_prompt_indicator(&self, _prompt_mode: PromptEditMode) -> Cow<'_, str> {
        Cow::Borrowed("")
    }

    fn render_prompt_multiline_indicator(&self) -> Cow<'_, str> {
        Cow::Borrowed("")
    }

    fn render_prompt_history_search_indicator(
        &self,
        _history_search: PromptHistorySearch,
    ) -> Cow<'_, str> {
        Cow::Borrowed("")
    }
}

fn ql_color(code: &str) -> Color {
    ql_rgb(code).map_or(Color::Black, |(red, green, blue)| {
        Color::Rgb(red, green, blue)
    })
}

fn write_formatted_ql_colors(buffer: &mut Buffer, text: &str) -> Result<()> {
    let stripped_msg = text.strip_prefix("broadcast: ").unwrap_or(text).trim_end();

    let stripped_text = stripped_msg
        .strip_prefix("print \"")
        .map_or(stripped_msg, |printed_text| {
            printed_text.trim_end_matches(['\"', '\n'])
        });

    let ql_colors = split_ql_colors(stripped_text);
    ql_colors.into_iter().try_for_each(|(color, substr)| {
        let mut color_spec = ColorSpec::new();
        match color {
            "reset" => color_spec.set_reset(true),
            code => color_spec.set_fg(Some(ql_color(code))),
        };

        buffer.set_color(&color_spec)?;
        write!(buffer, "{substr}")
    })?;
    buffer.set_color(ColorSpec::new().set_reset(true))?;

    Ok(())
}

fn get_history_file(session: &SessionFiles) -> Option<PathBuf> {
    UserDirs::new().map(|user_dirs| {
        let mut home_dir = user_dirs.home_dir().to_path_buf();
        match session.host_slug() {
            None => home_dir.push(".ql_zmq_rcon.history"),
            Some(slug) => home_dir.push(format!(".ql_zmq_rcon-{slug}.history")),
        }
        home_dir
    })
}
/// Entries of the history file that the editor keeps.
const HISTORY_SIZE: usize = 1000;

/// The history entries, newest first.
fn history_lines(history: &dyn History) -> Vec<String> {
    history
        .search(SearchQuery::everything(SearchDirection::Backward, None))
        .map(|items| items.into_iter().map(|item| item.command_line).collect())
        .unwrap_or_default()
}

/// Keeps only the newest entry of each command, so that a command shows up once in the history. The file history
/// cannot delete single entries, so it is cleared and written again, and only if there is a duplicate.
fn deduplicate_history(history: &mut dyn History) {
    let newest_first = history_lines(history);
    let mut seen = HashSet::new();
    let mut unique: Vec<String> = newest_first
        .iter()
        .filter(|line| seen.insert(line.as_str()))
        .cloned()
        .collect();
    if unique.len() == newest_first.len() {
        return;
    }

    unique.reverse();
    let _ = history.clear();
    for line in unique {
        let _ = history.save(HistoryItem::from_command_line(line));
    }
    let _ = history.sync();
}

fn line_editor(
    history_file: Option<PathBuf>,
    session: &SessionFiles,
    printer: ExternalPrinter<String>,
    break_signal: Arc<AtomicBool>,
) -> Result<(Reedline, SharedHistory)> {
    let history: Box<dyn History> = match history_file {
        Some(file) => Box::new(FileBackedHistory::with_file(HISTORY_SIZE, file)?),
        None => Box::new(FileBackedHistory::new(HISTORY_SIZE)?),
    };

    Ok(editor_with_history(history, session, printer, break_signal))
}

fn editor_with_history(
    mut history: Box<dyn History>,
    session: &SessionFiles,
    printer: ExternalPrinter<String>,
    break_signal: Arc<AtomicBool>,
) -> (Reedline, SharedHistory) {
    deduplicate_history(history.as_mut());
    let shared_history: SharedHistory = Arc::new(Mutex::new(history_lines(history.as_ref())));

    let mut keybindings = default_emacs_keybindings();
    keybindings.add_binding(
        KeyModifiers::NONE,
        KeyCode::Tab,
        ReedlineEvent::UntilFound(vec![
            ReedlineEvent::Menu("completion_menu".to_string()),
            ReedlineEvent::MenuNext,
        ]),
    );

    let completer = ServerCompleter {
        session: session.clone(),
        history: Arc::clone(&shared_history),
    };
    let menu = ColumnarMenu::default()
        .with_name("completion_menu")
        .with_columns(1);

    let editor = Reedline::create()
        .with_history(history)
        .with_completer(Box::new(completer))
        .with_menu(ReedlineMenu::EngineCompleter(Box::new(menu)))
        .with_hinter(Box::new(
            DefaultHinter::default().with_style(reedline::Color::DarkGray.normal()),
        ))
        .with_edit_mode(Box::new(Emacs::new(keybindings)))
        .with_external_printer(printer)
        .with_break_signal(break_signal);

    (editor, shared_history)
}

fn terminal_buffer(color_choice: ColorChoice) -> Buffer {
    if color_choice.enabled() {
        Buffer::ansi()
    } else {
        Buffer::no_color()
    }
}

async fn display_lines(
    printer: &SyncSender<String>,
    color: ColorChoice,
    timestamp: bool,
    mut display_receiver: UnboundedReceiver<String>,
) -> Result<()> {
    while let Some(line) = display_receiver.recv().await {
        let mut buffer = terminal_buffer(color);
        write_formatted_ql_colors(&mut buffer, &with_timestamp(line, timestamp))?;
        let text = String::from_utf8(buffer.into_inner())
            .expect("the buffer only receives text that was written as str");
        if printer.send(text).is_err() {
            break;
        }
    }

    Ok(())
}

/// Shows every received line at once and reads the input on a blocking thread, so the idle terminal costs no CPU.
pub(crate) async fn run_terminal(
    args: CommandLineOptions,
    zmq_sender: UnboundedSender<String>,
    display_receiver: UnboundedReceiver<String>,
    running: &CancellationToken,
) -> Result<()> {
    let printer = ExternalPrinter::default();
    let break_signal = Arc::new(AtomicBool::new(false));
    let output = printer.sender();
    let session = session_files(&args);
    let (editor, history) = line_editor(
        get_history_file(&session),
        &session,
        printer,
        Arc::clone(&break_signal),
    )?;

    let reader_running = running.clone();
    let reader =
        task::spawn_blocking(move || read_input(editor, &history, zmq_sender, &reader_running));

    let displayed = display_lines(&output, args.color, args.timestamp, display_receiver).await;
    running.cancel();
    break_signal.store(true, Ordering::Release);

    reader.await??;
    displayed
}

/// What the input loop does with what the editor returned.
#[derive(Debug, PartialEq, Eq)]
enum Step {
    /// Remember the line and send it to the server.
    Send(String),
    Skip,
    Stop,
}

fn step_for(signal: Signal) -> Step {
    match signal {
        Signal::Success(line) if line.is_empty() => Step::Skip,
        Signal::Success(line) => Step::Send(line),
        Signal::CtrlC(typed) if !typed.is_empty() => Step::Skip,
        Signal::CtrlC(_) | Signal::CtrlD => Step::Stop,
        _ => Step::Skip,
    }
}

fn is_exit(line: &str) -> bool {
    line.trim().eq_ignore_ascii_case("exit")
}

/// Writes the history to its file, keeps each command once and hands the lines to the completer.
fn refresh_history(history: &mut dyn History, shared_history: &SharedHistory) -> io::Result<()> {
    history.sync()?;
    deduplicate_history(history);
    if let Ok(mut shared) = shared_history.lock() {
        *shared = history_lines(history);
    }

    Ok(())
}

/// What the input loop needs from the line editor.
trait LineSource {
    fn read_line(&mut self) -> io::Result<Signal>;
    fn history_mut(&mut self) -> &mut dyn History;
}

impl LineSource for Reedline {
    fn read_line(&mut self) -> io::Result<Signal> {
        Self::read_line(self, &EmptyPrompt)
    }

    fn history_mut(&mut self) -> &mut dyn History {
        Self::history_mut(self)
    }
}

fn read_input(
    mut editor: impl LineSource,
    shared_history: &SharedHistory,
    zmq_sender: UnboundedSender<String>,
    running: &CancellationToken,
) -> Result<()> {
    while !running.is_cancelled() {
        let signal = editor.read_line()?;
        if running.is_cancelled() {
            break;
        }

        match step_for(signal) {
            Step::Skip => {}
            Step::Stop => break,
            Step::Send(line) => {
                refresh_history(editor.history_mut(), shared_history)?;
                if is_exit(&line) || zmq_sender.send(line).is_err() {
                    break;
                }
            }
        }
    }

    drop(zmq_sender);
    running.cancel();

    Ok(())
}

#[cfg(test)]
mod line_editor_tests {
    use alloc::{collections::VecDeque, sync::Arc};
    use core::sync::atomic::AtomicBool;
    use std::{fs, io, path::PathBuf, sync::mpsc::sync_channel};

    use ql_zmq::{ColorChoice, console::SessionFiles};
    use reedline::{
        Completer, ExternalPrinter, FileBackedHistory, History, HistoryItem, Prompt,
        PromptEditMode, PromptHistorySearch, PromptHistorySearchStatus, Signal, Span,
    };
    use termcolor::{Buffer, WriteColor};
    use tokio::sync::mpsc::unbounded_channel;
    use tokio_util::sync::CancellationToken;

    use super::{
        CommandLineOptions, EmptyPrompt, LineSource, ServerCompleter, SharedHistory, Step,
        deduplicate_history, display_lines, editor_with_history, get_history_file, history_lines,
        is_exit, line_editor, read_input, refresh_history, session_files, step_for,
        terminal_buffer, write_formatted_ql_colors,
    };

    fn rendered(buffer: Buffer) -> String {
        String::from_utf8(buffer.into_inner()).expect("the output is valid UTF-8")
    }

    fn plain(text: &str) -> String {
        let mut buffer = Buffer::no_color();
        write_formatted_ql_colors(&mut buffer, text).expect("writing to a buffer works");
        rendered(buffer)
    }

    #[test]
    fn colored_text_loses_its_quake_color_codes() {
        assert_eq!(plain("^1red ^2green"), "red green");
    }

    #[test]
    fn broadcast_prefix_and_print_wrapper_are_removed() {
        assert_eq!(plain("broadcast: print \"^3hello\n\""), "hello");
        assert_eq!(plain("print \"plain text\""), "plain text");
    }

    #[test]
    fn ansi_buffers_contain_escape_sequences() {
        let mut buffer = Buffer::ansi();
        write_formatted_ql_colors(&mut buffer, "^1red").expect("writing to a buffer works");

        let output = rendered(buffer);
        assert!(
            output.contains("\u{1b}[") && output.contains("red"),
            "{output:?}"
        );
    }

    #[test]
    fn color_codes_have_the_rgb_values_of_the_guide() {
        let mut buffer = Buffer::ansi();
        write_formatted_ql_colors(&mut buffer, "^1red^6pink").expect("writing to a buffer works");

        let output = rendered(buffer);
        assert!(output.contains("38;2;255;0;0m"), "{output:?}");
        assert!(output.contains("38;2;255;0;255m"), "{output:?}");
    }

    #[test]
    fn all_color_codes_are_rendered() {
        for code in 0..=7 {
            let mut buffer = Buffer::ansi();
            write_formatted_ql_colors(&mut buffer, &format!("^{code}x"))
                .expect("writing to a buffer works");

            assert!(rendered(buffer).contains('x'));
        }
    }

    #[test]
    fn terminal_buffer_follows_the_color_choice() {
        assert!(!terminal_buffer(ColorChoice::Never).supports_color());
        assert!(terminal_buffer(ColorChoice::Always).supports_color());
    }

    #[test]
    fn terminal_buffer_with_auto_does_not_color_without_a_terminal() {
        assert!(!terminal_buffer(ColorChoice::Auto).supports_color());
    }

    #[test]
    fn the_completer_replaces_the_word_before_the_cursor() {
        let mut completer = ServerCompleter {
            session: SessionFiles::default(),
            history: SharedHistory::default(),
        };

        let result = completer.complete("g_gametype 4", 12);

        assert!(!result.suggestions().is_empty());
        assert!(
            result
                .suggestions()
                .iter()
                .all(|suggestion| suggestion.span == Span::new(11, 12))
        );
    }

    #[test]
    fn history_file_depends_on_the_host() {
        let tcp =
            CommandLineOptions::try_parse_from(["ql_rcon", "--host", "tcp://192.0.2.1:27961"])
                .expect("the options are valid");
        let ipc = CommandLineOptions::try_parse_from(["ql_rcon", "--host", "ipc:///tmp/ql"])
            .expect("the options are valid");

        let tcp_file = get_history_file(&session_files(&tcp)).expect("a home directory is set");
        let ipc_file = get_history_file(&session_files(&ipc)).expect("a home directory is set");

        assert_eq!(
            tcp_file.file_name().and_then(|name| name.to_str()),
            Some(".ql_zmq_rcon-192_0_2_1_27961.history")
        );
        assert_eq!(
            ipc_file.file_name().and_then(|name| name.to_str()),
            Some(".ql_zmq_rcon.history")
        );
    }

    fn temp_dir(test: &str) -> PathBuf {
        std::env::temp_dir().join(format!("ql_rcon_line_editor_{test}_{}", std::process::id()))
    }

    #[test]
    fn the_prompt_shows_nothing() {
        let prompt = EmptyPrompt;

        assert_eq!(prompt.render_prompt_left(), "");
        assert_eq!(prompt.render_prompt_right(), "");
        assert_eq!(prompt.render_prompt_indicator(PromptEditMode::Default), "");
        assert_eq!(prompt.render_prompt_multiline_indicator(), "");
        assert_eq!(
            prompt.render_prompt_history_search_indicator(PromptHistorySearch::new(
                PromptHistorySearchStatus::Passing,
                String::new()
            )),
            ""
        );
    }

    #[test]
    fn the_history_lines_come_newest_first() {
        let mut history = FileBackedHistory::new(10).expect("could not create the history");
        for line in ["first", "second", "third"] {
            history
                .save(HistoryItem::from_command_line(line))
                .expect("could not save the entry");
        }

        assert_eq!(history_lines(&history), ["third", "second", "first"]);
    }

    fn saved(history: &mut FileBackedHistory, lines: &[&str]) {
        for line in lines {
            history
                .save(HistoryItem::from_command_line(*line))
                .expect("could not save the entry");
        }
    }

    #[test]
    fn a_command_keeps_only_its_newest_entry_in_the_history() {
        let mut history = FileBackedHistory::new(10).expect("could not create the history");
        saved(&mut history, &["a", "b", "a", "c", "b"]);

        deduplicate_history(&mut history);

        assert_eq!(history_lines(&history), ["b", "c", "a"]);
    }

    #[test]
    fn a_history_without_duplicates_stays_as_it_is() {
        let mut history = FileBackedHistory::new(10).expect("could not create the history");
        saved(&mut history, &["a", "b", "c"]);

        deduplicate_history(&mut history);

        assert_eq!(history_lines(&history), ["c", "b", "a"]);
    }

    #[test]
    fn the_history_file_loses_its_duplicates_when_it_is_loaded() {
        let dir = temp_dir("history");
        fs::create_dir_all(&dir).expect("could not create the directory");
        let file = dir.join("history");
        let mut history =
            FileBackedHistory::with_file(10, file.clone()).expect("could not open the history");
        saved(&mut history, &["a", "b", "a", "c", "b"]);
        history.sync().expect("could not write the history");
        drop(history);

        let mut reloaded =
            FileBackedHistory::with_file(10, file.clone()).expect("could not open the history");
        deduplicate_history(&mut reloaded);
        drop(reloaded);

        let reread = FileBackedHistory::with_file(10, file).expect("could not open the history");
        assert_eq!(history_lines(&reread), ["b", "c", "a"]);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn the_editor_starts_with_the_history_of_each_command_once() {
        let mut history = FileBackedHistory::new(10).expect("could not create the history");
        saved(&mut history, &["a", "b", "a"]);

        let (editor, shared) = editor_with_history(
            Box::new(history),
            &SessionFiles::default(),
            ExternalPrinter::default(),
            Arc::new(AtomicBool::new(false)),
        );

        assert_eq!(
            *shared.lock().expect("the history is not poisoned"),
            ["a", "b"]
        );
        assert_eq!(history_lines(editor.history()), ["a", "b"]);
    }

    #[test]
    fn the_signals_of_the_editor_become_steps_of_the_input_loop() {
        assert_eq!(
            step_for(Signal::Success("map x".to_string())),
            Step::Send("map x".to_string())
        );
        assert_eq!(step_for(Signal::Success(String::new())), Step::Skip);
        assert_eq!(step_for(Signal::CtrlC("typed".to_string())), Step::Skip);
        assert_eq!(step_for(Signal::CtrlC(String::new())), Step::Stop);
        assert_eq!(step_for(Signal::CtrlD), Step::Stop);
    }

    #[test]
    fn an_external_break_does_not_send_or_stop() {
        assert_eq!(
            step_for(Signal::ExternalBreak("typed".to_string())),
            Step::Skip
        );
    }

    #[test]
    fn exit_is_recognized_regardless_of_case_and_spaces() {
        assert!(is_exit(" EXIT "));
        assert!(!is_exit("exit now"));
    }

    #[test]
    fn a_sent_line_updates_the_history_file_and_the_completer() {
        let dir = temp_dir("refresh");
        fs::create_dir_all(&dir).expect("could not create the directory");
        let file = dir.join("history");
        let mut history =
            FileBackedHistory::with_file(10, file.clone()).expect("could not open the history");
        saved(&mut history, &["a", "b", "a"]);
        let shared = SharedHistory::default();

        refresh_history(&mut history, &shared).expect("could not refresh the history");

        assert_eq!(
            *shared.lock().expect("the history is not poisoned"),
            ["a", "b"]
        );
        drop(history);
        let reread = FileBackedHistory::with_file(10, file).expect("could not open the history");
        assert_eq!(history_lines(&reread), ["a", "b"]);
        let _ = fs::remove_dir_all(dir);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn received_lines_reach_the_printer_with_their_colors_removed() {
        let (printer, output) = sync_channel(8);
        let (sender, receiver) = unbounded_channel();
        sender
            .send("^1red".to_string())
            .expect("the receiver is open");
        drop(sender);

        display_lines(&printer, ColorChoice::Never, false, receiver)
            .await
            .expect("could not display the lines");

        assert_eq!(output.try_iter().collect::<Vec<_>>(), ["red"]);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn received_lines_get_the_time_in_front_when_asked_for() {
        let (printer, output) = sync_channel(8);
        let (sender, receiver) = unbounded_channel();
        sender
            .send("^1red".to_string())
            .expect("the receiver is open");
        drop(sender);

        display_lines(&printer, ColorChoice::Never, true, receiver)
            .await
            .expect("could not display the lines");

        let lines = output.try_iter().collect::<Vec<_>>();
        assert_eq!(lines.len(), 1);
        assert!(lines[0].ends_with(" red"), "{lines:?}");
        assert_eq!(lines[0].len(), "00:00:00 red".len());
    }

    #[tokio::test(flavor = "current_thread")]
    async fn displaying_stops_when_the_printer_is_gone() {
        let (printer, output) = sync_channel(8);
        let (sender, receiver) = unbounded_channel();
        sender
            .send("line".to_string())
            .expect("the receiver is open");
        drop(output);

        let result = display_lines(&printer, ColorChoice::Never, false, receiver).await;

        assert!(result.is_ok());
    }

    #[test]
    fn the_editor_keeps_its_history_in_the_given_file() {
        let dir = temp_dir("editor");
        fs::create_dir_all(&dir).expect("could not create the directory");
        let file = dir.join("history");
        fs::write(&file, "a\nb\na\n").expect("could not write the history");

        let (_, shared) = line_editor(
            Some(file),
            &SessionFiles::default(),
            ExternalPrinter::default(),
            Arc::new(AtomicBool::new(false)),
        )
        .expect("could not create the editor");

        assert_eq!(
            *shared.lock().expect("the history is not poisoned"),
            ["a", "b"]
        );
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn without_a_file_the_history_starts_empty() {
        let (editor, shared) = line_editor(
            None,
            &SessionFiles::default(),
            ExternalPrinter::default(),
            Arc::new(AtomicBool::new(false)),
        )
        .expect("could not create the editor");

        assert!(
            shared
                .lock()
                .expect("the history is not poisoned")
                .is_empty()
        );
        assert!(history_lines(editor.history()).is_empty());
    }

    /// Hands out the given signals, then an error as a terminal that went away would.
    struct Scripted {
        signals: VecDeque<Signal>,
        history: FileBackedHistory,
        cancel_on_read: Option<CancellationToken>,
    }

    impl Scripted {
        fn new(signals: impl IntoIterator<Item = Signal>) -> Self {
            Self {
                signals: signals.into_iter().collect(),
                history: FileBackedHistory::new(10).expect("could not create the history"),
                cancel_on_read: None,
            }
        }
    }

    impl LineSource for Scripted {
        fn read_line(&mut self) -> io::Result<Signal> {
            if let Some(running) = &self.cancel_on_read {
                running.cancel();
            }
            let signal = self
                .signals
                .pop_front()
                .ok_or_else(|| io::Error::from(io::ErrorKind::BrokenPipe))?;
            if let Signal::Success(line) = &signal
                && !line.is_empty()
            {
                self.history
                    .save(HistoryItem::from_command_line(line.clone()))
                    .expect("the history takes the line");
            }
            Ok(signal)
        }

        fn history_mut(&mut self) -> &mut dyn History {
            &mut self.history
        }
    }

    fn success(line: &str) -> Signal {
        Signal::Success(line.to_string())
    }

    #[test]
    fn typed_lines_are_sent_until_ctrl_d() {
        let (sender, mut receiver) = unbounded_channel();
        let shared = SharedHistory::default();
        let running = CancellationToken::new();
        let editor = Scripted::new([
            success("status"),
            success(""),
            Signal::CtrlC("half typed".to_string()),
            success("map campgrounds"),
            Signal::CtrlD,
            success("never read"),
        ]);

        read_input(editor, &shared, sender, &running).expect("the input loop ends cleanly");

        let mut sent = Vec::new();
        while let Ok(line) = receiver.try_recv() {
            sent.push(line);
        }
        assert_eq!(sent, ["status", "map campgrounds"]);
        assert!(receiver.is_closed());
        assert!(running.is_cancelled());
        assert_eq!(
            *shared.lock().expect("the history is not poisoned"),
            ["map campgrounds", "status"]
        );
    }

    #[test]
    fn exit_ends_the_session_without_reaching_the_server() {
        let (sender, mut receiver) = unbounded_channel();
        let running = CancellationToken::new();

        read_input(
            Scripted::new([success(" Exit "), success("status")]),
            &SharedHistory::default(),
            sender,
            &running,
        )
        .expect("the input loop ends cleanly");

        assert!(receiver.try_recv().is_err());
        assert!(running.is_cancelled());
    }

    #[test]
    fn the_input_ends_when_the_connection_is_gone() {
        let (sender, receiver) = unbounded_channel();
        drop(receiver);
        let running = CancellationToken::new();

        read_input(
            Scripted::new([success("status"), success("never read")]),
            &SharedHistory::default(),
            sender,
            &running,
        )
        .expect("the input loop ends cleanly");

        assert!(running.is_cancelled());
    }

    #[test]
    fn a_line_read_after_the_end_is_not_sent() {
        let (sender, mut receiver) = unbounded_channel();
        let running = CancellationToken::new();
        let mut editor = Scripted::new([success("status")]);
        editor.cancel_on_read = Some(running.clone());

        read_input(editor, &SharedHistory::default(), sender, &running)
            .expect("the input loop ends cleanly");

        assert!(receiver.try_recv().is_err());
    }

    #[test]
    fn a_failing_terminal_is_an_error() {
        let (sender, _receiver) = unbounded_channel();

        let result = read_input(
            Scripted::new([]),
            &SharedHistory::default(),
            sender,
            &CancellationToken::new(),
        );

        assert!(result.is_err());
    }
}

//! The text of what the players get to see: how a message is cut into the lines the game shows,
//! and how it is made safe for a server command.

use alloc::borrow::Cow;
use core::mem;

use super::client_commands::ClientCommands;
use super::players::Players;

/// The longest message that goes out as one server command.
pub(crate) const MAX_MESSAGE_LENGTH: usize = 1000;

const LINE_LIMIT: usize = 100;
const LINE_DELIMITER: &str = " ";
const FULL_WIDTH_PERCENT: char = '\u{ff05}';
const DISPLAYED_COMMANDS: [&str; 4] = ["print", "chat", "tchat", "cp"];

/// The text for a command with a quoted argument, where a `"` would end the quote.
pub(crate) fn quoted_text(text: &str) -> String {
    text.replace('"', "＂")
}

/// The server treats a `%` in the text of a command as the start of a printf placeholder and does not
/// display the text. Commands that show text therefore get the full width percent sign instead.
pub(crate) fn without_percent_signs(cmd: &str) -> Cow<'_, str> {
    let shows_text = cmd
        .split_whitespace()
        .next()
        .is_some_and(|command| DISPLAYED_COMMANDS.contains(&command));
    if shows_text && cmd.contains('%') {
        Cow::Owned(cmd.replace('%', &FULL_WIDTH_PERCENT.to_string()))
    } else {
        Cow::Borrowed(cmd)
    }
}

/// Whether the byte is a digit from 0 to 7, which makes the caret before it a color tag.
pub(crate) fn is_color_tag_digit(byte: Option<&u8>) -> bool {
    byte.is_some_and(|digit| (b'0'..=b'7').contains(digit))
}

/// Returns the last color tag (a caret followed by a digit from 0 to 7) of a text.
pub(crate) fn last_color_tag(text: &str) -> Option<&str> {
    text.rmatch_indices('^').find_map(|(caret, _)| {
        is_color_tag_digit(text.as_bytes().get(caret + 1)).then(|| &text[caret..caret + 2])
    })
}

/// Sends the server command to one client, `false` if the slot has no client that is in the game.
/// Commands that show text get their percent signs replaced.
pub(crate) fn send_to_active_client(
    players: &dyn Players,
    client_commands: &dyn ClientCommands,
    client_id: i32,
    command: &str,
) -> bool {
    players
        .client(client_id)
        .is_some_and(|client| client.is_active())
        && client_commands
            .send_server_command(Some(client_id), without_percent_signs(command).as_ref())
}

/// Splits the text into its lines, and the lines that are longer than `limit` at the delimiter.
pub(crate) fn split_long_lines(msg: &str, limit: usize, delimiter: &str) -> Vec<String> {
    msg.split('\n')
        .flat_map(|line| split_line(line, limit, delimiter))
        .collect()
}

fn split_line(line: &str, limit: usize, delimiter: &str) -> Vec<String> {
    if line.len() <= limit {
        return vec![line.to_owned()];
    }
    let mut parts = vec![];
    let mut next = String::new();
    for item in line.split_inclusive(delimiter) {
        if next.len() + item.len() <= limit {
            next.push_str(item);
        } else {
            if !next.is_empty() {
                parts.push(mem::take(&mut next));
            }
            next = item.to_owned();
        }
    }
    if !next.is_empty() {
        parts.push(next);
    }
    parts
}

/// The messages a text becomes in a chat channel: quotes are apostrophes, long lines are split,
/// lines are put together again as far as one message holds them, and every message starts with the
/// color that the one before it ended with.
pub(crate) fn channel_messages(msg: &str, limit: usize, delimiter: &str) -> Vec<String> {
    let cleaned = msg.replace('"', "'");
    let mut joined: Vec<String> = Vec::new();
    for line in split_long_lines(&cleaned, limit, delimiter) {
        match joined.last_mut() {
            Some(last) if last.len() + 1 + line.len() <= MAX_MESSAGE_LENGTH => {
                last.push('\n');
                last.push_str(&line);
            }
            _ => joined.push(line),
        }
    }
    carry_colors(joined)
}

fn carry_colors(messages: Vec<String>) -> Vec<String> {
    let mut last_color = String::new();
    messages
        .into_iter()
        .map(|message| {
            let message = format!("{last_color}{message}");
            if let Some(color_tag) = last_color_tag(&message) {
                last_color = color_tag.to_owned();
            }
            message
        })
        .collect()
}

/// The server commands that show the text in the console and the chat of one player.
pub(crate) fn tell_commands(msg: &str) -> Vec<String> {
    channel_messages(msg, LINE_LIMIT, LINE_DELIMITER)
        .into_iter()
        .map(|message| format!("print \"{message}\n\"\n"))
        .collect()
}

/// The server command that shows the text in the middle of the screen of a player.
pub(crate) fn center_print_command(msg: &str) -> String {
    format!(r#"cp "{}""#, quoted_text(msg))
}

#[cfg(test)]
mod messages_tests {
    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use super::{
        MAX_MESSAGE_LENGTH, center_print_command, channel_messages, last_color_tag, quoted_text,
        send_to_active_client, split_long_lines, tell_commands, without_percent_signs,
    };
    use crate::domain::client_commands::ClientCall;
    use crate::domain::client_commands::memory::MemoryClientCommands;
    use crate::domain::players::memory::MemoryPlayers;
    use crate::domain::players::{CLIENT_ACTIVE, CLIENT_FREE, CLIENT_ZOMBIE};

    #[rstest]
    #[case(CLIENT_ACTIVE, true)]
    #[case(CLIENT_ZOMBIE, false)]
    #[case(CLIENT_FREE, false)]
    fn a_command_only_reaches_a_client_that_is_in_the_game(
        #[case] connection_state: i32,
        #[case] reached: bool,
    ) {
        let players = MemoryPlayers::default().with_client(3, connection_state, "", 0);
        let commands = MemoryClientCommands::default().with_client(3);

        let sent = send_to_active_client(&players, &commands, 3, "print \"100%\"");

        assert_eq!(sent, reached);
        let expected = if reached {
            vec![ClientCall::ServerCommand {
                client_id: Some(3),
                command: "print \"100％\"".to_owned(),
            }]
        } else {
            vec![]
        };
        assert_eq!(commands.calls(), expected);
    }

    #[test]
    fn a_command_does_not_reach_a_slot_without_a_client() {
        let players = MemoryPlayers::default();
        let commands = MemoryClientCommands::default();

        assert!(!send_to_active_client(&players, &commands, 3, "cp \"hi\""));
        assert_eq!(commands.calls(), []);
    }

    #[test]
    fn quoted_text_cannot_end_the_quote() {
        assert_eq!(quoted_text(r#"say "hi""#), "say ＂hi＂");
        assert_eq!(quoted_text("plain"), "plain");
    }

    #[rstest]
    #[case("print \"100% sure\n\"", "print \"100％ sure\n\"")]
    #[case("chat \"%s %d\"", "chat \"％s ％d\"")]
    #[case("tchat \"50%\"", "tchat \"50％\"")]
    #[case("cp \"%n\"", "cp \"％n\"")]
    #[case("print \"no placeholder\n\"", "print \"no placeholder\n\"")]
    #[case("cs 0 \"a%b\"", "cs 0 \"a%b\"")]
    #[case("clearSounds", "clearSounds")]
    #[case("", "")]
    fn percent_signs_are_replaced_only_in_commands_that_show_text(
        #[case] command: &str,
        #[case] expected: &str,
    ) {
        assert_eq!(without_percent_signs(command), expected);
    }

    #[rstest]
    #[case("plain", None)]
    #[case("^1red", Some("^1"))]
    #[case("^1red ^7white", Some("^7"))]
    #[case("^8not a color", None)]
    #[case("trailing ^", None)]
    fn the_last_color_tag_is_a_caret_and_a_digit_up_to_seven(
        #[case] text: &str,
        #[case] expected: Option<&str>,
    ) {
        assert_eq!(last_color_tag(text), expected);
    }

    #[rstest]
    #[case("short", 100, " ", &["short"])]
    #[case("asdf1 asdf2 asdf3 asdf4\nasdf5\nasdf6", 12, " ", &["asdf1 asdf2 ", "asdf3 asdf4", "asdf5", "asdf6"])]
    #[case("one;two;three", 6, ";", &["one;", "two;", "three"])]
    #[case("", 100, " ", &[""])]
    fn long_lines_are_split_at_the_delimiter(
        #[case] text: &str,
        #[case] limit: usize,
        #[case] delimiter: &str,
        #[case] expected: &[&str],
    ) {
        assert_eq!(split_long_lines(text, limit, delimiter), expected);
    }

    #[test]
    fn a_word_longer_than_the_limit_stays_whole() {
        assert_eq!(
            split_long_lines("short enormousword end", 8, " "),
            ["short ", "enormousword ", "end"]
        );
    }

    #[test]
    fn quotes_become_apostrophes_in_a_channel_message() {
        assert_eq!(channel_messages(r#"say "hi""#, 100, " "), ["say 'hi'"]);
    }

    #[test]
    fn lines_are_put_together_as_far_as_one_message_holds_them() {
        let line = "x".repeat(MAX_MESSAGE_LENGTH / 2 - 1);
        let text = format!("{line}\n{line}\n{line}");

        let messages = channel_messages(&text, MAX_MESSAGE_LENGTH, " ");

        assert_eq!(messages, [format!("{line}\n{line}"), line]);
    }

    #[test]
    fn short_lines_of_one_text_stay_in_one_message() {
        let messages = channel_messages("^1one two three four", 12, " ");

        assert_eq!(messages, ["^1one two \nthree four"]);
    }

    #[test]
    fn a_message_goes_on_with_the_color_the_one_before_ended_with() {
        let first = format!("^1{}", "x".repeat(600));
        let second = "y".repeat(600);

        let messages = channel_messages(&format!("{first}\n{second}"), 1000, " ");

        assert_eq!(messages, [first, format!("^1{second}")]);
    }

    #[test]
    fn a_tell_shows_each_message_in_the_console_of_the_player() {
        assert_eq!(tell_commands("hi there"), ["print \"hi there\n\"\n"]);
    }

    #[test]
    fn the_lines_of_a_short_tell_are_one_command() {
        let word = "w".repeat(60);

        assert_eq!(
            tell_commands(&format!("{word} {word}")),
            [format!("print \"{word} \n{word}\n\"\n")]
        );
    }

    #[test]
    fn a_tell_beyond_the_size_of_a_message_becomes_several_commands() {
        let first = "a".repeat(600);
        let second = "b".repeat(600);

        assert_eq!(
            tell_commands(&format!("{first}\n{second}")),
            [
                format!("print \"{first}\n\"\n"),
                format!("print \"{second}\n\"\n")
            ]
        );
    }

    #[test]
    fn the_center_print_quotes_the_text() {
        assert_eq!(center_print_command(r#"a "b""#), "cp \"a ＂b＂\"");
    }
}

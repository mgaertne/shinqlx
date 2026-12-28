//! The recordings of the matches, the plugin `demos`.
//!
//! Players ask to keep the recording of a match with `!request demo [reason]`, and admins see what
//! is recorded with `!demos [count]` and `!demostatus`. The answers go to the caller only and the
//! commands stay out of the chat. The cvar `qlx_demoRequestPermission` is the one of the Python
//! plugin, and `qlx_demoKeepRequestedDays` is the one of the recorder.

use alloc::sync::Arc;

use shinqlx_plugin_api::{
    Channel, CommandContext, CommandOutcome, CommandSpec, DemoRequest, DemoState, Host, Plugin,
    RecordedDemo,
};

use super::cvars;

const LISTED_BY_DEFAULT: usize = 10;
const MOST_LISTED: usize = 30;
const LISTING_PERMISSION: i32 = 4;
const DEFAULT_REQUEST_PERMISSION: i32 = 1;
const DEFAULT_KEEP_DAYS: i64 = 30;
const UNAVAILABLE: &str = "This server cannot record demos.";
const NOT_READABLE: &str = "The recordings could not be read.";

/// Replies to the caller only and keeps the command out of the chat.
fn tell_privately(context: &CommandContext<'_>, message: &str) -> CommandOutcome {
    if context.channel() == Channel::Console {
        context.reply(message);
    } else {
        let _ = context.host().tell(context.caller(), message);
    }
    CommandOutcome::StopAll
}

/// A console without an owner has no SteamID.
fn requester(context: &CommandContext<'_>) -> Option<u64> {
    context
        .host()
        .player(context.caller())
        .map(|player| player.steam_id)
        .filter(|&steam_id| steam_id != 0)
}

fn kept_notice(name: &str, running: bool, days: i64) -> String {
    let which = if running {
        "The running recording"
    } else {
        "Recording"
    };
    let duration = match days {
        ..=0 => String::new(),
        1 => " for ^61^7 day".to_owned(),
        days => format!(" for ^6{days}^7 days"),
    };
    format!("{which} ^6{name}^7 will be kept{duration}.")
}

/// `None` if the argument is not a positive number.
fn listing_limit(argument: Option<&str>) -> Option<usize> {
    argument.map_or(Some(LISTED_BY_DEFAULT), |text| {
        text.parse::<usize>()
            .ok()
            .filter(|&limit| limit > 0)
            .map(|limit| limit.min(MOST_LISTED))
    })
}

fn megabytes(bytes: u64) -> String {
    let tenths = bytes.saturating_mul(10).saturating_add(1 << 19) >> 20;
    format!("{}.{} MB", tenths / 10, tenths % 10)
}

/// The newest recordings first; `recordings` has the oldest first.
fn listing(recordings: &[RecordedDemo], current: Option<&str>, limit: usize) -> String {
    if recordings.is_empty() {
        return "There are no recordings.".to_owned();
    }
    let header = format!(
        "Showing {} of {} recordings, the newest first:",
        limit.min(recordings.len()),
        recordings.len()
    );
    core::iter::once(header)
        .chain(
            recordings
                .iter()
                .rev()
                .take(limit)
                .map(|recording| line(recording, current == Some(recording.name.as_str()))),
        )
        .collect::<Vec<_>>()
        .join("\n")
}

fn line(recording: &RecordedDemo, running: bool) -> String {
    let mut line = format!("^6{}^7 {}", recording.name, megabytes(recording.size));
    if running {
        line.push_str(", running");
    }
    if !recording.match_played {
        line.push_str(", no match");
    }
    if !recording.requests.is_empty() {
        if recording.requests.iter().all(|request| request.automatic) {
            line.push_str(", ^3requested by the review^7");
        } else {
            line.push_str(", ^3requested^7");
        }
        let reasons = recording
            .requests
            .iter()
            .map(|request: &DemoRequest| request.reason.as_str())
            .filter(|reason| !reason.is_empty())
            .collect::<Vec<_>>();
        if !reasons.is_empty() {
            line.push_str(&format!(": {}^7", reasons.join("; ")));
        }
    }
    line
}

fn totals(recordings: &[RecordedDemo]) -> String {
    let size = recordings.iter().map(|recording| recording.size).sum();
    let requested = recordings
        .iter()
        .filter(|recording| !recording.requests.is_empty())
        .count();
    format!(
        "Recordings: {}, {} in total, {requested} requested.",
        recordings.len(),
        megabytes(size)
    )
}

fn is_unavailable(host: &dyn Host) -> bool {
    host.demo_status().state == DemoState::Unavailable
}

fn request(context: &CommandContext<'_>) -> CommandOutcome {
    let [_, subject, reason @ ..] = context.words() else {
        return CommandOutcome::Usage;
    };
    if !subject.eq_ignore_ascii_case("demo") {
        return CommandOutcome::Usage;
    }
    let host = context.host();
    let status = host.demo_status();
    if status.state == DemoState::Unavailable {
        return tell_privately(context, UNAVAILABLE);
    }
    let message = match host.request_demo(requester(context), &reason.join(" ")) {
        Ok(Some(recording)) => {
            let running = status
                .current
                .is_some_and(|current| current.name == recording.name);
            let days = cvars::number(host, "qlx_demoKeepRequestedDays", DEFAULT_KEEP_DAYS);
            kept_notice(&recording.name, running, days)
        }
        Ok(None) => "There is no recording to keep.".to_owned(),
        Err(_) => NOT_READABLE.to_owned(),
    };
    tell_privately(context, &message)
}

fn demos(context: &CommandContext<'_>) -> CommandOutcome {
    let Some(limit) = listing_limit(context.words().get(1).copied()) else {
        return CommandOutcome::Usage;
    };
    let host = context.host();
    if is_unavailable(host) {
        return tell_privately(context, UNAVAILABLE);
    }
    let current = host.demo_status().current.map(|current| current.name);
    let message = host.recordings().map_or_else(
        |_| NOT_READABLE.to_owned(),
        |recordings| listing(&recordings, current.as_deref(), limit),
    );
    tell_privately(context, &message)
}

fn demostatus(context: &CommandContext<'_>) -> CommandOutcome {
    let host = context.host();
    let status = host.demo_status();
    let state = match status.state {
        DemoState::Disabled => "Demo recording is switched off (qlx_demoRecord 0).".to_owned(),
        DemoState::Waiting => "Demo recording is waiting for something to record.".to_owned(),
        DemoState::DiskFull => "Demo recording is paused, the disk is full.".to_owned(),
        DemoState::Recording => status.current.as_ref().map_or_else(
            || "Demo recording is running.".to_owned(),
            |current| {
                format!(
                    "Recording ^6{}^7 ({}, {} players).",
                    current.name,
                    megabytes(current.size),
                    current.players
                )
            },
        ),
        _ => return tell_privately(context, UNAVAILABLE),
    };
    let message = host.recordings().map_or_else(
        |_| NOT_READABLE.to_owned(),
        |recordings| format!("{state}\n{}", totals(&recordings)),
    );
    tell_privately(context, &message)
}

type Operation = fn(&CommandContext<'_>) -> CommandOutcome;

fn register(host: &dyn Host, name: &str, permission: i32, usage: &str, operation: Operation) {
    let spec = CommandSpec::new([name])
        .with_permission(permission)
        .with_usage(usage);
    let handler = move |context: &CommandContext<'_>| operation(context);
    if let Err(error) = host.register_command(spec, Arc::new(handler)) {
        let _ = host.print(&format!("demos: {error}\n"));
    }
}

/// Lets players ask to keep the recording of a match, and admins see what is recorded.
#[derive(Debug, Clone, Copy, Default)]
pub struct Demos;

impl Plugin for Demos {
    fn name(&self) -> &str {
        "demos"
    }

    fn init(&self, host: &dyn Host) {
        cvars::create(
            host,
            "qlx_demoRequestPermission",
            &DEFAULT_REQUEST_PERMISSION.to_string(),
        );
        let request_permission = cvars::number(
            host,
            "qlx_demoRequestPermission",
            DEFAULT_REQUEST_PERMISSION,
        );
        register(
            host,
            "request",
            request_permission,
            "demo [reason]",
            request,
        );
        register(host, "demos", LISTING_PERMISSION, "[count]", demos);
        register(host, "demostatus", LISTING_PERMISSION, "", demostatus);
    }
}

#[cfg(test)]
mod demos_tests {
    use pretty_assertions::assert_eq;
    use rstest::rstest;
    use shinqlx_plugin_api::testing::MemoryHost;
    use shinqlx_plugin_api::{
        Channel, ClientId, CommandOutcome, DemoRequest, DemoState, DemoStatus, PlayerInfo, Plugin,
        RecordedDemo, Team,
    };

    use super::{Demos, kept_notice, listing, listing_limit, megabytes, totals};

    const CALLER: ClientId = ClientId::new(3);

    fn recording(name: &str, size: u64, match_played: bool, reasons: &[&str]) -> RecordedDemo {
        reasons.iter().fold(
            RecordedDemo::new(name, size).with_match_played(match_played),
            |demo, reason| demo.with_request(DemoRequest::manual(*reason)),
        )
    }

    fn reviewed(name: &str, reasons: &[&str]) -> RecordedDemo {
        reasons.iter().fold(
            RecordedDemo::new(name, 0).with_match_played(true),
            |demo, reason| demo.with_request(DemoRequest::automatic(*reason)),
        )
    }

    fn server(status: DemoStatus, recordings: &[RecordedDemo]) -> MemoryHost {
        let host = MemoryHost::default()
            .with_cvar("qlx_demoKeepRequestedDays", "7")
            .with_player(PlayerInfo::new(
                CALLER,
                "^2caller",
                76_561_198_000_000_003,
                Team::Red,
            ))
            .with_demos(status, recordings);
        Demos.init(&host);
        host
    }

    fn told(host: &MemoryHost) -> Vec<String> {
        host.tells().into_iter().map(|(_, text)| text).collect()
    }

    fn run(host: &MemoryHost, message: &str) -> CommandOutcome {
        host.run_command(CALLER, Channel::Chat, message)
            .expect("the command should run")
            .outcome
    }

    #[test]
    fn the_listing_tells_when_only_the_review_asked() {
        let mut both = reviewed("both", &["rail"]);
        both.requests.push(DemoRequest::manual("aim"));
        let recordings = [reviewed("auto", &["rail"]), both];

        assert_eq!(
            listing(&recordings, None, 10),
            "Showing 2 of 2 recordings, the newest first:\n\
            ^6both^7 0.0 MB, ^3requested^7: rail; aim^7\n\
            ^6auto^7 0.0 MB, ^3requested by the review^7: rail^7"
        );
    }

    #[rstest]
    #[case(false, 30, "Recording ^6a^7 will be kept for ^630^7 days.")]
    #[case(true, 1, "The running recording ^6a^7 will be kept for ^61^7 day.")]
    #[case(false, 0, "Recording ^6a^7 will be kept.")]
    fn the_notice_tells_how_long_a_recording_is_kept(
        #[case] running: bool,
        #[case] days: i64,
        #[case] expected: &str,
    ) {
        assert_eq!(kept_notice("a", running, days), expected);
    }

    #[rstest]
    #[case(None, Some(10))]
    #[case(Some("3"), Some(3))]
    #[case(Some("500"), Some(30))]
    #[case(Some("0"), None)]
    #[case(Some("all"), None)]
    fn the_number_of_listed_recordings_is_limited(
        #[case] argument: Option<&str>,
        #[case] limit: Option<usize>,
    ) {
        assert_eq!(listing_limit(argument), limit);
    }

    #[rstest]
    #[case(0, "0.0 MB")]
    #[case(1_048_576, "1.0 MB")]
    #[case(1_572_864, "1.5 MB")]
    fn sizes_are_shown_in_megabytes(#[case] bytes: u64, #[case] expected: &str) {
        assert_eq!(megabytes(bytes), expected);
    }

    #[test]
    fn the_listing_starts_with_the_newest_recording() {
        let recordings = [
            recording("old", 1_048_576, true, &["aim", ""]),
            recording("middle", 0, true, &[""]),
            recording("new", 0, false, &[]),
        ];

        assert_eq!(
            listing(&recordings, Some("new"), 10),
            "Showing 3 of 3 recordings, the newest first:\n\
            ^6new^7 0.0 MB, running, no match\n\
            ^6middle^7 0.0 MB, ^3requested^7\n\
            ^6old^7 1.0 MB, ^3requested^7: aim^7"
        );
        assert_eq!(
            listing(&recordings, None, 1),
            "Showing 1 of 3 recordings, the newest first:\n^6new^7 0.0 MB, no match"
        );
        assert_eq!(listing(&[], None, 10), "There are no recordings.");
        assert_eq!(
            totals(&recordings),
            "Recordings: 3, 1.0 MB in total, 2 requested."
        );
    }

    #[test]
    fn the_plugin_registers_its_commands_with_the_permissions_of_the_python_plugin() {
        let host = server(DemoStatus::unavailable(), &[]);

        let commands = host.registered_commands();

        assert_eq!(
            commands
                .iter()
                .map(|command| (command.names[0].as_str(), command.permission))
                .collect::<Vec<_>>(),
            [("request", 1), ("demos", 4), ("demostatus", 4)]
        );
        assert_eq!(commands[0].usage, "demo [reason]");
        assert_eq!(commands[1].usage, "[count]");
    }

    #[test]
    fn the_permission_to_request_follows_the_cvar() {
        let host = MemoryHost::default().with_cvar("qlx_demoRequestPermission", "3");

        Demos.init(&host);

        assert_eq!(host.registered_commands()[0].permission, 3);
    }

    #[test]
    fn without_a_recorder_every_command_says_so() {
        let host = server(DemoStatus::unavailable(), &[]);

        for message in ["!request demo", "!demos", "!demostatus"] {
            assert_eq!(run(&host, message), CommandOutcome::StopAll, "{message}");
        }

        assert_eq!(told(&host), ["This server cannot record demos."; 3]);
        assert_eq!(host.demo_requests(), Vec::new());
    }

    #[test]
    fn the_running_recording_is_shown_and_kept() {
        let running = recording("20260101_100000_aerowalk", 0, false, &[]).with_players(0);
        let host = server(
            DemoStatus::new(DemoState::Recording, Some(running.clone())),
            &[running],
        );

        for message in ["!demostatus", "!request demo aim", "!demos 1"] {
            assert_eq!(run(&host, message), CommandOutcome::StopAll, "{message}");
        }

        assert_eq!(
            told(&host),
            [
                "Recording ^620260101_100000_aerowalk^7 (0.0 MB, 0 players).\n\
                Recordings: 1, 0.0 MB in total, 0 requested.",
                "The running recording ^620260101_100000_aerowalk^7 will be kept for ^67^7 days.",
                "Showing 1 of 1 recordings, the newest first:\n\
                ^620260101_100000_aerowalk^7 0.0 MB, running, no match",
            ]
        );
        assert_eq!(
            host.demo_requests(),
            [(Some(76_561_198_000_000_003), "aim".to_owned())]
        );
    }

    #[rstest]
    #[case(
        DemoState::Waiting,
        "Demo recording is waiting for something to record.\nRecordings: 0, 0.0 MB in total, 0 requested."
    )]
    #[case(
        DemoState::Disabled,
        "Demo recording is switched off (qlx_demoRecord 0).\nRecordings: 0, 0.0 MB in total, 0 requested."
    )]
    #[case(
        DemoState::DiskFull,
        "Demo recording is paused, the disk is full.\nRecordings: 0, 0.0 MB in total, 0 requested."
    )]
    #[case(
        DemoState::Recording,
        "Demo recording is running.\nRecordings: 0, 0.0 MB in total, 0 requested."
    )]
    fn the_status_tells_what_the_recorder_does(#[case] state: DemoState, #[case] expected: &str) {
        let host = server(DemoStatus::new(state, None), &[]);

        run(&host, "!demostatus");

        assert_eq!(told(&host), [expected]);
    }

    #[test]
    fn nothing_to_keep_and_nothing_to_list_are_said() {
        let host = server(DemoStatus::new(DemoState::Disabled, None), &[]);

        run(&host, "!request demo");
        run(&host, "!demos");

        assert_eq!(
            told(&host),
            ["There is no recording to keep.", "There are no recordings."]
        );
    }

    #[test]
    fn a_request_names_the_caller_and_the_reason() {
        let kept = recording("old", 0, true, &[]);
        let host = server(DemoStatus::new(DemoState::Waiting, None), &[kept]);

        run(&host, "!request demo what a rail");

        assert_eq!(
            host.demo_requests(),
            [(Some(76_561_198_000_000_003), "what a rail".to_owned())]
        );
        assert_eq!(
            told(&host),
            ["Recording ^6old^7 will be kept for ^67^7 days."]
        );
    }

    #[rstest]
    #[case("!request")]
    #[case("!request map")]
    #[case("!demos x")]
    #[case("!demos 0")]
    fn wrong_arguments_answer_with_the_usage(#[case] message: &str) {
        let host = server(DemoStatus::new(DemoState::Waiting, None), &[]);

        assert_eq!(run(&host, message), CommandOutcome::Usage);
        assert_eq!(told(&host), Vec::<String>::new());
    }

    #[test]
    fn the_console_gets_the_answer_in_its_channel() {
        let host = server(DemoStatus::new(DemoState::Disabled, None), &[]);

        let run = host
            .run_command(ClientId::new(-1), Channel::Console, "!demos")
            .expect("the command should run");

        assert_eq!(run.outcome, CommandOutcome::StopAll);
        assert_eq!(run.replies, ["There are no recordings."]);
        assert_eq!(told(&host), Vec::<String>::new());
    }

    #[test]
    fn a_recorder_that_cannot_be_read_is_told_to_the_caller() {
        let host = server(DemoStatus::new(DemoState::Waiting, None), &[]).with_demos_down();

        for message in ["!request demo", "!demos", "!demostatus"] {
            run(&host, message);
        }

        assert_eq!(told(&host), ["The recordings could not be read."; 3]);
    }
}

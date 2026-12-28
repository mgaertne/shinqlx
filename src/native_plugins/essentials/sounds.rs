//! The sounds of `essentials`: `!sound`, `!music`, `!stopsound`, `!stopmusic` and `!sounds`.
//!
//! A player who switched sounds off with `!sounds` neither hears what others play nor starts any.

use alloc::sync::Arc;

use shinqlx_plugin_api::{
    ClientId, CommandContext, CommandOutcome, CommandSpec, Host, HostError, PlayerInfo,
};

use super::actions::Command;
use super::{command_prefix, tell};
use crate::native_plugins::sounds;

fn caller_of(context: &CommandContext<'_>) -> Option<PlayerInfo> {
    context.host().player(context.caller())
}

fn tell_sounds_are_off(host: &dyn Host, caller: ClientId) {
    tell(
        host,
        caller,
        &format!(
            "Sounds are disabled. Use ^6{}sounds^7 to enable them again.",
            command_prefix(host)
        ),
    );
}

fn send_to_all(host: &dyn Host, command: &str) {
    for player in host.players() {
        let _ = host.send_server_command(player.client_id, command);
    }
}

/// Plays the sound for the caller and for everybody else who wants to hear sounds.
fn play(context: &CommandContext<'_>, command: &str, playable: fn(&str) -> bool) -> CommandOutcome {
    let Some(path) = context.words().get(1) else {
        return CommandOutcome::Usage;
    };
    let (host, caller_id) = (context.host(), context.caller());
    let Some(caller) = caller_of(context) else {
        return CommandOutcome::StopAll;
    };

    if !sounds::enabled(host, caller.steam_id) {
        tell_sounds_are_off(host, caller_id);
    } else if !playable(path) {
        tell(host, caller_id, "Invalid sound.");
    } else {
        let command = format!("{command} {path}");
        let _ = host.send_server_command(caller_id, &command);
        for other in host.players() {
            if other.client_id != caller_id && sounds::enabled(host, other.steam_id) {
                let _ = host.send_server_command(other.client_id, &command);
            }
        }
    }
    CommandOutcome::StopAll
}

fn stop(context: &CommandContext<'_>, command: &str) -> CommandOutcome {
    let host = context.host();
    let Some(caller) = caller_of(context) else {
        return CommandOutcome::StopAll;
    };

    if sounds::enabled(host, caller.steam_id) {
        send_to_all(host, command);
        CommandOutcome::Done
    } else {
        tell_sounds_are_off(host, context.caller());
        CommandOutcome::StopAll
    }
}

fn toggle(context: &CommandContext<'_>) -> Result<CommandOutcome, HostError> {
    let host = context.host();
    let Some(caller) = caller_of(context) else {
        return Ok(CommandOutcome::StopAll);
    };

    let was_enabled = sounds::enabled(host, caller.steam_id);
    sounds::set_enabled(host, caller.steam_id, !was_enabled)?;
    let (state, next) = if was_enabled {
        ("disabled", "enable")
    } else {
        ("enabled", "disable")
    };
    tell(
        host,
        context.caller(),
        &format!(
            "Sounds have been {state}. Use ^6{}sounds^7 to {next} them again.",
            command_prefix(host)
        ),
    );
    Ok(CommandOutcome::StopAll)
}

/// The commands of the sounds.
pub(super) fn commands() -> Vec<Command> {
    vec![
        (
            CommandSpec::new(["sound"])
                .with_permission(1)
                .with_usage("<path>"),
            Arc::new(|context: &CommandContext<'_>| {
                play(context, "playSound", sounds::playable_sound)
            }),
        ),
        (
            CommandSpec::new(["music"])
                .with_permission(1)
                .with_usage("<path>"),
            Arc::new(|context: &CommandContext<'_>| {
                play(context, "playMusic", sounds::playable_music)
            }),
        ),
        (
            CommandSpec::new(["stopsound"]).with_permission(1),
            Arc::new(|context: &CommandContext<'_>| stop(context, "clearSounds")),
        ),
        (
            CommandSpec::new(["stopmusic"]).with_permission(1),
            Arc::new(|context: &CommandContext<'_>| stop(context, "stopMusic")),
        ),
        (
            CommandSpec::new(["sounds"])
                .with_client_cmd_permission(0)
                .with_usage("<0/1>"),
            Arc::new(|context: &CommandContext<'_>| {
                super::super::answers::answered(context, toggle)
            }),
        ),
    ]
}

#[cfg(test)]
mod sounds_tests {
    use pretty_assertions::assert_eq;
    use rstest::rstest;
    use shinqlx_plugin_api::testing::MemoryHost;
    use shinqlx_plugin_api::{Channel, ClientId, CommandOutcome, PlayerInfo, Team};

    use super::commands;

    const CALLER: ClientId = ClientId::new(1);
    const ADA: ClientId = ClientId::new(2);
    const BOB: ClientId = ClientId::new(3);
    const CALLER_FLAG: &str = "minqlx:players:1:flags:essentials:sounds_enabled";
    const ADA_FLAG: &str = "minqlx:players:2:flags:essentials:sounds_enabled";

    fn server() -> MemoryHost {
        let host = MemoryHost::default()
            .with_cvar("qlx_commandPrefix", "!")
            .with_player(PlayerInfo::new(CALLER, "Caller", 1, Team::Red))
            .with_player(PlayerInfo::new(ADA, "Ada", 2, Team::Blue))
            .with_player(PlayerInfo::new(BOB, "Bob", 3, Team::Spectator))
            .with_text("minqlx:players:1:permission", "5");
        for (spec, handler) in commands() {
            shinqlx_plugin_api::Host::register_command(&host, spec, handler)
                .expect("the command should register");
        }
        host
    }

    fn run(host: &MemoryHost, message: &str) -> CommandOutcome {
        host.run_command(CALLER, Channel::Chat, message)
            .expect("the command should run")
            .outcome
    }

    fn told(host: &MemoryHost) -> Vec<String> {
        host.tells().into_iter().map(|(_, text)| text).collect()
    }

    #[rstest]
    #[case("!sound sound/a.wav", "playSound sound/a.wav")]
    #[case("!music music/b.ogg", "playMusic music/b.ogg")]
    fn a_sound_is_played_for_everybody_who_hears_sounds(
        #[case] message: &str,
        #[case] expected: &str,
    ) {
        let host = server().with_text(ADA_FLAG, "0");

        assert_eq!(run(&host, message), CommandOutcome::StopAll);

        assert_eq!(
            host.server_commands(),
            vec![(CALLER, expected.to_owned()), (BOB, expected.to_owned())]
        );
    }

    #[rstest]
    #[case("!sound")]
    #[case("!music")]
    fn a_sound_needs_a_path(#[case] message: &str) {
        let host = server();

        assert_eq!(run(&host, message), CommandOutcome::Usage);
        assert_eq!(host.server_commands(), vec![]);
    }

    #[rstest]
    #[case("!sound music/b.ogg")]
    #[case("!sound a;quit")]
    #[case("!music sound/a.wav")]
    #[case("!music a;quit")]
    fn an_invalid_sound_is_told_only_to_the_caller(#[case] message: &str) {
        let host = server();

        assert_eq!(run(&host, message), CommandOutcome::StopAll);

        assert_eq!(told(&host), vec!["Invalid sound.".to_owned()]);
        assert_eq!(host.server_commands(), vec![]);
    }

    #[rstest]
    #[case("!sound sound/a.wav")]
    #[case("!music music/b.ogg")]
    #[case("!stopsound")]
    #[case("!stopmusic")]
    fn a_caller_who_switched_sounds_off_may_not_use_them(#[case] message: &str) {
        let host = server().with_text(CALLER_FLAG, "0");

        run(&host, message);

        assert_eq!(
            told(&host),
            vec!["Sounds are disabled. Use ^6!sounds^7 to enable them again.".to_owned()]
        );
        assert_eq!(host.server_commands(), vec![]);
    }

    #[rstest]
    #[case("!stopsound", "clearSounds")]
    #[case("!stopmusic", "stopMusic")]
    fn stopping_reaches_every_player(#[case] message: &str, #[case] expected: &str) {
        let host = server();

        assert_eq!(run(&host, message), CommandOutcome::Done);

        assert_eq!(
            host.server_commands(),
            [CALLER, ADA, BOB]
                .map(|client| (client, expected.to_owned()))
                .to_vec()
        );
    }

    #[test]
    fn sounds_switches_the_flag_of_the_caller_and_says_how_to_switch_back() {
        let host = server();

        assert_eq!(run(&host, "!sounds"), CommandOutcome::StopAll);
        assert_eq!(host.text(CALLER_FLAG), Some("0".to_owned()));
        assert_eq!(run(&host, "!sounds"), CommandOutcome::StopAll);
        assert_eq!(host.text(CALLER_FLAG), Some("1".to_owned()));

        assert_eq!(
            told(&host),
            vec![
                "Sounds have been disabled. Use ^6!sounds^7 to enable them again.".to_owned(),
                "Sounds have been enabled. Use ^6!sounds^7 to disable them again.".to_owned(),
            ]
        );
    }

    #[test]
    fn sounds_is_a_client_command_for_everybody() {
        let host = server();

        let specs = commands()
            .into_iter()
            .map(|(spec, _)| (spec.names.join("|"), spec.permission, spec.client_cmd_perm))
            .collect::<Vec<_>>();

        assert_eq!(
            specs,
            vec![
                ("sound".to_owned(), 1, 5),
                ("music".to_owned(), 1, 5),
                ("stopsound".to_owned(), 1, 5),
                ("stopmusic".to_owned(), 1, 5),
                ("sounds".to_owned(), 0, 0),
            ]
        );
        assert_eq!(told(&host), Vec::<String>::new());
    }

    #[test]
    fn a_database_that_is_down_is_told_and_not_switched() {
        let host = server().with_database_down();

        let run = host
            .run_command(CALLER, Channel::Chat, "!sounds")
            .expect("the command should run");

        assert_eq!(run.outcome, CommandOutcome::StopAll);
        assert_eq!(run.replies, vec!["The database did not answer.".to_owned()]);
    }
}

//! `!help` of `essentials`, also as `!about` and `!version`: tells which version of shinqlx runs.

use alloc::sync::Arc;

use shinqlx_plugin_api::{CommandContext, CommandOutcome, CommandSpec};

use super::actions::Command;
use crate::native_plugins::answers::tell_privately;

const VERSION: &str = env!("SHINQLX_VERSION");

fn about(context: &CommandContext<'_>) -> CommandOutcome {
    tell_privately(context, &format!("shinqlx: ^6{VERSION}^7"));
    tell_privately(
        context,
        "See ^6github.com/mgaertne/shinqlx^7 for more info about the mod and its commands.",
    )
}

/// The command `!help` and its aliases.
pub(super) fn commands() -> Vec<Command> {
    vec![(
        CommandSpec::new(["help", "about", "version"]).with_permission(0),
        Arc::new(about),
    )]
}

#[cfg(test)]
mod help_tests {
    use pretty_assertions::assert_eq;
    use rstest::rstest;
    use shinqlx_plugin_api::testing::MemoryHost;
    use shinqlx_plugin_api::{Channel, ClientId, CommandOutcome, Host, PlayerInfo, Team};

    use super::{VERSION, commands};

    const CALLER: ClientId = ClientId::new(1);

    #[rstest]
    #[case("!help")]
    #[case("!about")]
    #[case("!version")]
    fn the_help_tells_the_version_and_where_to_read_more(#[case] message: &str) {
        let host = MemoryHost::default()
            .with_cvar("qlx_commandPrefix", "!")
            .with_player(PlayerInfo::new(CALLER, "Caller", 1, Team::Red));
        for (spec, handler) in commands() {
            host.register_command(spec, handler)
                .expect("the command should register");
        }

        let run = host
            .run_command(CALLER, Channel::Chat, message)
            .expect("the command should run");

        assert_eq!(run.outcome, CommandOutcome::StopAll);
        assert_eq!(
            host.tells(),
            vec![
                (CALLER, format!("shinqlx: ^6{VERSION}^7")),
                (
                    CALLER,
                    "See ^6github.com/mgaertne/shinqlx^7 for more info about the mod and its commands."
                        .to_owned()
                ),
            ]
        );
    }

    #[test]
    fn the_console_gets_the_version_in_its_own_channel() {
        let host = MemoryHost::default().with_cvar("qlx_commandPrefix", "!");
        for (spec, handler) in commands() {
            host.register_command(spec, handler)
                .expect("the command should register");
        }

        let run = host
            .run_command(ClientId::new(-1), Channel::Console, "!version")
            .expect("the command should run");

        assert_eq!(run.outcome, CommandOutcome::StopAll);
        assert_eq!(
            run.replies,
            vec![
                format!("shinqlx: ^6{VERSION}^7"),
                "See ^6github.com/mgaertne/shinqlx^7 for more info about the mod and its commands."
                    .to_owned(),
            ]
        );
        assert!(host.tells().is_empty());
    }
}

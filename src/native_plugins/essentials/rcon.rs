//! `!rcon <command>` of `essentials`: runs a console command and answers with what the console
//! printed.

use alloc::sync::Arc;

use shinqlx_plugin_api::{CommandContext, CommandOutcome, CommandSpec};

use super::actions::Command;

fn run(context: &CommandContext<'_>) -> CommandOutcome {
    let words = context.words();
    if words.len() < 2 {
        return CommandOutcome::Usage;
    }

    match context.host().execute_with_output(&words[1..].join(" ")) {
        Ok(output) if output.trim_end().is_empty() => (),
        Ok(output) => context.reply(output.trim_end()),
        Err(_) => context.reply("The server did not run the command."),
    }
    CommandOutcome::Done
}

/// The command `!rcon`.
pub(super) fn commands() -> Vec<Command> {
    vec![(
        CommandSpec::new(["rcon"])
            .with_permission(5)
            .with_usage("<command>"),
        Arc::new(run),
    )]
}

#[cfg(test)]
mod rcon_tests {
    use pretty_assertions::assert_eq;
    use shinqlx_plugin_api::testing::MemoryHost;
    use shinqlx_plugin_api::{Channel, ClientId, CommandOutcome, Host, PlayerInfo, Team};

    use super::commands;

    const CALLER: ClientId = ClientId::new(1);

    fn server() -> MemoryHost {
        let host = MemoryHost::default()
            .with_cvar("qlx_commandPrefix", "!")
            .with_player(PlayerInfo::new(CALLER, "Admin", 1, Team::Red))
            .with_text("minqlx:players:1:permission", "5");
        for (spec, handler) in commands() {
            host.register_command(spec, handler)
                .expect("the command should register");
        }
        host
    }

    fn run(host: &MemoryHost, message: &str) -> (CommandOutcome, Vec<String>) {
        let run = host
            .run_command(CALLER, Channel::Chat, message)
            .expect("the command should run");
        (run.outcome, run.replies)
    }

    #[test]
    fn rcon_without_a_command_asks_for_the_usage() {
        let host = server();

        let (outcome, replies) = run(&host, "!rcon");

        assert_eq!(outcome, CommandOutcome::Usage);
        assert_eq!(replies, vec!["^7Usage: ^6!rcon <command>".to_owned()]);
        assert_eq!(host.executed(), Vec::<String>::new());
    }

    #[test]
    fn rcon_runs_the_whole_command_and_answers_with_the_output() {
        let host = server().with_output("g_gametype 4", "g_gametype is:\"4\"\n");

        let (outcome, replies) = run(&host, "!rcon g_gametype 4");

        assert_eq!(outcome, CommandOutcome::Done);
        assert_eq!(host.executed(), ["g_gametype 4"]);
        assert_eq!(replies, vec!["g_gametype is:\"4\"".to_owned()]);
    }

    #[test]
    fn rcon_stays_silent_for_a_command_that_prints_nothing() {
        let host = server();

        let (outcome, replies) = run(&host, "!rcon say hello");

        assert_eq!(outcome, CommandOutcome::Done);
        assert_eq!(host.executed(), ["say hello"]);
        assert_eq!(replies, Vec::<String>::new());
    }

    #[test]
    fn rcon_tells_that_the_server_did_not_run_the_command() {
        let host = server().with_console_down();

        let (_, replies) = run(&host, "!rcon status");

        assert_eq!(
            replies,
            vec!["The server did not run the command.".to_owned()]
        );
    }
}

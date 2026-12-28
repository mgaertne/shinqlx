//! `!db <key>` of `essentials`: shows the value at a key of the database of the plugins.
//!
//! The value is written the way Python writes it, as the Python plugin did: a text as it is, a
//! list as `['a', 'b']`, a set as `{'a', 'b'}`, a sorted set as `[('a', 1.0)]` and a hash as
//! `{'field': 'value'}`.

use alloc::sync::Arc;

use shinqlx_plugin_api::database::KeyType;
use shinqlx_plugin_api::{CommandContext, CommandOutcome, CommandSpec, Host, HostError};

use super::actions::Command;
use crate::native_plugins::answers::answered;

fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\\', "\\\\").replace('\'', "\\'"))
}

fn bracketed(items: impl IntoIterator<Item = String>, open: char, close: char) -> String {
    format!(
        "{open}{}{close}",
        items.into_iter().collect::<Vec<_>>().join(", ")
    )
}

fn describe(host: &dyn Host, key: &str) -> Result<Option<String>, HostError> {
    Ok(match host.key_type(key)? {
        KeyType::Missing => None,
        KeyType::Text => host.get(key)?,
        KeyType::List => Some(bracketed(
            host.lrange(key, 0, -1)?.iter().map(|item| quoted(item)),
            '[',
            ']',
        )),
        KeyType::Set => {
            let mut members = host.smembers(key)?;
            members.sort();
            Some(bracketed(
                members.iter().map(|member| quoted(member)),
                '{',
                '}',
            ))
        }
        KeyType::SortedSet => Some(bracketed(
            host.zrange(key, 0, -1)?
                .iter()
                .map(|(member, score)| format!("({}, {score:?})", quoted(member))),
            '[',
            ']',
        )),
        _ => {
            let mut fields = host.hgetall(key)?;
            fields.sort();
            Some(bracketed(
                fields
                    .iter()
                    .map(|(field, value)| format!("{}: {}", quoted(field), quoted(value))),
                '{',
                '}',
            ))
        }
    })
}

fn show(context: &CommandContext<'_>) -> CommandOutcome {
    let Some(key) = context.words().get(1) else {
        return CommandOutcome::Usage;
    };
    answered(context, |context| {
        match describe(context.host(), key)? {
            Some(value) => context.reply(&value),
            None => context.reply("The key is not present in the database."),
        }
        Ok(CommandOutcome::Done)
    })
}

/// The command `!db`.
pub(super) fn commands() -> Vec<Command> {
    vec![(
        CommandSpec::new(["db"])
            .with_permission(5)
            .with_usage("<key> [value]"),
        Arc::new(show),
    )]
}

#[cfg(test)]
mod database_tests {
    use pretty_assertions::assert_eq;
    use rstest::rstest;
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
    fn db_without_a_key_asks_for_the_usage() {
        let host = server();

        let (outcome, replies) = run(&host, "!db");

        assert_eq!(outcome, CommandOutcome::Usage);
        assert_eq!(replies, vec!["^7Usage: ^6!db <key> [value]".to_owned()]);
    }

    #[test]
    fn db_reports_a_key_that_is_not_there() {
        let host = server();

        let (_, replies) = run(&host, "!db missing");

        assert_eq!(
            replies,
            vec!["The key is not present in the database.".to_owned()]
        );
    }

    #[rstest]
    #[case("text", "it is only a text")]
    #[case("list", "['b', 'it\\'s']")]
    #[case("set", "{'a', 'b'}")]
    #[case("sorted", "[('a', 1.0), ('b', 2.5)]")]
    #[case("hash", "{'f': 'v', 'g': 'w'}")]
    fn db_writes_the_value_depending_on_its_type(#[case] key: &str, #[case] expected: &str) {
        let host = server()
            .with_text("text", "it is only a text")
            .with_item("list", "b")
            .with_item("list", "it's")
            .with_member("set", "b")
            .with_member("set", "a")
            .with_scored("sorted", "b", 2.5)
            .with_scored("sorted", "a", 1.0)
            .with_field("hash", "g", "w")
            .with_field("hash", "f", "v");

        let (outcome, replies) = run(&host, &format!("!db {key}"));

        assert_eq!(outcome, CommandOutcome::Done);
        assert_eq!(replies, vec![expected.to_owned()]);
    }

    #[test]
    fn db_tells_that_the_database_did_not_answer() {
        let host = server().with_database_down();

        let (_, replies) = run(&host, "!db key");

        assert_eq!(replies, vec!["The database did not answer.".to_owned()]);
    }
}

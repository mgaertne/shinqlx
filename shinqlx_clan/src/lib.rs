//! The clan tags of shinqlx as a plugin in Rust that is built as a library of its own.
//!
//! A player sets a clan tag with `!clan <tag>` (or `!setclan`) and clears it with the bare command.
//! The tag lives in the database of the plugins under the key of the Python plugin `clan`, so both
//! read the same data, and it is put into the configstring of the player whenever the game writes
//! that. It depends on `shinqlx_plugin_api` only; the server loads the file at runtime when
//! `qlx_rustPlugins` names it.
//!
//! ```text
//! cargo build --release -p shinqlx_clan --features export
//! cp target/release/libshinqlx_clan.so <working directory of the server>/shinqlx-rust-plugins/
//! +set qlx_rustPlugins shinqlx_clan
//! ```

extern crate alloc;

use alloc::sync::Arc;

use shinqlx_plugin_api::{
    CS_PLAYERS, ClientId, CommandContext, CommandOutcome, CommandSpec, ConfigstringEvent, Host,
    HostError, MAX_CLIENTS, Plugin, TextVerdict, clean_text, without_excessive_colors,
};

const MAX_TAG_LENGTH: usize = 5;
const TAG_KEYS: [&str; 2] = ["xcn", "cn"];

fn tag_key(steam_id: u64) -> String {
    format!("minqlx:players:{steam_id}:clantag")
}

fn client_of(index: u32) -> Option<ClientId> {
    index
        .checked_sub(CS_PLAYERS)
        .filter(|slot| *slot < MAX_CLIENTS)
        .and_then(|slot| i32::try_from(slot).ok())
        .map(ClientId::new)
}

fn pairs_of(configstring: &str) -> Vec<(&str, &str)> {
    let mut fields = configstring
        .strip_prefix('\\')
        .unwrap_or(configstring)
        .split('\\');
    let mut pairs = Vec::new();
    while let Some(key) = fields.next().filter(|key| !key.is_empty()) {
        pairs.push((key, fields.next().unwrap_or_default()));
    }
    pairs
}

/// The configstring without the clan tag, in the form that the game writes it.
fn without_clan_tag(configstring: &str) -> String {
    let remaining = pairs_of(configstring)
        .iter()
        .filter(|(key, _)| !TAG_KEYS.contains(key))
        .map(|(key, value)| format!("\\{key}\\{value}"))
        .collect::<String>();
    remaining
        .strip_prefix('\\')
        .map_or(remaining.clone(), str::to_owned)
}

/// The configstring with the clan tag at the end, in the place of the one that was there.
fn with_clan_tag(configstring: &str, tag: &str) -> String {
    let mut pairs = pairs_of(configstring);
    pairs.retain(|(key, _)| !TAG_KEYS.contains(key));
    pairs.extend(TAG_KEYS.map(|key| (key, tag)));
    pairs
        .iter()
        .map(|(key, value)| format!("\\{key}\\{value}"))
        .collect()
}

fn tell(host: &dyn Host, client_id: ClientId, message: &str) {
    let _ = host.tell(client_id, message);
}

fn clear(host: &dyn Host, caller: ClientId, key: &str, index: u32) -> Result<(), HostError> {
    host.del(key)?;
    let _ = host
        .configstring(index)
        .and_then(|configstring| host.set_configstring(index, &without_clan_tag(&configstring)));
    tell(host, caller, "The clan tag has been cleared.");
    Ok(())
}

fn set(
    host: &dyn Host,
    caller: ClientId,
    key: &str,
    index: u32,
    requested: &str,
) -> Result<(), HostError> {
    let tag = without_excessive_colors(requested);
    host.set(key, &tag)?;
    let _ = host
        .configstring(index)
        .and_then(|configstring| host.set_configstring(index, &with_clan_tag(&configstring, &tag)));
    let name = host
        .player(caller)
        .map_or_else(String::new, |player| player.name);
    let message = format!("{name}^7 changed clan tag to {tag}");
    for player in host.players() {
        tell(host, player.client_id, &message);
    }
    Ok(())
}

fn command(context: &CommandContext<'_>) -> Result<CommandOutcome, HostError> {
    let (host, caller, words) = (context.host(), context.caller(), context.words());
    let Some(player) = host.player(caller) else {
        return Ok(CommandOutcome::StopEvent);
    };
    let key = tag_key(player.steam_id);
    let Some(index) = u32::try_from(caller.get())
        .ok()
        .and_then(|slot| CS_PLAYERS.checked_add(slot))
    else {
        return Ok(CommandOutcome::StopEvent);
    };

    let Some(requested) = words.get(1) else {
        if host.get(&key)?.is_some() {
            clear(host, caller, &key, index)?;
        } else {
            let command = words.first().copied().unwrap_or("clan");
            tell(
                host,
                caller,
                &format!("Usage to set a clan tag: ^6{command} <clan_tag>"),
            );
        }
        return Ok(CommandOutcome::StopEvent);
    };

    if clean_text(requested).chars().count() > MAX_TAG_LENGTH {
        tell(
            host,
            caller,
            "The clan tag can only be at most 5 characters long, excluding colors.",
        );
    } else {
        set(host, caller, &key, index, requested)?;
    }
    Ok(CommandOutcome::StopEvent)
}

/// Lets players choose their own clan tag.
#[derive(Debug, Default)]
pub struct Clan;

impl Plugin for Clan {
    fn name(&self) -> &str {
        "clan"
    }

    fn init(&self, host: &dyn Host) {
        let handler = |context: &CommandContext<'_>| {
            command(context).unwrap_or_else(|_| {
                tell(
                    context.host(),
                    context.caller(),
                    "The database did not answer.",
                );
                CommandOutcome::StopEvent
            })
        };
        let spec = CommandSpec::new(["clan", "setclan"]).with_usage("<clan_tag>");
        if let Err(error) = host.register_command(spec, Arc::new(handler)) {
            let _ = host.print(&format!("clan: {error}\n"));
        }
    }

    fn set_configstring(&self, host: &dyn Host, event: &ConfigstringEvent<'_>) -> TextVerdict {
        if event.value.is_empty() {
            return TextVerdict::Pass;
        }
        let Some(client_id) = client_of(event.index) else {
            return TextVerdict::Pass;
        };
        let Some(player) = host.player(client_id) else {
            return TextVerdict::Pass;
        };
        match host.get(&tag_key(player.steam_id)) {
            Ok(Some(tag)) => {
                TextVerdict::Replace(format!("{}\\cn\\{tag}\\xcn\\{tag}", event.value))
            }
            _ => TextVerdict::Pass,
        }
    }
}

#[cfg(feature = "export")]
shinqlx_plugin_api::export_plugin!(Clan);

#[cfg(test)]
mod clan_tests {
    use pretty_assertions::assert_eq;
    use rstest::rstest;
    use shinqlx_plugin_api::database::Strings;
    use shinqlx_plugin_api::testing::MemoryHost;
    use shinqlx_plugin_api::{
        CS_PLAYERS, Channel, ClientId, CommandOutcome, ConfigstringEvent, Host, PlayerInfo, Plugin,
        Team, TextVerdict,
    };

    use super::{Clan, client_of, with_clan_tag, without_clan_tag};

    const STEAM_ID: u64 = 76_561_198_000_000_001;
    const KEY: &str = "minqlx:players:76561198000000001:clantag";
    const ADA: ClientId = ClientId::new(2);

    fn server() -> MemoryHost {
        MemoryHost::default()
            .with_player(PlayerInfo::new(ADA, "Ada", STEAM_ID, Team::Red))
            .with_player(PlayerInfo::new(
                ClientId::new(3),
                "Eve",
                76_561_198_000_000_002,
                Team::Blue,
            ))
    }

    fn started(host: &MemoryHost) -> Clan {
        let plugin = Clan;
        plugin.init(host);
        plugin
    }

    fn run(host: &MemoryHost, message: &str) -> (CommandOutcome, Vec<String>) {
        let run = host
            .run_command(ADA, Channel::Chat, message)
            .expect("the command should run");
        (run.outcome, run.replies)
    }

    fn told(host: &MemoryHost, client_id: ClientId) -> Vec<String> {
        host.tells()
            .into_iter()
            .filter(|(id, _)| *id == client_id)
            .map(|(_, message)| message)
            .collect()
    }

    #[test]
    fn the_player_configstrings_start_where_the_original_plugin_expects_them() {
        assert_eq!(CS_PLAYERS, 529);
    }

    #[rstest]
    #[case(528, None)]
    #[case(529, Some(0))]
    #[case(532, Some(3))]
    #[case(592, Some(63))]
    #[case(593, None)]
    fn only_the_configstrings_of_clients_belong_to_a_player(
        #[case] index: u32,
        #[case] expected: Option<i32>,
    ) {
        assert_eq!(client_of(index), expected.map(ClientId::new));
    }

    #[rstest]
    #[case(r"n\Ada\t\1", r"n\Ada\t\1")]
    #[case(r"n\Ada\cn\Old\xcn\Old\t\1", r"n\Ada\t\1")]
    #[case(r"cn\Old\xcn\Old", "")]
    #[case("", "")]
    fn the_clan_tag_is_removed_from_a_configstring(
        #[case] configstring: &str,
        #[case] expected: &str,
    ) {
        assert_eq!(without_clan_tag(configstring), expected);
    }

    #[rstest]
    #[case(r"n\Ada\t\1", r"\n\Ada\t\1\xcn\Tag\cn\Tag")]
    #[case(r"n\Ada\cn\Old\xcn\Old", r"\n\Ada\xcn\Tag\cn\Tag")]
    #[case("", r"\xcn\Tag\cn\Tag")]
    fn the_clan_tag_replaces_the_one_in_a_configstring(
        #[case] configstring: &str,
        #[case] expected: &str,
    ) {
        assert_eq!(with_clan_tag(configstring, "Tag"), expected);
    }

    #[test]
    fn the_command_is_registered_for_everybody_under_both_names() {
        let host = server();
        let _plugin = started(&host);

        let registered: Vec<_> = host
            .registered_commands()
            .into_iter()
            .map(|spec| (spec.names, spec.permission, spec.usage))
            .collect();

        assert_eq!(
            registered,
            [(
                vec!["clan".to_owned(), "setclan".to_owned()],
                0,
                "<clan_tag>".to_owned()
            )]
        );
    }

    #[rstest]
    #[case(0, "n\\Ada")]
    #[case(CS_PLAYERS + 64, "n\\Ada")]
    #[case(CS_PLAYERS + 2, "")]
    #[case(CS_PLAYERS + 4, "n\\Nobody")]
    #[case(CS_PLAYERS + 2, "n\\Ada")]
    fn configstrings_are_left_alone_without_a_registered_tag_of_an_existing_player(
        #[case] index: u32,
        #[case] value: &str,
    ) {
        let host = server();
        let plugin = started(&host);

        assert_eq!(
            plugin.set_configstring(&host, &ConfigstringEvent::new(index, value)),
            TextVerdict::Pass
        );
    }

    #[test]
    fn configstrings_of_players_with_a_tag_get_the_tag_appended() {
        let host = server();
        let plugin = started(&host);
        host.set(KEY, "^1Tag").unwrap_or_default();

        assert_eq!(
            plugin.set_configstring(&host, &ConfigstringEvent::new(CS_PLAYERS + 2, r"n\Ada")),
            TextVerdict::Replace(r"n\Ada\cn\^1Tag\xcn\^1Tag".to_owned())
        );
    }

    #[test]
    fn clan_without_a_tag_explains_how_to_set_one() {
        let host = server();
        let _plugin = started(&host);

        let (outcome, _) = run(&host, "!setclan");

        assert_eq!(outcome, CommandOutcome::StopEvent);
        assert_eq!(
            told(&host, ADA),
            ["Usage to set a clan tag: ^6!setclan <clan_tag>"]
        );
    }

    #[test]
    fn clan_without_a_tag_clears_the_registered_one() {
        let host = server().with_configstring(CS_PLAYERS + 2, r"n\Ada\cn\Tag\xcn\Tag\t\1");
        let _plugin = started(&host);
        host.set(KEY, "Tag").unwrap_or_default();

        let (outcome, _) = run(&host, "!clan");

        assert_eq!(outcome, CommandOutcome::StopEvent);
        assert_eq!(host.get(KEY), Ok(None));
        assert_eq!(told(&host, ADA), ["The clan tag has been cleared."]);
        assert_eq!(
            host.configstring(CS_PLAYERS + 2),
            Ok(r"n\Ada\t\1".to_owned())
        );
    }

    #[test]
    fn clan_rejects_tags_longer_than_five_visible_characters() {
        let host = server();
        let _plugin = started(&host);

        let (outcome, _) = run(&host, "!clan ^1abcdef");

        assert_eq!(outcome, CommandOutcome::StopEvent);
        assert_eq!(host.get(KEY), Ok(None));
        assert_eq!(
            told(&host, ADA),
            ["The clan tag can only be at most 5 characters long, excluding colors."]
        );
    }

    #[test]
    fn clan_sets_the_cleaned_tag_and_tells_everybody() {
        let host = server().with_configstring(CS_PLAYERS + 2, r"n\Ada\t\1");
        let _plugin = started(&host);

        let (outcome, _) = run(&host, "!clan ^1^2ab");

        assert_eq!(outcome, CommandOutcome::StopEvent);
        assert_eq!(host.get(KEY), Ok(Some("^2ab".to_owned())));
        assert_eq!(
            host.configstring(CS_PLAYERS + 2),
            Ok(r"\n\Ada\t\1\xcn\^2ab\cn\^2ab".to_owned())
        );
        let message = "Ada^7 changed clan tag to ^2ab";
        assert_eq!(told(&host, ADA), [message]);
        assert_eq!(told(&host, ClientId::new(3)), [message]);
    }

    #[test]
    fn a_database_that_does_not_answer_is_told_to_the_player() {
        let host = server().with_database_down();
        let _plugin = started(&host);

        let (outcome, _) = run(&host, "!clan ab");

        assert_eq!(outcome, CommandOutcome::StopEvent);
        assert_eq!(told(&host, ADA), ["The database did not answer."]);
    }
}

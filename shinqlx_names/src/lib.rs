//! The colored names of shinqlx as a plugin in Rust that is built as a library of its own.
//!
//! A player registers a colored version of the Steam name with `!name <name>` (or `!setname`) and
//! drops it with the bare command. The name lives in the database of the plugins under the key of
//! the Python plugin `names`, so both read the same data. The cvar `qlx_enforceSteamName` (default
//! `1`) allows only a name that matches the Steam name without the colors. It depends on
//! `shinqlx_plugin_api` only; the server loads the file at runtime when `qlx_rustPlugins` names it.
//!
//! ```text
//! cargo build --release -p shinqlx_names --features export
//! cp target/release/libshinqlx_names.so <working directory of the server>/shinqlx-rust-plugins/
//! +set qlx_rustPlugins shinqlx_names
//! ```

extern crate alloc;

use alloc::sync::Arc;
use core::sync::atomic::{AtomicBool, Ordering};
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use shinqlx_plugin_api::{
    ClientEvent, ClientId, CommandContext, CommandOutcome, CommandSpec, ConnectEvent,
    ConnectVerdict, DisconnectEvent, Host, HostError, Plugin, TextVerdict, UserinfoEvent,
    clean_text, without_excessive_colors,
};

const ENFORCE_STEAM_NAME_CVAR: &str = "qlx_enforceSteamName";
const MAX_NAME_BYTES: usize = 36;

fn name_key(steam_id: u64) -> String {
    format!("minqlx:players:{steam_id}:colored_name")
}

fn tell(host: &dyn Host, client_id: ClientId, message: &str) {
    let _ = host.tell(client_id, message);
}

fn enforces_steam_name(host: &dyn Host) -> bool {
    host.cvar(ENFORCE_STEAM_NAME_CVAR)
        .ok()
        .flatten()
        .is_some_and(|value| value.trim().parse::<i64>().is_ok_and(|flag| flag != 0))
}

fn matches_steam_name(name: &str, current_name: &str) -> bool {
    clean_text(name).to_lowercase() == clean_text(current_name).to_lowercase()
}

/// What the plugin knows about the names of the players.
#[derive(Debug, Default)]
struct Names {
    steam_names: Mutex<HashMap<ClientId, String>>,
    name_set: AtomicBool,
}

impl Names {
    fn steam_names(&self) -> MutexGuard<'_, HashMap<ClientId, String>> {
        self.steam_names
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn change_user_info(&self, host: &dyn Host, event: &UserinfoEvent<'_>) -> Option<String> {
        if self.name_set.swap(false, Ordering::AcqRel) {
            return None;
        }
        let (_, new_name) = event.pairs().find(|(key, _)| *key == "name")?;
        let player = host.player(event.client_id)?;
        let key = name_key(player.steam_id);
        let new_clean_name = clean_text(new_name);
        let Ok(registered) = host.db_get(&key) else {
            return None;
        };
        let Some(registered) = registered else {
            self.steam_names().insert(event.client_id, new_clean_name);
            return None;
        };

        let steam_name = self
            .steam_names()
            .entry(event.client_id)
            .or_insert_with(|| clean_text(&player.name))
            .clone();
        if steam_name == new_clean_name {
            return Some(format!("\\name\\{registered}"));
        }

        let _ = host.db_delete(&key);
        tell(
            host,
            event.client_id,
            "Your registered name has been reset.",
        );
        None
    }

    fn register(
        &self,
        host: &dyn Host,
        caller: ClientId,
        words: &[&str],
    ) -> Result<CommandOutcome, HostError> {
        let Some(player) = host.player(caller) else {
            return Ok(CommandOutcome::StopAll);
        };
        let key = name_key(player.steam_id);

        if words.len() < 2 {
            if host.db_get(&key)?.is_none() {
                return Ok(CommandOutcome::Usage);
            }
            host.db_delete(&key)?;
            tell(host, caller, "Your registered name has been removed.");
            return Ok(CommandOutcome::StopAll);
        }

        let name = without_excessive_colors(&words[1..].join(" "));
        let rejection = if name.len() > MAX_NAME_BYTES {
            Some("The name is too long. Consider using fewer colors or a shorter name.")
        } else if !matches_steam_name(&name, &player.name) && enforces_steam_name(host) {
            Some("The new name must match your current Steam name.")
        } else if name.contains('\\') {
            Some("The character '^6\\^7' cannot be used. Sorry for the inconvenience.")
        } else if clean_text(&name).trim().is_empty() {
            Some("Blank names cannot be used. Sorry for the inconvenience.")
        } else {
            None
        };
        if let Some(rejection) = rejection {
            tell(host, caller, rejection);
            return Ok(CommandOutcome::StopAll);
        }

        let name = format!("^7{name}");
        self.name_set.store(true, Ordering::Release);
        host.set_player_name(caller, &name)?;
        host.db_set(&key, &name)?;
        let prefix = host
            .cvar("qlx_commandPrefix")
            .ok()
            .flatten()
            .unwrap_or_default();
        tell(
            host,
            caller,
            &format!(
                "The name has been registered. To make me forget about it, \
                a simple ^6{prefix}name^7 will do it."
            ),
        );
        Ok(CommandOutcome::StopAll)
    }
}

/// Lets players register a colored version of their Steam name.
#[derive(Debug, Default)]
pub struct ColoredNames {
    names: Arc<Names>,
}

impl Plugin for ColoredNames {
    fn name(&self) -> &str {
        "names"
    }

    fn init(&self, host: &dyn Host) {
        let names = Arc::clone(&self.names);
        let handler = move |context: &CommandContext<'_>| {
            let (host, caller) = (context.host(), context.caller());
            names
                .register(host, caller, context.words())
                .unwrap_or_else(|_| {
                    tell(host, caller, "The database did not answer.");
                    CommandOutcome::StopAll
                })
        };
        let spec = CommandSpec::new(["name", "setname"]).with_usage("<name>");
        if let Err(error) = host.register_command(spec, Arc::new(handler)) {
            let _ = host.print(&format!("names: {error}\n"));
        }
        if matches!(host.cvar(ENFORCE_STEAM_NAME_CVAR), Ok(None)) {
            let _ = host.set_cvar(ENFORCE_STEAM_NAME_CVAR, "1");
        }
    }

    fn client_connect(&self, host: &dyn Host, event: &ConnectEvent) -> ConnectVerdict {
        if let Some(player) = host.player(event.client_id) {
            self.names
                .steam_names()
                .insert(event.client_id, clean_text(&player.name));
        }
        ConnectVerdict::Allow
    }

    fn client_loaded(&self, host: &dyn Host, event: &ClientEvent) {
        let Some(player) = host.player(event.client_id) else {
            return;
        };
        let Ok(Some(registered)) = host.db_get(&name_key(player.steam_id)) else {
            return;
        };
        if !enforces_steam_name(host) || matches_steam_name(&registered, &player.name) {
            self.names.name_set.store(true, Ordering::Release);
            let _ = host.set_player_name(event.client_id, &registered);
        }
    }

    fn client_disconnect(&self, _host: &dyn Host, event: &DisconnectEvent<'_>) {
        self.names.steam_names().remove(&event.client_id);
    }

    fn userinfo(&self, host: &dyn Host, event: &UserinfoEvent<'_>) -> TextVerdict {
        self.names
            .change_user_info(host, event)
            .map_or(TextVerdict::Pass, TextVerdict::Replace)
    }
}

#[cfg(feature = "export")]
shinqlx_plugin_api::export_plugin!(ColoredNames::default());

#[cfg(test)]
mod names_tests {
    use core::sync::atomic::Ordering;

    use pretty_assertions::assert_eq;
    use rstest::rstest;
    use shinqlx_plugin_api::testing::MemoryHost;
    use shinqlx_plugin_api::{
        Channel, ClientEvent, ClientId, ClientKind, CommandOutcome, ConnectEvent, DisconnectEvent,
        Host, PlayerInfo, Plugin, Team, TextVerdict, UserinfoEvent,
    };

    use super::{ColoredNames, matches_steam_name};

    const STEAM_ID: u64 = 76_561_198_000_000_001;
    const KEY: &str = "minqlx:players:76561198000000001:colored_name";
    const ADA: ClientId = ClientId::new(2);

    fn server() -> MemoryHost {
        MemoryHost::default()
            .with_cvar("qlx_commandPrefix", "!")
            .with_player(PlayerInfo::new(ADA, "^3Ada", STEAM_ID, Team::Red))
    }

    fn started(host: &MemoryHost) -> ColoredNames {
        let plugin = ColoredNames::default();
        plugin.init(host);
        plugin
    }

    fn run(host: &MemoryHost, message: &str) -> CommandOutcome {
        host.run_command(ADA, Channel::Chat, message)
            .expect("the command should run")
            .outcome
    }

    fn told(host: &MemoryHost) -> Vec<String> {
        host.tells()
            .into_iter()
            .filter(|(id, _)| *id == ADA)
            .map(|(_, message)| message)
            .collect()
    }

    fn userinfo(plugin: &ColoredNames, host: &MemoryHost, changed: &str) -> TextVerdict {
        plugin.userinfo(host, &UserinfoEvent::new(ADA, changed))
    }

    #[test]
    fn the_command_and_the_cvar_are_set_up() {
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
                vec!["name".to_owned(), "setname".to_owned()],
                0,
                "<name>".to_owned()
            )]
        );
        assert_eq!(host.cvar("qlx_enforceSteamName"), Ok(Some("1".to_owned())));
    }

    #[rstest]
    #[case("^1Ada", "ada", true)]
    #[case("^1Ada", "^3ADA^7", true)]
    #[case("Ada", "Eve", false)]
    fn a_name_matches_the_steam_name_without_colors_and_case(
        #[case] name: &str,
        #[case] steam_name: &str,
        #[case] expected: bool,
    ) {
        assert_eq!(matches_steam_name(name, steam_name), expected);
    }

    #[test]
    fn connecting_remembers_the_steam_name() {
        let host = server();
        let plugin = started(&host);

        plugin.client_connect(&host, &ConnectEvent::new(ADA, ClientKind::Human));

        assert_eq!(
            plugin.names.steam_names().get(&ADA).map(String::as_str),
            Some("Ada")
        );
    }

    #[test]
    fn disconnecting_forgets_the_steam_name() {
        let host = server();
        let plugin = started(&host);
        plugin.client_connect(&host, &ConnectEvent::new(ADA, ClientKind::Human));

        plugin.client_disconnect(&host, &DisconnectEvent::new(ADA, "bye"));

        assert_eq!(plugin.names.steam_names().get(&ADA), None);
    }

    #[test]
    fn loading_without_a_registered_name_changes_nothing() {
        let host = server();
        let plugin = started(&host);

        plugin.client_loaded(&host, &ClientEvent::new(ADA));

        assert_eq!(host.renames(), []);
        assert!(!plugin.names.name_set.load(Ordering::Acquire));
    }

    #[rstest]
    #[case("^1Ada", "1", true)]
    #[case("^1Eve", "1", false)]
    #[case("^1Eve", "0", true)]
    fn loading_applies_the_registered_name_if_allowed(
        #[case] registered: &str,
        #[case] enforce: &str,
        #[case] applied: bool,
    ) {
        let host = server().with_text(KEY, registered);
        let plugin = started(&host);
        host.set_cvar("qlx_enforceSteamName", enforce)
            .unwrap_or_default();

        plugin.client_loaded(&host, &ClientEvent::new(ADA));

        assert_eq!(
            host.renames(),
            if applied {
                vec![(ADA, registered.to_owned())]
            } else {
                vec![]
            }
        );
        assert_eq!(plugin.names.name_set.load(Ordering::Acquire), applied);
    }

    #[test]
    fn userinfo_changes_made_by_the_plugin_are_ignored_once() {
        let host = server().with_text(KEY, "^1Ada");
        let plugin = started(&host);
        plugin.names.name_set.store(true, Ordering::Release);

        assert_eq!(userinfo(&plugin, &host, r"\name\^1Ada"), TextVerdict::Pass);
        assert!(!plugin.names.name_set.load(Ordering::Acquire));
        assert_eq!(told(&host), Vec::<String>::new());
    }

    #[test]
    fn userinfo_without_a_name_changes_nothing() {
        let host = server().with_text(KEY, "^1Ada");
        let plugin = started(&host);

        assert_eq!(userinfo(&plugin, &host, r"\rate\25000"), TextVerdict::Pass);
        assert_eq!(host.text(KEY).as_deref(), Some("^1Ada"));
    }

    #[test]
    fn userinfo_without_a_registered_name_remembers_the_steam_name() {
        let host = server();
        let plugin = started(&host);

        assert_eq!(userinfo(&plugin, &host, r"\name\^2Eve"), TextVerdict::Pass);
        assert_eq!(
            plugin.names.steam_names().get(&ADA).map(String::as_str),
            Some("Eve")
        );
    }

    #[test]
    fn userinfo_with_the_unchanged_steam_name_restores_the_registered_name() {
        let host = server().with_text(KEY, "^1Ada");
        let plugin = started(&host);
        plugin.client_connect(&host, &ConnectEvent::new(ADA, ClientKind::Human));

        assert_eq!(
            userinfo(&plugin, &host, r"\name\Ada\rate\1"),
            TextVerdict::Replace(r"\name\^1Ada".to_owned())
        );
        assert_eq!(host.text(KEY).as_deref(), Some("^1Ada"));
    }

    #[test]
    fn userinfo_with_an_unknown_steam_name_falls_back_to_the_current_one() {
        let host = server().with_text(KEY, "^1Ada");
        let plugin = started(&host);

        assert_eq!(
            userinfo(&plugin, &host, r"\name\Ada"),
            TextVerdict::Replace(r"\name\^1Ada".to_owned())
        );
    }

    #[test]
    fn userinfo_with_a_new_steam_name_resets_the_registration() {
        let host = server().with_text(KEY, "^1Ada");
        let plugin = started(&host);
        plugin.client_connect(&host, &ConnectEvent::new(ADA, ClientKind::Human));

        assert_eq!(userinfo(&plugin, &host, r"\name\Eve"), TextVerdict::Pass);
        assert_eq!(host.text(KEY), None);
        assert_eq!(told(&host), ["Your registered name has been reset."]);
    }

    #[test]
    fn name_without_arguments_and_without_registration_asks_for_usage() {
        let host = server();
        let _plugin = started(&host);

        assert_eq!(run(&host, "!name"), CommandOutcome::Usage);
    }

    #[test]
    fn name_without_arguments_removes_the_registration() {
        let host = server().with_text(KEY, "^1Ada");
        let _plugin = started(&host);

        assert_eq!(run(&host, "!name"), CommandOutcome::StopAll);
        assert_eq!(host.text(KEY), None);
        assert_eq!(told(&host), ["Your registered name has been removed."]);
    }

    #[rstest]
    #[case(
        "!name ^1abcdefghijklmnopqrstuvwxyzabcdefghijklmnop",
        "The name is too long. Consider using fewer colors or a shorter name."
    )]
    #[case("!name Eve", "The new name must match your current Steam name.")]
    fn name_rejects_what_cannot_be_registered(#[case] message: &str, #[case] reply: &str) {
        let host = server();
        let _plugin = started(&host);

        assert_eq!(run(&host, message), CommandOutcome::StopAll);
        assert_eq!(told(&host), [reply]);
        assert_eq!(host.text(KEY), None);
    }

    #[test]
    fn name_rejects_a_backslash_and_a_blank_name_when_the_steam_name_is_not_enforced() {
        let host = server().with_cvar("qlx_enforceSteamName", "0");
        let _plugin = started(&host);

        assert_eq!(run(&host, "!name Ad\\a"), CommandOutcome::StopAll);
        assert_eq!(run(&host, "!name ^1^2"), CommandOutcome::StopAll);

        assert_eq!(
            told(&host),
            [
                "The character '^6\\^7' cannot be used. Sorry for the inconvenience.",
                "Blank names cannot be used. Sorry for the inconvenience."
            ]
        );
    }

    #[test]
    fn name_stores_the_cleaned_name_with_a_color_reset_in_front() {
        let host = server();
        let plugin = started(&host);

        assert_eq!(run(&host, "!name ^1^2Ada"), CommandOutcome::StopAll);

        assert_eq!(host.text(KEY).as_deref(), Some("^7^2Ada"));
        assert_eq!(host.renames(), [(ADA, "^7^2Ada".to_owned())]);
        assert!(plugin.names.name_set.load(Ordering::Acquire));
        assert_eq!(
            told(&host),
            [
                "The name has been registered. To make me forget about it, a simple ^6!name^7 will do it."
            ]
        );
    }

    #[test]
    fn a_database_that_does_not_answer_is_told_to_the_player() {
        let host = server().with_database_down();
        let _plugin = started(&host);

        assert_eq!(run(&host, "!name ^1Ada"), CommandOutcome::StopAll);
        assert_eq!(told(&host), ["The database did not answer."]);
    }
}

//! An example plugin that is built as a library of its own.
//!
//! The plugin counts the kills of every player in the running game and answers the command `!kills`
//! with the number of the one who asks. Unlike the word filter in `shinqlx_example_plugin`, it does not
//! link shinqlx: it depends on `shinqlx_plugin_api` only, and the server loads the file at runtime
//! when `qlx_rustPlugins` names it.
//!
//! ```text
//! cargo build --release -p shinqlx_example_library
//! cp target/release/libshinqlx_example_library.so <working directory of the server>/shinqlx-rust-plugins/
//! +set qlx_rustPlugins shinqlx_example_library
//! ```

extern crate alloc;

use alloc::collections::BTreeMap;
use alloc::sync::Arc;
use std::sync::{Mutex, MutexGuard, PoisonError};

use shinqlx_plugin_api::{
    ClientId, CommandContext, CommandOutcome, CommandSpec, DeathEvent, DeathKind, Failure, Host,
    LogExt, NewGameEvent, PlayerInfo, Plugin,
};

type Kills = Arc<Mutex<BTreeMap<ClientId, u32>>>;

fn counts(kills: &Kills) -> MutexGuard<'_, BTreeMap<ClientId, u32>> {
    kills.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Counts the kills of the players until the next game starts.
#[derive(Debug, Default)]
pub struct KillCounter {
    kills: Kills,
}

impl Plugin for KillCounter {
    fn init(&self, host: &dyn Host) {
        let kills = Arc::clone(&self.kills);
        let ask = move |context: &CommandContext<'_>| -> Result<CommandOutcome, Failure> {
            let asked = context.args().optional::<PlayerInfo>()?;
            let count = |id| counts(&kills).get(&id).copied().unwrap_or_default();
            let answer = match asked {
                Some(player) => format!(
                    "^7{} has ^6{}^7 kills in this game.",
                    player.clean_name(),
                    count(player.client_id)
                ),
                None => format!(
                    "^7You have ^6{}^7 kills in this game.",
                    count(context.caller())
                ),
            };
            context.reply(&answer);
            Ok(CommandOutcome::Done)
        };
        if let Err(error) = host.register_command(CommandSpec::new(["kills"]), Arc::new(ask)) {
            host.error(self.name(), &error.to_string());
        }
    }

    fn new_game(&self, _host: &dyn Host, _event: &NewGameEvent) {
        counts(&self.kills).clear();
    }

    fn kill(&self, _host: &dyn Host, event: &DeathEvent<'_>) {
        if let (DeathKind::Kill, Some(killer)) = (event.kind, event.killer) {
            *counts(&self.kills).entry(killer).or_default() += 1;
        }
    }
}

shinqlx_plugin_api::export_plugin!(KillCounter::default());

#[cfg(test)]
mod kill_counter_tests {
    use pretty_assertions::assert_eq;
    use shinqlx_plugin_api::testing::MemoryHost;
    use shinqlx_plugin_api::{
        Channel, ClientId, DeathEvent, DeathKind, GameStart, NewGameEvent, PlayerInfo, Team,
    };

    use super::{KillCounter, Plugin};

    fn ask(host: &MemoryHost, id: i32) -> Vec<String> {
        host.run_command(ClientId::new(id), Channel::Chat, "!kills")
            .expect("the command should run")
            .replies
    }

    #[test]
    fn the_kills_of_a_player_are_counted_and_a_new_game_starts_again() {
        let host = MemoryHost::default();
        let plugin = KillCounter::default();
        plugin.init(&host);
        let alice = ClientId::new(1);
        let bob = ClientId::new(2);

        for _ in 0..2 {
            plugin.kill(
                &host,
                &DeathEvent::new(bob, Some(alice), "ROCKET", DeathKind::Kill),
            );
        }
        plugin.kill(
            &host,
            &DeathEvent::new(alice, Some(bob), "RAILGUN", DeathKind::Kill),
        );
        plugin.kill(
            &host,
            &DeathEvent::new(bob, Some(alice), "ROCKET", DeathKind::TeamKill),
        );
        plugin.kill(
            &host,
            &DeathEvent::new(bob, Some(bob), "GRENADE", DeathKind::Suicide),
        );
        plugin.kill(&host, &DeathEvent::new(bob, None, "LAVA", DeathKind::Kill));

        assert_eq!(plugin.name(), "KillCounter");
        assert_eq!(ask(&host, 1), ["^7You have ^62^7 kills in this game."]);
        assert_eq!(ask(&host, 2), ["^7You have ^61^7 kills in this game."]);
        assert_eq!(ask(&host, 3), ["^7You have ^60^7 kills in this game."]);

        plugin.new_game(&host, &NewGameEvent::new(GameStart::NewMap));

        assert_eq!(ask(&host, 1), ["^7You have ^60^7 kills in this game."]);
    }

    #[test]
    fn a_player_can_ask_for_another_by_name_or_slot() {
        let host = MemoryHost::default().with_players([
            PlayerInfo::new(ClientId::new(1), "^1Alice", 11, Team::Red),
            PlayerInfo::new(ClientId::new(2), "Bob", 12, Team::Blue),
        ]);
        let plugin = KillCounter::default();
        plugin.init(&host);
        plugin.kill(
            &host,
            &DeathEvent::new(
                ClientId::new(2),
                Some(ClientId::new(1)),
                "ROCKET",
                DeathKind::Kill,
            ),
        );

        let ask_about = |word: &str| {
            host.run_command(ClientId::new(2), Channel::Chat, &format!("!kills {word}"))
                .expect("the command should run")
                .replies
        };

        assert_eq!(
            ask_about("alice"),
            ["^7Alice has ^61^7 kills in this game."]
        );
        assert_eq!(ask_about("1"), ["^7Alice has ^61^7 kills in this game."]);
        assert_eq!(ask_about("nobody"), Vec::<String>::new());
        assert_eq!(
            host.tells_to(ClientId::new(2)),
            ["Sorry, but no players matched your tokens: nobody."]
        );
    }

    #[test]
    fn the_command_is_registered_once() {
        let host = MemoryHost::default();
        let plugin = KillCounter::default();

        plugin.init(&host);

        assert_eq!(host.registered_commands().len(), 1);
    }
}

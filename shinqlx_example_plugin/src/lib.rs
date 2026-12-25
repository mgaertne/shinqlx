//! An example plugin for shinqlx that is written in Rust.
//!
//! The word filter blocks the chat messages that contain the word of the cvar `wordfilter_word`
//! and counts them. The command `!blocked` tells the count and `!whoami` tells who asks. Building
//! the crate gives a library that takes the place of the shinqlx library: it holds shinqlx and
//! registers the plugin when it is loaded.
//!
//! To try it, build the crate with `cargo build --release -p shinqlx_example_plugin` and start the
//! server with `SHINQLX_LIBRARY` set to `target/release/libshinqlx_example_plugin.so`. It has to be
//! built for the Python that the server runs with. `set wordfilter_word <word>` turns the filter on.

extern crate alloc;

use alloc::sync::Arc;
use core::sync::atomic::{AtomicU32, Ordering};

use shinqlx::plugin_api::{
    ChatEvent, ChatVerdict, CommandContext, CommandHandler, CommandOutcome, CommandSpec, Host,
    Plugin,
};

/// The cvar that holds the word to block, empty or unset to block nothing.
const WORD_CVAR: &str = "wordfilter_word";

/// Blocks the messages that contain the word of the server.
#[derive(Debug, Default)]
pub struct WordFilter {
    blocked: Arc<AtomicU32>,
}

impl WordFilter {
    fn word(host: &dyn Host) -> Option<String> {
        host.cvar(WORD_CVAR)
            .ok()
            .flatten()
            .filter(|word| !word.is_empty())
            .map(|word| word.to_lowercase())
    }
}

fn register_command(host: &dyn Host, name: &str, handler: impl CommandHandler + 'static) {
    if let Err(error) = host.register_command(CommandSpec::new([name]), Arc::new(handler)) {
        let _ = host.print(&format!("word_filter: {error}\n"));
    }
}

impl Plugin for WordFilter {
    fn name(&self) -> &str {
        "word_filter"
    }

    fn init(&self, host: &dyn Host) {
        let blocked = Arc::clone(&self.blocked);
        let count = move |context: &CommandContext<'_>| {
            context.reply(&format!(
                "^7The word filter blocked ^6{}^7 messages.",
                blocked.load(Ordering::Relaxed)
            ));
            CommandOutcome::Done
        };
        let whoami = |context: &CommandContext<'_>| {
            let answer = match context.host().player(context.caller()) {
                Some(player) => format!("^7You are ^6{}^7 in team {:?}.", player.name, player.team),
                None => "^7You are not a player.".to_owned(),
            };
            context.reply(&answer);
            CommandOutcome::Done
        };

        register_command(host, "blocked", count);
        register_command(host, "whoami", whoami);
    }

    fn chat(&self, host: &dyn Host, event: &ChatEvent<'_>) -> ChatVerdict {
        match Self::word(host) {
            Some(word) if event.message.to_lowercase().contains(&word) => {
                self.blocked.fetch_add(1, Ordering::Relaxed);
                ChatVerdict::Block
            }
            _ => ChatVerdict::Allow,
        }
    }
}

#[cfg(not(test))]
#[ctor::ctor(unsafe)]
fn register() {
    shinqlx::register_plugin(Arc::new(WordFilter::default()));
}

#[cfg(test)]
mod word_filter_tests {
    use pretty_assertions::assert_eq;
    use shinqlx::plugin_api::testing::MemoryHost;
    use shinqlx::plugin_api::{Channel, ChatScope, ClientId, PlayerInfo, Team};

    use super::{ChatEvent, ChatVerdict, Plugin, WordFilter};

    const PLAYER: ClientId = ClientId::new(1);

    fn said(plugin: &WordFilter, host: &MemoryHost, message: &str) -> ChatVerdict {
        plugin.chat(host, &ChatEvent::new(PLAYER, ChatScope::Everybody, message))
    }

    fn replies(host: &MemoryHost, caller: ClientId, message: &str) -> Vec<String> {
        host.run_command(caller, Channel::Chat, message)
            .map(|run| run.replies)
            .unwrap_or_default()
    }

    #[test]
    fn a_message_with_the_word_is_blocked_whatever_its_case() {
        let host = MemoryHost::default().with_cvar("wordfilter_word", "Spam");
        let plugin = WordFilter::default();

        assert_eq!(plugin.name(), "word_filter");
        assert_eq!(said(&plugin, &host, "buy SPAM now"), ChatVerdict::Block);
        assert_eq!(said(&plugin, &host, "hello"), ChatVerdict::Allow);
    }

    #[test]
    fn without_a_word_nothing_is_blocked() {
        let plugin = WordFilter::default();

        assert_eq!(
            said(&plugin, &MemoryHost::default(), "spam"),
            ChatVerdict::Allow
        );
        assert_eq!(
            said(
                &plugin,
                &MemoryHost::default().with_cvar("wordfilter_word", ""),
                "spam"
            ),
            ChatVerdict::Allow
        );
    }

    #[test]
    fn the_command_tells_how_many_messages_were_blocked() {
        let host = MemoryHost::default().with_cvar("wordfilter_word", "spam");
        let plugin = WordFilter::default();
        plugin.init(&host);

        assert_eq!(
            replies(&host, PLAYER, "!blocked"),
            ["^7The word filter blocked ^60^7 messages."]
        );
        said(&plugin, &host, "spam");
        said(&plugin, &host, "more spam");
        assert_eq!(
            replies(&host, PLAYER, "!blocked"),
            ["^7The word filter blocked ^62^7 messages."]
        );
    }

    #[test]
    fn the_command_tells_who_asks() {
        let host = MemoryHost::default().with_player(PlayerInfo::new(PLAYER, "bob", 11, Team::Red));
        WordFilter::default().init(&host);

        assert_eq!(
            replies(&host, PLAYER, "!whoami"),
            ["^7You are ^6bob^7 in team Red."]
        );
        assert_eq!(
            replies(&host, ClientId::new(7), "!whoami"),
            ["^7You are not a player."]
        );
    }
}

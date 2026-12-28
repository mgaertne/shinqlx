//! The channels that commands of the plugins in Rust keep, so that the plugins can answer in them
//! after the command is done.

use alloc::collections::BTreeMap;
use alloc::sync::Arc;
use core::sync::atomic::{AtomicU64, Ordering};

use parking_lot::Mutex;

/// Sends a text to the channel in which a command was typed.
pub(crate) type LaterReply = Arc<dyn Fn(&str) + Send + Sync>;

/// The kept channels by their id, until the plugin that kept one gives it up.
#[derive(Default)]
pub(crate) struct KeptReplies {
    next: AtomicU64,
    replies: Mutex<BTreeMap<u64, LaterReply>>,
}

impl core::fmt::Debug for KeptReplies {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("KeptReplies")
            .field("kept", &self.replies.lock().len())
            .finish_non_exhaustive()
    }
}

impl KeptReplies {
    /// Keeps the channel and gives its id, which is never `0`.
    pub(crate) fn keep(&self, reply: LaterReply) -> u64 {
        let id = self.next.fetch_add(1, Ordering::Relaxed) + 1;
        self.replies.lock().insert(id, reply);
        id
    }

    /// Sends the text to the kept channel, `false` if there is none with that id.
    pub(crate) fn send(&self, id: u64, text: &str) -> bool {
        let reply = self.replies.lock().get(&id).cloned();
        reply.is_some_and(|reply| {
            reply(text);
            true
        })
    }

    /// Gives up the kept channel, `false` if there is none with that id.
    pub(crate) fn release(&self, id: u64) -> bool {
        self.replies.lock().remove(&id).is_some()
    }
}

#[cfg(test)]
mod kept_replies_tests {
    use alloc::sync::Arc;

    use parking_lot::Mutex;
    use pretty_assertions::assert_eq;

    use super::KeptReplies;

    fn recording() -> (Arc<Mutex<Vec<String>>>, super::LaterReply) {
        let sent = Arc::new(Mutex::new(Vec::new()));
        let reply = {
            let sent = Arc::clone(&sent);
            Arc::new(move |text: &str| sent.lock().push(text.to_owned())) as super::LaterReply
        };
        (sent, reply)
    }

    #[test]
    fn a_kept_channel_gets_every_text_until_it_is_given_up() {
        let kept = KeptReplies::default();
        let (sent, reply) = recording();

        let id = kept.keep(reply);

        assert!(kept.send(id, "first"));
        assert!(kept.send(id, "second"));
        assert!(kept.release(id));
        assert!(!kept.send(id, "third"));
        assert!(!kept.release(id));
        assert_eq!(*sent.lock(), ["first", "second"]);
    }

    #[test]
    fn every_kept_channel_has_its_own_id_that_is_not_zero() {
        let kept = KeptReplies::default();
        let (first_sent, first) = recording();
        let (second_sent, second) = recording();

        let first_id = kept.keep(first);
        let second_id = kept.keep(second);
        kept.send(second_id, "to the second");

        assert_ne!(first_id, 0);
        assert_ne!(first_id, second_id);
        assert_eq!(*first_sent.lock(), Vec::<String>::new());
        assert_eq!(*second_sent.lock(), ["to the second"]);
    }

    #[test]
    fn a_channel_that_was_never_kept_is_unknown() {
        let kept = KeptReplies::default();

        assert!(!kept.send(7, "text"));
        assert!(!kept.release(7));
        assert_eq!(format!("{kept:?}"), "KeptReplies { kept: 0, .. }");
    }
}

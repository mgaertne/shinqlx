//! Which commands and which subscription belong to a plugin that runs under the name of its entry,
//! so that unloading the entry can take them back.
//!
//! The host of the plugins has no state, so the plugin that registers a command is told by a scope
//! that the host enters around every call into the plugin: `init`, the events and the commands.

use alloc::sync::Arc;
use core::cell::RefCell;

use parking_lot::Mutex;

use crate::domain::commands::CommandId;
use crate::domain::event_hub::SubscriptionId;

/// The name of the entry that started the plugin.
pub(super) type Owner = Arc<str>;

/// What a running plugin registered at the server.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Registrations {
    pub(super) commands: Vec<CommandId>,
    pub(super) subscription: Option<SubscriptionId>,
}

static RUNNING: Mutex<Vec<(Owner, Registrations)>> = Mutex::new(Vec::new());

thread_local! {
    static CURRENT: RefCell<Option<Owner>> = const { RefCell::new(None) };
}

/// Puts the previous owner back when the call into the plugin ends, also when it panics.
pub(super) struct Scope {
    previous: Option<Owner>,
}

impl Drop for Scope {
    fn drop(&mut self) {
        CURRENT.with(|current| *current.borrow_mut() = self.previous.take());
    }
}

/// The registrations of the calls until the returned scope ends belong to `owner`.
pub(super) fn enter(owner: Option<&Owner>) -> Scope {
    Scope {
        previous: CURRENT.with(|current| current.replace(owner.cloned())),
    }
}

pub(super) fn current() -> Option<Owner> {
    CURRENT.with(|current| current.borrow().clone())
}

/// Notes that the plugin of `name` runs; `None` if it ran already.
pub(super) fn begin(name: &str) -> Option<Owner> {
    let mut running = RUNNING.lock();
    if running.iter().any(|(owner, _)| owner.as_ref() == name) {
        return None;
    }
    let owner: Owner = Arc::from(name);
    running.push((Arc::clone(&owner), Registrations::default()));
    Some(owner)
}

pub(super) fn record_command(owner: &Owner, id: CommandId) {
    with_registrations(owner, |registrations| registrations.commands.push(id));
}

pub(super) fn record_subscription(owner: &Owner, id: SubscriptionId) {
    with_registrations(owner, |registrations| {
        registrations.subscription = Some(id);
    });
}

fn with_registrations(owner: &Owner, change: impl FnOnce(&mut Registrations)) {
    if let Some((_, registrations)) = RUNNING
        .lock()
        .iter_mut()
        .find(|(running, _)| running == owner)
    {
        change(registrations);
    }
}

/// Forgets the plugin of `name` and hands back what it registered; `None` if it does not run.
pub(super) fn end(name: &str) -> Option<Registrations> {
    let mut running = RUNNING.lock();
    let position = running
        .iter()
        .position(|(owner, _)| owner.as_ref() == name)?;
    Some(running.remove(position).1)
}

#[cfg(test)]
mod ownership_tests {
    use alloc::sync::Arc;

    use pretty_assertions::assert_eq;
    use serial_test::serial;

    use super::{begin, current, end, enter, record_command};
    use crate::domain::commands::CommandId;

    #[test]
    #[serial(ownership)]
    fn a_plugin_begins_once_and_ends_with_what_it_registered() {
        let owner = begin("ownership_sample").expect("the plugin should begin");
        assert!(begin("ownership_sample").is_none());

        record_command(&owner, CommandId::from_raw(41));
        record_command(&owner, CommandId::from_raw(42));
        let registrations = end("ownership_sample").expect("the plugin should end");

        assert_eq!(
            registrations.commands,
            [CommandId::from_raw(41), CommandId::from_raw(42)]
        );
        assert!(end("ownership_sample").is_none());
        assert!(begin("ownership_sample").is_some());
        end("ownership_sample");
    }

    #[test]
    #[serial(ownership)]
    fn the_scope_names_the_owner_until_it_ends_and_restores_the_one_before() {
        assert_eq!(current(), None);
        let outer = Arc::from("outer");
        let inner = Arc::from("inner");

        let first = enter(Some(&outer));
        assert_eq!(current().as_deref(), Some("outer"));
        {
            let _second = enter(Some(&inner));
            assert_eq!(current().as_deref(), Some("inner"));
        }
        assert_eq!(current().as_deref(), Some("outer"));
        drop(first);

        assert_eq!(current(), None);
    }

    #[test]
    #[serial(ownership)]
    fn registrations_of_an_unknown_owner_are_dropped() {
        record_command(&Arc::from("ownership_unknown"), CommandId::from_raw(7));
        assert!(end("ownership_unknown").is_none());
    }
}

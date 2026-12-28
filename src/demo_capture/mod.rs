//! Records the matches of the running server and tells about the recordings.

#[cfg_attr(
    test,
    allow(dead_code, reason = "only the running game process fills the catalog")
)]
pub(crate) mod catalog;
#[cfg_attr(
    test,
    allow(
        dead_code,
        reason = "only the running game process reads the engine structures"
    )
)]
mod convert;
#[cfg(not(test))]
mod disk;
#[cfg(not(test))]
mod engine_state;
#[cfg_attr(
    not(test),
    allow(dead_code, reason = "some constructors only serve the tests")
)]
mod lifecycle;
#[cfg(not(test))]
mod live;
#[cfg_attr(
    test,
    allow(dead_code, reason = "only the running game process asks the catalog")
)]
mod recorder;
#[cfg_attr(
    test,
    allow(dead_code, reason = "only the writer thread of a recording reviews it")
)]
mod review;
#[cfg(not(test))]
mod session;
mod settings;
mod storage;

#[cfg(not(test))]
pub(crate) use live::{
    client_dropped, client_thought, configstring, damage_begins, damage_done, frame, is_recording,
    map_ended, map_loaded, map_restarted, server_command, stats, weapon_fired,
};
#[cfg(test)]
pub(crate) use recorded_commands::server_command;
pub(crate) use recorder::CatalogRecorder;

/// Stands in for the recorder, so that tests see which commands the hooks hand to it.
#[cfg(test)]
pub(crate) mod recorded_commands {
    use alloc::string::String;
    use alloc::vec::Vec;
    use core::cell::RefCell;

    std::thread_local! {
        static COMMANDS: RefCell<Vec<(Option<i32>, String)>> = const { RefCell::new(Vec::new()) };
    }

    pub(crate) fn server_command(recipient: Option<i32>, command: &str) {
        COMMANDS.with_borrow_mut(|commands| commands.push((recipient, command.into())));
    }

    /// The commands handed over on this thread since the last call.
    pub(crate) fn take() -> Vec<(Option<i32>, String)> {
        COMMANDS.take()
    }
}

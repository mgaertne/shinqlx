//! What a plugin can read and do on the server.

use alloc::sync::Arc;
use core::error::Error;
use core::fmt;

use crate::command::{CommandError, CommandHandler, CommandId, CommandSpec};
use crate::types::{ClientId, GameInfo, PlayerInfo, PlayerState};

/// Why the server could not do what a plugin asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
#[must_use]
pub enum HostError {
    /// The engine of the game is not there, so there is nothing to read or to act on.
    EngineUnavailable,
}

impl fmt::Display for HostError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EngineUnavailable => f.write_str("the engine is not available"),
        }
    }
}

impl Error for HostError {}

/// The server as a plugin sees it. The server hands it to every event and every command.
pub trait Host: Send + Sync {
    /// The value of the cvar, `None` if there is no such cvar.
    ///
    /// # Errors
    ///
    /// [`HostError::EngineUnavailable`] if the engine is not there.
    fn cvar(&self, name: &str) -> Result<Option<String>, HostError>;

    /// Sets the cvar to the value.
    ///
    /// # Errors
    ///
    /// [`HostError::EngineUnavailable`] if the engine is not there.
    fn set_cvar(&self, name: &str, value: &str) -> Result<(), HostError>;

    /// Runs the command in the console of the server.
    ///
    /// # Errors
    ///
    /// [`HostError::EngineUnavailable`] if the engine is not there.
    fn execute(&self, command: &str) -> Result<(), HostError>;

    /// Prints the text on the console of the server.
    ///
    /// # Errors
    ///
    /// [`HostError::EngineUnavailable`] if the engine is not there.
    fn print(&self, text: &str) -> Result<(), HostError>;

    /// Sends the server command to every client.
    ///
    /// # Errors
    ///
    /// [`HostError::EngineUnavailable`] if the engine is not there.
    fn broadcast(&self, command: &str) -> Result<(), HostError>;

    /// The player in the slot, `None` if the slot is free.
    fn player(&self, client_id: ClientId) -> Option<PlayerInfo>;

    /// All the players that are connected.
    fn players(&self) -> Vec<PlayerInfo>;

    /// How the player in the slot is doing, `None` if the slot is free or the game has no player there.
    ///
    /// A host that does not know the players answers `None`.
    fn player_state(&self, _client_id: ClientId) -> Option<PlayerState> {
        None
    }

    /// The game that is running, `None` while the server loads a map or the engine is not there.
    ///
    /// A host that does not know the game answers `None`.
    fn game(&self) -> Option<GameInfo> {
        None
    }

    /// Registers a command that runs without Python.
    ///
    /// # Errors
    ///
    /// [`CommandError::NoName`] without a name, and [`CommandError::AlreadyRegistered`] if the same
    /// handler is registered under one of the names already.
    fn register_command(
        &self,
        spec: CommandSpec,
        handler: Arc<dyn CommandHandler>,
    ) -> Result<CommandId, CommandError>;

    /// Removes a command, `false` if there is none with that id.
    fn unregister_command(&self, id: CommandId) -> bool;
}

#[cfg(test)]
mod host_tests {
    use pretty_assertions::assert_eq;

    use super::HostError;

    #[test]
    fn the_error_says_what_is_missing() {
        assert_eq!(
            HostError::EngineUnavailable.to_string(),
            "the engine is not available"
        );
    }
}

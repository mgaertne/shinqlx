//! Port for changing the players on the server.

/// What the clients get to see happen to a player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PlayerEvent {
    Death,
    Pain,
    Gib,
}

/// What can be done to a player.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum PlayerChange {
    /// Lets the clients see the event happen to the player.
    Event(PlayerEvent),
    Health(i32),
    Armor(i32),
    Weapon(i32),
    Weapons([i32; 15]),
    Ammos([i32; 15]),
    Powerups([i32; 6]),
    Holdable(i32),
    Flight([i32; 4]),
    Invulnerability(i32),
    Score(i32),
    Velocity([f32; 3]),
    Position([f32; 3]),
    Privileges(i32),
    /// Switches noclip on or off; nothing happens if it already is in that state.
    Noclip(bool),
    /// Drops the holdable item the player carries, if any.
    DropHoldable,
    Spawn,
    /// Votes yes (`true`) or no (`false`) in the running vote.
    Vote(bool),
}

/// Why a change of a player did not happen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[must_use]
pub(crate) enum PlayerChangeError {
    /// The slot holds no player.
    NoSuchPlayer,
    /// The player is as the change wants it already, or has nothing the change could act on.
    NothingToChange,
    /// The engine is not ready to show the event.
    EngineUnavailable,
}

/// Changes the players of the server.
pub(crate) trait PlayerControl: Send + Sync {
    /// Applies the change to the player in the slot.
    ///
    /// # Errors
    ///
    /// [`PlayerChangeError`] says why nothing was changed.
    fn apply(&self, client_id: i32, change: PlayerChange) -> Result<(), PlayerChangeError>;
}

#[cfg(test)]
pub(crate) mod memory {
    use alloc::collections::BTreeSet;
    use alloc::sync::Arc;

    use parking_lot::Mutex;

    use super::{PlayerChange, PlayerChangeError, PlayerControl};

    #[derive(Debug, Default)]
    struct State {
        players: BTreeSet<i32>,
        applied: Vec<(i32, PlayerChange)>,
    }

    /// Player control that remembers the changes, so tests need no engine structures.
    ///
    /// Only the slots given to `with_player` count as players. Clones share their state.
    #[derive(Debug, Default, Clone)]
    pub(crate) struct MemoryPlayerControl {
        state: Arc<Mutex<State>>,
    }

    impl MemoryPlayerControl {
        pub(crate) fn with_player(self, client_id: i32) -> Self {
            self.state.lock().players.insert(client_id);
            self
        }

        /// The changes of existing players in the order they were applied.
        pub(crate) fn applied(&self) -> Vec<(i32, PlayerChange)> {
            self.state.lock().applied.clone()
        }
    }

    impl PlayerControl for MemoryPlayerControl {
        fn apply(&self, client_id: i32, change: PlayerChange) -> Result<(), PlayerChangeError> {
            let mut state = self.state.lock();
            if !state.players.contains(&client_id) {
                return Err(PlayerChangeError::NoSuchPlayer);
            }
            state.applied.push((client_id, change));
            Ok(())
        }
    }
}

#[cfg(test)]
mod memory_player_control_tests {
    use pretty_assertions::assert_eq;

    use super::memory::MemoryPlayerControl;
    use super::{PlayerChange, PlayerChangeError, PlayerControl};

    #[test]
    fn changes_of_existing_players_are_remembered_in_order() {
        let control = MemoryPlayerControl::default().with_player(2);

        assert_eq!(control.apply(2, PlayerChange::Health(100)), Ok(()));
        assert_eq!(control.apply(2, PlayerChange::Spawn), Ok(()));

        assert_eq!(
            control.applied(),
            [(2, PlayerChange::Health(100)), (2, PlayerChange::Spawn)]
        );
    }

    #[test]
    fn changes_of_unknown_players_are_refused_and_not_remembered() {
        let control = MemoryPlayerControl::default().with_player(2);

        assert_eq!(
            control.apply(3, PlayerChange::Score(5)),
            Err(PlayerChangeError::NoSuchPlayer)
        );
        assert_eq!(control.applied(), []);
    }
}

//! Port for the permission levels of the players.

/// Who the owner of the server is and which permission level a player has.
pub(crate) trait PermissionLevels: Send + Sync {
    /// Whether the player is the owner of the server, who may run every command.
    fn is_owner(&self, steam_id: i64) -> bool;

    /// The permission level of the player, 0 for a player that nobody gave a level.
    fn level(&self, steam_id: i64) -> i32;

    /// The level that counts for a command: the owner of the server has the highest one.
    fn effective_level(&self, steam_id: i64) -> i32 {
        if self.is_owner(steam_id) {
            shinqlx_plugin_api::OWNER_LEVEL
        } else {
            self.level(steam_id)
        }
    }
}

#[cfg(test)]
pub(crate) mod memory {
    use std::collections::HashMap;

    use super::PermissionLevels;

    /// Permission levels that the test sets, so tests need no database.
    #[derive(Debug, Default, Clone)]
    pub(crate) struct MemoryPermissionLevels {
        owner: Option<i64>,
        levels: HashMap<i64, i32>,
    }

    impl MemoryPermissionLevels {
        /// The player is the owner of the server.
        pub(crate) fn with_owner(mut self, steam_id: i64) -> Self {
            self.owner = Some(steam_id);
            self
        }

        /// The player has the permission level.
        pub(crate) fn with_level(mut self, steam_id: i64, level: i32) -> Self {
            self.levels.insert(steam_id, level);
            self
        }
    }

    impl PermissionLevels for MemoryPermissionLevels {
        fn is_owner(&self, steam_id: i64) -> bool {
            self.owner == Some(steam_id)
        }

        fn level(&self, steam_id: i64) -> i32 {
            self.levels.get(&steam_id).copied().unwrap_or_default()
        }
    }

    #[cfg(test)]
    mod memory_permission_levels_tests {
        use pretty_assertions::assert_eq;

        use super::{MemoryPermissionLevels, PermissionLevels};

        #[test]
        fn the_levels_are_the_ones_that_were_set() {
            let levels = MemoryPermissionLevels::default()
                .with_owner(1)
                .with_level(2, 5);

            assert!(levels.is_owner(1));
            assert!(!levels.is_owner(2));
            assert_eq!(levels.level(2), 5);
            assert_eq!(levels.level(3), 0);
        }

        #[test]
        fn the_owner_has_the_highest_level_whatever_the_database_says() {
            let levels = MemoryPermissionLevels::default()
                .with_owner(1)
                .with_level(1, 2)
                .with_level(2, 3);

            assert_eq!(levels.effective_level(1), 5);
            assert_eq!(levels.effective_level(2), 3);
            assert_eq!(levels.effective_level(3), 0);
        }
    }
}

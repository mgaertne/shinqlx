//! The permission levels of the players as the database of the plugins keeps them.
//!
//! The levels live at `minqlx:players:<steam id>:permission`, the key of the Python plugin
//! `permission`. The owner of the server, `qlx_owner`, always has [`OWNER_LEVEL`].
//!
//! ```
//! use shinqlx_plugin_api::testing::MemoryHost;
//! use shinqlx_plugin_api::{OWNER_LEVEL, permissions};
//!
//! let host = MemoryHost::default()
//!     .with_cvar("qlx_owner", "76561198000000009")
//!     .with_text(&permissions::key(76_561_198_000_000_001), "2");
//!
//! assert_eq!(permissions::level_of(&host, 76_561_198_000_000_001), Ok(2));
//! assert_eq!(permissions::level_of(&host, 76_561_198_000_000_009), Ok(OWNER_LEVEL));
//! assert_eq!(permissions::level_of(&host, 76_561_198_000_000_002), Ok(0));
//! ```

use crate::host::{Host, HostError};
use crate::types::OWNER_LEVEL;

/// The key of the database that holds the permission level of a player.
#[must_use]
pub fn key(steam_id: u64) -> String {
    format!("minqlx:players:{steam_id}:permission")
}

/// The Steam ID of the owner of the server, `None` if `qlx_owner` is not set to a Steam ID.
#[must_use]
pub fn owner(host: &dyn Host) -> Option<u64> {
    host.cvar("qlx_owner")
        .ok()
        .flatten()
        .and_then(|value| value.trim().parse().ok())
}

/// The permission level of the player: [`OWNER_LEVEL`] for the owner of the server, otherwise the
/// level in the database, `0` where there is none. A level that is not a number counts as `0` and
/// is printed on the console.
///
/// # Errors
///
/// [`HostError::Database`] if the database does not answer.
pub fn level_of(host: &dyn Host, steam_id: u64) -> Result<i32, HostError> {
    if owner(host) == Some(steam_id) {
        return Ok(OWNER_LEVEL);
    }
    let Some(stored) = host.get(&key(steam_id))? else {
        return Ok(0);
    };
    Ok(stored.trim().parse().unwrap_or_else(|_| {
        let _ = host.print(&format!(
            "permission: the level of {steam_id} is not a number: {stored}\n"
        ));
        0
    }))
}

/// Gives the player the permission level.
///
/// # Errors
///
/// [`HostError::Database`] if the database does not answer.
pub fn set_level(host: &dyn Host, steam_id: u64, level: i32) -> Result<(), HostError> {
    host.set(&key(steam_id), &level.to_string())
}

#[cfg(test)]
mod permissions_tests {
    use pretty_assertions::assert_eq;

    use super::{key, level_of, owner, set_level};
    use crate::host::HostError;
    use crate::testing::MemoryHost;
    use crate::types::OWNER_LEVEL;

    #[test]
    fn the_level_of_a_player_is_kept_at_the_key_of_the_python_plugin() {
        let host = MemoryHost::default();

        assert_eq!(set_level(&host, 7, 3), Ok(()));

        assert_eq!(key(7), "minqlx:players:7:permission");
        assert_eq!(host.text(&key(7)), Some("3".to_owned()));
        assert_eq!(level_of(&host, 7), Ok(3));
    }

    #[test]
    fn a_player_without_a_level_has_level_zero() {
        assert_eq!(level_of(&MemoryHost::default(), 7), Ok(0));
    }

    #[test]
    fn the_owner_has_the_owner_level_whatever_the_database_says() {
        let host = MemoryHost::default()
            .with_cvar("qlx_owner", " 7 ")
            .with_text(&key(7), "1");

        assert_eq!(owner(&host), Some(7));
        assert_eq!(level_of(&host, 7), Ok(OWNER_LEVEL));
        assert_eq!(level_of(&host, 8), Ok(0));
    }

    #[test]
    fn an_owner_that_is_no_steam_id_is_nobody() {
        assert_eq!(owner(&MemoryHost::default()), None);
        assert_eq!(
            owner(&MemoryHost::default().with_cvar("qlx_owner", "me")),
            None
        );
    }

    #[test]
    fn a_level_that_is_not_a_number_counts_as_zero_and_is_printed() {
        let host = MemoryHost::default().with_text(&key(7), "high");

        assert_eq!(level_of(&host, 7), Ok(0));
        assert_eq!(
            host.printed(),
            ["permission: the level of 7 is not a number: high\n"]
        );
    }

    #[test]
    fn a_database_that_does_not_answer_is_an_error() {
        let host = MemoryHost::default().with_database_down();

        assert_eq!(level_of(&host, 7), Err(HostError::Database));
        assert_eq!(set_level(&host, 7, 1), Err(HostError::Database));
    }
}

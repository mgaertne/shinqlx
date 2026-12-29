//! The variables of a player, a configstring or a userinfo in the form `key\value\key\value` that
//! the game writes.
//!
//! ```
//! use shinqlx_plugin_api::testing::MemoryHost;
//! use shinqlx_plugin_api::{ClientId, CS_PLAYERS, PlayerVariablesExt, Variables};
//!
//! let host = MemoryHost::default().with_configstring(CS_PLAYERS + 2, r"n\Ada\t\1\cn\ABC");
//!
//! let mut variables = host.player_variables(ClientId::new(2)).unwrap();
//! assert_eq!(variables.get("cn"), Some("ABC"));
//!
//! variables.set("cn", "XYZ");
//! host.set_player_variables(ClientId::new(2), &variables).unwrap();
//! assert_eq!(host.player_variables(ClientId::new(2)).unwrap().get("cn"), Some("XYZ"));
//! assert_eq!(variables.to_string(), r"n\Ada\t\1\cn\XYZ");
//! ```

use core::convert::Infallible;
use core::fmt;
use core::str::FromStr;

use crate::host::{Host, HostError};
use crate::types::{CS_PLAYERS, ClientId, MAX_CLIENTS};

/// Pairs of a key and a value, in the order they were written.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Variables {
    pairs: Vec<(String, String)>,
}

impl Variables {
    /// The variables of the text. A backslash in front of the first key is dropped, a key without a
    /// value has an empty one, and an empty key ends the text.
    #[must_use]
    pub fn parse(text: &str) -> Self {
        let mut fields = text.strip_prefix('\\').unwrap_or(text).split('\\');
        let mut pairs = Vec::new();
        while let Some(key) = fields.next().filter(|key| !key.is_empty()) {
            pairs.push((key.to_owned(), fields.next().unwrap_or_default().to_owned()));
        }
        Self { pairs }
    }

    /// The value of the key, `None` if there is none.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&str> {
        self.pairs
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.as_str())
    }

    /// Gives the key the value, where it was or at the end.
    pub fn set(&mut self, key: &str, value: &str) {
        match self.pairs.iter_mut().find(|(name, _)| name == key) {
            Some((_, old)) => value.clone_into(old),
            None => self.pairs.push((key.to_owned(), value.to_owned())),
        }
    }

    /// Takes the key away, and gives its value if it was there.
    pub fn remove(&mut self, key: &str) -> Option<String> {
        let position = self.pairs.iter().position(|(name, _)| name == key)?;
        Some(self.pairs.remove(position).1)
    }

    /// The pairs of key and value.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.pairs
            .iter()
            .map(|(key, value)| (key.as_str(), value.as_str()))
    }

    /// How many keys there are.
    #[must_use]
    pub fn len(&self) -> usize {
        self.pairs.len()
    }

    /// Whether there is no key.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.pairs.is_empty()
    }
}

impl fmt::Display for Variables {
    /// The form the game writes: no backslash in front of the first key.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (index, (key, value)) in self.pairs.iter().enumerate() {
            if index > 0 {
                f.write_str("\\")?;
            }
            write!(f, "{key}\\{value}")?;
        }
        Ok(())
    }
}

impl FromStr for Variables {
    type Err = Infallible;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        Ok(Self::parse(text))
    }
}

fn index_of(client_id: ClientId) -> Result<u32, HostError> {
    u32::try_from(client_id.get())
        .ok()
        .filter(|slot| *slot < MAX_CLIENTS)
        .map(|slot| CS_PLAYERS + slot)
        .ok_or(HostError::NoSuchPlayer)
}

/// The variables that the clients see of a player, for every [`Host`]: the name `n`, the team `t`,
/// the clan `cn` and `xcn` and the rest the game keeps in the configstring of the player.
pub trait PlayerVariablesExt: Host {
    /// The variables of the player.
    ///
    /// # Errors
    ///
    /// [`HostError::NoSuchPlayer`] for a slot a server does not have, and the errors of
    /// [`Host::configstring`].
    fn player_variables(&self, client_id: ClientId) -> Result<Variables, HostError> {
        self.configstring(index_of(client_id)?)
            .map(|text| Variables::parse(&text))
    }

    /// Gives the player the variables, so the clients see them.
    ///
    /// # Errors
    ///
    /// [`HostError::NoSuchPlayer`] for a slot a server does not have, and the errors of
    /// [`Host::set_configstring`].
    fn set_player_variables(
        &self,
        client_id: ClientId,
        variables: &Variables,
    ) -> Result<(), HostError> {
        self.set_configstring(index_of(client_id)?, &variables.to_string())
    }
}

impl<H: Host + ?Sized> PlayerVariablesExt for H {}

#[cfg(test)]
mod variables_tests {
    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use super::{PlayerVariablesExt, Variables};
    use crate::host::{Host, HostError};
    use crate::testing::MemoryHost;
    use crate::types::{CS_PLAYERS, ClientId};

    #[rstest]
    #[case(r"n\Ada\t\1", &[("n", "Ada"), ("t", "1")])]
    #[case(r"\n\Ada\t\1", &[("n", "Ada"), ("t", "1")])]
    #[case(r"n\Ada\t", &[("n", "Ada"), ("t", "")])]
    #[case(r"n\Ada\t\1\\x\2", &[("n", "Ada"), ("t", "1")])]
    #[case("", &[])]
    fn the_text_is_read_as_pairs(#[case] text: &str, #[case] expected: &[(&str, &str)]) {
        assert_eq!(Variables::parse(text).iter().collect::<Vec<_>>(), expected);
    }

    #[test]
    fn a_value_is_found_set_in_place_added_and_removed() {
        let mut variables: Variables = r"n\Ada\cn\ABC\t\1".parse().expect("never fails");

        assert_eq!(variables.get("cn"), Some("ABC"));
        assert_eq!(variables.get("xcn"), None);
        variables.set("cn", "XYZ");
        variables.set("xcn", "XYZ");
        assert_eq!(variables.to_string(), r"n\Ada\cn\XYZ\t\1\xcn\XYZ");
        assert_eq!(variables.remove("t"), Some("1".to_owned()));
        assert_eq!(variables.remove("t"), None);
        assert_eq!(variables.to_string(), r"n\Ada\cn\XYZ\xcn\XYZ");
        assert_eq!(variables.len(), 3);
        assert!(!variables.is_empty());
        assert_eq!(Variables::default().to_string(), "");
        assert!(Variables::default().is_empty());
    }

    #[test]
    fn the_variables_of_a_player_are_read_and_written_in_its_configstring() {
        let host = MemoryHost::default().with_configstring(CS_PLAYERS + 2, r"n\Ada\t\1");

        let mut variables = host
            .player_variables(ClientId::new(2))
            .expect("the configstring");
        variables.set("cn", "ABC");
        assert_eq!(
            host.set_player_variables(ClientId::new(2), &variables),
            Ok(())
        );

        assert_eq!(
            host.configstring(CS_PLAYERS + 2),
            Ok(r"n\Ada\t\1\cn\ABC".to_owned())
        );
    }

    #[rstest]
    #[case(-1)]
    #[case(64)]
    fn a_slot_a_server_does_not_have_is_no_player(#[case] slot: i32) {
        let host = MemoryHost::default();

        assert_eq!(
            host.player_variables(ClientId::new(slot)),
            Err(HostError::NoSuchPlayer)
        );
        assert_eq!(
            host.set_player_variables(ClientId::new(slot), &Variables::default()),
            Err(HostError::NoSuchPlayer)
        );
    }
}

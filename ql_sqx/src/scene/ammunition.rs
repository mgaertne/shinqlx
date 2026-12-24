//! How much ammunition of each weapon a player can have in a recorded match.

use alloc::collections::BTreeMap;
use alloc::string::String;

use crate::Weapon;
use crate::state::ARRAY_LENGTH;

/// The game types whose players are armed with the starting ammunition: Clan Arena, Domination,
/// Attack and Defend, and Red Rover.
const BY_STARTING_AMMUNITION: [u32; 4] = [4, 10, 11, 12];

/// The most the game lets players pick up.
fn pickup_limit(weapon: Weapon) -> Option<i16> {
    match weapon {
        Weapon::Machinegun | Weapon::LightningGun | Weapon::Plasmagun | Weapon::HeavyMachinegun => {
            Some(150)
        }
        Weapon::Chaingun => Some(200),
        Weapon::Shotgun
        | Weapon::GrenadeLauncher
        | Weapon::RocketLauncher
        | Weapon::Railgun
        | Weapon::Bfg
        | Weapon::Nailgun => Some(25),
        Weapon::ProximityLauncher => Some(5),
        Weapon::Gauntlet | Weapon::GrapplingHook | Weapon::Hands => None,
    }
}

/// The end of the name of the cvar `g_startingAmmo_…` of a weapon.
fn cvar_suffix(weapon: Weapon) -> Option<&'static str> {
    Some(match weapon {
        Weapon::Machinegun => "mg",
        Weapon::Shotgun => "sg",
        Weapon::GrenadeLauncher => "gl",
        Weapon::RocketLauncher => "rl",
        Weapon::LightningGun => "lg",
        Weapon::Railgun => "rg",
        Weapon::Plasmagun => "pg",
        Weapon::Bfg => "bfg",
        Weapon::Nailgun => "ng",
        Weapon::ProximityLauncher => "pl",
        Weapon::Chaingun => "cg",
        Weapon::HeavyMachinegun => "hmg",
        Weapon::Gauntlet | Weapon::GrapplingHook | Weapon::Hands => return None,
    })
}

/// What a recording tells about the ammunition of its match.
#[derive(Debug, Default)]
pub(crate) struct Ammunition {
    pub(crate) game_type: Option<u32>,
    /// The most anyone carried, by the numbers of the weapons.
    carried: [i16; ARRAY_LENGTH],
}

impl Ammunition {
    pub(crate) fn carried(&mut self, ammunition: &[i16; ARRAY_LENGTH]) {
        for (most, &now) in self.carried.iter_mut().zip(ammunition) {
            *most = now.max(*most);
        }
    }

    /// The most of its ammunition a player can have, with the descriptions of the recording.
    /// Recordings without the starting ammunition only tell what was carried.
    pub(crate) fn full(&self, weapon: Weapon, meta: &BTreeMap<String, String>) -> Option<i16> {
        let carried = usize::try_from(weapon.number())
            .ok()
            .and_then(|index| self.carried.get(index).copied())
            .filter(|&most| most > 0);
        let armed = self
            .game_type
            .is_some_and(|game_type| BY_STARTING_AMMUNITION.contains(&game_type));
        if armed {
            let starting = cvar_suffix(weapon)
                .and_then(|suffix| meta.get(&alloc::format!("g_startingAmmo_{suffix}")))
                .and_then(|value| value.parse().ok())
                .filter(|&most: &i16| most > 0);
            starting.max(carried)
        } else {
            self.game_type
                .and_then(|_| pickup_limit(weapon))
                .max(carried)
        }
    }
}

#[cfg(test)]
mod ammunition_tests {
    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use super::*;

    #[rstest]
    #[case::starting(Some(4), Some("20"), 12, Some(20))]
    #[case::more_than_at_the_start(Some(4), Some("20"), 30, Some(30))]
    #[case::not_told(Some(4), None, 12, Some(12))]
    #[case::picked_up(Some(0), Some("60"), 12, Some(25))]
    #[case::above_the_pickups(Some(9), None, 60, Some(60))]
    #[case::unknown_game(None, None, 12, Some(12))]
    #[case::never_had_any(Some(4), None, 0, None)]
    fn the_most_depends_on_the_game(
        #[case] game_type: Option<u32>,
        #[case] starting: Option<&str>,
        #[case] seen: i16,
        #[case] expected: Option<i16>,
    ) {
        let mut ammunition = Ammunition {
            game_type,
            ..Ammunition::default()
        };
        let mut carried = [0; ARRAY_LENGTH];
        carried[5] = seen;
        ammunition.carried(&carried);
        let meta = starting
            .map(|value| ("g_startingAmmo_rl".into(), value.into()))
            .into_iter()
            .collect();

        assert_eq!(ammunition.full(Weapon::RocketLauncher, &meta), expected);
    }
}

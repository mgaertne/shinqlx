use derive_more::Display;

use crate::domain::players::{PlayerCondition, PlayerStateView, Weapon};
use crate::python::prelude::*;
use crate::python::{Flight, Holdable, Powerups, Vector3, Weapons};

/// Information about a player's state in the game.
#[pyclass(
    module = "_shinqlx",
    name = "PlayerState",
    frozen,
    get_all,
    sequence,
    str
)]
#[derive(Debug, PartialEq, Display)]
#[display(
    "PlayerState(is_alive={is_alive}, position={position}, veclocity={velocity}, health={health}, \
    armor={armor}, noclip={noclip}, weapon={weapon}, weapons={weapons}, \
    ammo={ammo}, powerups={powerups}, holdable={holdable}, \
    flight={flight}, is_chatting={is_chatting}, is_frozen={is_frozen})"
)]
pub(crate) struct PlayerState {
    /// Whether the player is alive.
    pub(crate) is_alive: bool,
    /// The player's position.
    pub(crate) position: Vector3,
    /// The player's velocity.
    pub(crate) velocity: Vector3,
    /// The player's health.
    pub(crate) health: i32,
    /// The player's armor.
    pub(crate) armor: i32,
    /// Whether the player has noclip.
    pub(crate) noclip: bool,
    /// The weapon the player is currently using.
    pub(crate) weapon: i32,
    /// The player's weapons.
    pub(crate) weapons: Weapons,
    /// The player's ammo.
    pub(crate) ammo: Weapons,
    /// The player's powerups.
    pub(crate) powerups: Powerups,
    /// The player's holdable item.
    pub(crate) holdable: Holdable,
    /// The flight parameters.
    pub(crate) flight: Flight,
    /// Whether the player is currently chatting.
    pub(crate) is_chatting: bool,
    /// Whether the player is frozen (Freeze Tag).
    pub(crate) is_frozen: bool,
}

impl From<PlayerStateView> for PlayerState {
    fn from(view: PlayerStateView) -> Self {
        Self {
            is_alive: view.condition.contains(PlayerCondition::ALIVE),
            position: Vector3::from(view.position),
            velocity: Vector3::from(view.velocity),
            health: view.health,
            armor: view.armor,
            noclip: view.condition.contains(PlayerCondition::NOCLIP),
            weapon: view.weapon.map_or(0, Weapon::code),
            weapons: Weapons::from(view.weapons),
            ammo: Weapons::from(view.ammo),
            powerups: Powerups::from(view.powerups),
            holdable: view.holdable.into(),
            flight: Flight(
                view.flight_fuel,
                view.flight_max_fuel,
                view.flight_thrust,
                view.flight_refuel,
            ),
            is_chatting: view.condition.contains(PlayerCondition::CHATTING),
            is_frozen: view.condition.contains(PlayerCondition::FROZEN),
        }
    }
}

#[pymethods]
impl PlayerState {
    fn __repr__(&self) -> String {
        format!("{self}")
    }
}

#[cfg(test)]
mod player_state_tests {
    use pretty_assertions::assert_eq;

    use crate::python::{Holdable, PlayerState, pyshinqlx_test_support};

    #[test]
    fn player_state_from_view() {
        assert_eq!(
            PlayerState::from(pyshinqlx_test_support::default_player_state_view()),
            pyshinqlx_test_support::default_player_state()
        );
    }

    #[test]
    fn player_state_to_str() {
        assert_eq!(
            format!("{}", pyshinqlx_test_support::default_player_state()),
            "PlayerState(\
            is_alive=true, \
            position=Vector3(x=1, y=2, z=3), \
            veclocity=Vector3(x=4, y=5, z=6), \
            health=123, \
            armor=456, \
            noclip=true, \
            weapon=11, \
            weapons=Weapons(g=1, mg=1, sg=1, gl=0, rl=0, lg=0, rg=1, pg=1, bfg=1, gh=0, ng=0, pl=0, cg=1, hmg=1, hands=1), \
            ammo=Weapons(g=1, mg=2, sg=3, gl=4, rl=5, lg=6, rg=7, pg=8, bfg=9, gh=10, ng=11, pl=12, cg=13, hmg=14, hands=15), \
            powerups=Powerups(quad=12, battlesuit=34, haste=56, invisibility=78, regeneration=90, invulnerability=24), \
            holdable=kamikaze, \
            flight=Flight(fuel=12, max_fuel=34, thrust=56, refuel=78), \
            is_chatting=true, \
            is_frozen=true)"
        );
    }

    #[test]
    fn player_state_to_str_with_no_holdble() {
        let player_state = PlayerState {
            holdable: Holdable::None,
            ..pyshinqlx_test_support::default_player_state()
        };

        assert_eq!(
            format!("{}", player_state),
            "PlayerState(\
            is_alive=true, \
            position=Vector3(x=1, y=2, z=3), \
            veclocity=Vector3(x=4, y=5, z=6), \
            health=123, \
            armor=456, \
            noclip=true, \
            weapon=11, \
            weapons=Weapons(g=1, mg=1, sg=1, gl=0, rl=0, lg=0, rg=1, pg=1, bfg=1, gh=0, ng=0, pl=0, cg=1, hmg=1, hands=1), \
            ammo=Weapons(g=1, mg=2, sg=3, gl=4, rl=5, lg=6, rg=7, pg=8, bfg=9, gh=10, ng=11, pl=12, cg=13, hmg=14, hands=15), \
            powerups=Powerups(quad=12, battlesuit=34, haste=56, invisibility=78, regeneration=90, invulnerability=24), \
            holdable=None, \
            flight=Flight(fuel=12, max_fuel=34, thrust=56, refuel=78), \
            is_chatting=true, \
            is_frozen=true)"
        );
    }

    #[test]
    fn player_state_repr() {
        assert_eq!(
            pyshinqlx_test_support::default_player_state().__repr__(),
            "PlayerState(\
            is_alive=true, \
            position=Vector3(x=1, y=2, z=3), \
            veclocity=Vector3(x=4, y=5, z=6), \
            health=123, \
            armor=456, \
            noclip=true, \
            weapon=11, \
            weapons=Weapons(g=1, mg=1, sg=1, gl=0, rl=0, lg=0, rg=1, pg=1, bfg=1, gh=0, ng=0, pl=0, cg=1, hmg=1, hands=1), \
            ammo=Weapons(g=1, mg=2, sg=3, gl=4, rl=5, lg=6, rg=7, pg=8, bfg=9, gh=10, ng=11, pl=12, cg=13, hmg=14, hands=15), \
            powerups=Powerups(quad=12, battlesuit=34, haste=56, invisibility=78, regeneration=90, invulnerability=24), \
            holdable=kamikaze, \
            flight=Flight(fuel=12, max_fuel=34, thrust=56, refuel=78), \
            is_chatting=true, \
            is_frozen=true)"
        );
    }

    #[test]
    fn player_state_repr_with_no_holdable() {
        let player_state = PlayerState {
            holdable: Holdable::None,
            ..pyshinqlx_test_support::default_player_state()
        };

        assert_eq!(
            player_state.__repr__(),
            "PlayerState(\
            is_alive=true, \
            position=Vector3(x=1, y=2, z=3), \
            veclocity=Vector3(x=4, y=5, z=6), \
            health=123, \
            armor=456, \
            noclip=true, \
            weapon=11, \
            weapons=Weapons(g=1, mg=1, sg=1, gl=0, rl=0, lg=0, rg=1, pg=1, bfg=1, gh=0, ng=0, pl=0, cg=1, hmg=1, hands=1), \
            ammo=Weapons(g=1, mg=2, sg=3, gl=4, rl=5, lg=6, rg=7, pg=8, bfg=9, gh=10, ng=11, pl=12, cg=13, hmg=14, hands=15), \
            powerups=Powerups(quad=12, battlesuit=34, haste=56, invisibility=78, regeneration=90, invulnerability=24), \
            holdable=None, \
            flight=Flight(fuel=12, max_fuel=34, thrust=56, refuel=78), \
            is_chatting=true, \
            is_frozen=true)"
        );
    }
}

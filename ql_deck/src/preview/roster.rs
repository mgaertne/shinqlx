//! The list of those who play, in the order the user wants.

use alloc::vec::Vec;

use ql_sqx::Team;
use ql_sqx::scene::Scene;

/// What the list is sorted by before the client numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Order {
    pub(super) teams: bool,
    pub(super) alive_first: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Entry<'a> {
    pub(super) client: u8,
    pub(super) name: &'a str,
    pub(super) colored: &'a str,
    pub(super) team: Team,
    /// Health and armor, `None` for the dead.
    pub(super) condition: Option<(i16, i16)>,
}

fn rank(team: Team) -> u8 {
    match team {
        Team::Red => 0,
        Team::Blue => 1,
        Team::Free => 2,
        Team::Spectator => 3,
    }
}

/// Those in the picture and those of the teams who are out for now.
#[must_use]
pub(super) fn roster(scene: &Scene, order: Order) -> Vec<Entry<'_>> {
    let playing = scene.players.iter().map(|player| Entry {
        client: player.client,
        name: &player.name,
        colored: &player.colored_name,
        team: player.team,
        condition: player.alive.then_some((player.health, player.armor)),
    });
    let out = scene.out.iter().map(|player| Entry {
        client: player.client,
        name: &player.name,
        colored: &player.colored_name,
        team: player.team,
        condition: None,
    });
    let mut entries: Vec<Entry<'_>> = playing.chain(out).collect();
    entries.sort_by_key(|entry| {
        (
            order.teams.then(|| rank(entry.team)),
            order.alive_first && entry.condition.is_none(),
            entry.client,
        )
    });
    entries
}

#[cfg(test)]
mod roster_tests {
    use alloc::vec;

    use pretty_assertions::assert_eq;
    use ql_sqx::scene::{Player, Spectating};
    use rstest::rstest;

    use super::*;
    use crate::preview::test_scenes::player;

    fn of(client: u8, team: Team, alive: bool) -> Player {
        Player {
            team,
            alive,
            ..player(client)
        }
    }

    #[rstest]
    #[case::by_number(false, false, [0, 1, 2, 3, 4])]
    #[case::teams(true, false, [1, 3, 4, 0, 2])]
    #[case::alive(false, true, [0, 3, 4, 1, 2])]
    #[case::both(true, true, [3, 4, 1, 0, 2])]
    fn players_are_sorted_as_wanted(
        #[case] teams: bool,
        #[case] alive_first: bool,
        #[case] expected: [u8; 5],
    ) {
        let scene = Scene {
            players: vec![
                of(0, Team::Blue, true),
                of(1, Team::Red, false),
                of(3, Team::Red, true),
                of(4, Team::Red, true),
            ],
            out: vec![Spectating {
                client: 2,
                name: "Waiting".into(),
                colored_name: "Waiting".into(),
                team: Team::Blue,
            }],
            ..Scene::default()
        };

        let sorted = roster(&scene, Order { teams, alive_first });

        let clients: Vec<u8> = sorted.iter().map(|entry| entry.client).collect();
        assert_eq!(clients, expected);
    }
}

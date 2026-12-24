//! Who the view goes to while the followed player is dead, if it follows the killers.

use alloc::string::String;
use alloc::{format, vec};
use core::time::Duration;

use ql_sqx::scene::{Marker, MarkerKind, Scene};

use super::moments;

/// The choices for how long the view stays with a player who died.
pub(super) const DELAYS: [Duration; 5] = [
    Duration::from_secs(1),
    Duration::from_secs(2),
    DEFAULT_DELAY,
    Duration::from_secs(5),
    Duration::from_secs(10),
];
pub(super) const DEFAULT_DELAY: Duration = Duration::from_secs(3);

pub(super) fn delay_title(delay: Duration) -> String {
    format!("{} s", delay.as_secs())
}

#[derive(Debug, Clone, Copy)]
struct Death {
    at: Duration,
    killer: Option<u8>,
}

fn deaths(markers: &[Marker], of: u8) -> impl Iterator<Item = Death> {
    markers.iter().filter_map(move |marker| match marker.kind {
        MarkerKind::Kill {
            victim_client,
            killer_client,
            ..
        } if victim_client == of && moments::is_frag(&marker.kind) => Some(Death {
            at: marker.at,
            killer: killer_client,
        }),
        _ => None,
    })
}

fn last_death(markers: &[Marker], of: u8, until: Duration) -> Option<Death> {
    deaths(markers, of)
        .take_while(|death| death.at <= until)
        .last()
}

fn round_started(markers: &[Marker], after: Duration, until: Duration) -> bool {
    markers.iter().any(|marker| {
        matches!(marker.kind, MarkerKind::RoundStart { .. })
            && marker.at > after
            && marker.at <= until
    })
}

/// Someone alive to look at without a killer to go to: of the team of `followed` if one of them is.
pub(super) fn successor(scene: &Scene, followed: u8) -> Option<u8> {
    let playing = scene
        .players
        .iter()
        .map(|player| (player.client, player.team));
    let out = scene.out.iter().map(|other| (other.client, other.team));
    let team = playing
        .chain(out)
        .find(|&(client, _)| client == followed)
        .map(|(_, team)| team);
    scene
        .players
        .iter()
        .filter(|player| player.alive && player.client != followed)
        .min_by_key(|player| (Some(player.team) != team, player.client))
        .map(|player| player.client)
}

/// The player to look at instead of `followed` at `time`: after a death the killer, after the death
/// of that one the next killer, and so on, each `delay` after the death. Where there is no killer to
/// go to, `otherwise` may name someone alive. `None` while the followed player is alive, shortly
/// after the death and while the view stays with the followed player.
pub(super) fn stand_in(
    markers: &[Marker],
    followed: u8,
    time: Duration,
    delay: Duration,
    alive: impl Fn(u8, Duration) -> bool,
    otherwise: impl Fn(Duration) -> Option<u8>,
) -> Option<u8> {
    if alive(followed, time) {
        return None;
    }
    let mut death = last_death(markers, followed, time)?;
    // A new round brings everyone back, so an older death does not explain an absence.
    if round_started(markers, death.at, time) {
        return None;
    }
    let mut watched = followed;
    let mut switch = death.at + delay;
    // Those who are not to be gone to again before time has moved on.
    let mut passed = vec![followed];
    while switch <= time {
        let killer = death.killer.filter(|killer| !passed.contains(killer));
        let living = killer.filter(|&killer| alive(killer, switch));
        if living.is_none()
            && let Some(killer) = killer
            && let Some(earlier) = last_death(markers, killer, switch)
        {
            passed.push(killer);
            death = earlier;
            continue;
        }
        let Some(next) = living.or_else(|| otherwise(switch)) else {
            break;
        };
        watched = next;
        passed = vec![followed, next];
        let Some(later) = deaths(markers, next).find(|death| death.at > switch && death.at <= time)
        else {
            break;
        };
        death = later;
        switch = death.at + delay;
    }
    Some(watched).filter(|&watched| watched != followed)
}

#[cfg(test)]
mod follow_tests {
    use alloc::vec;
    use alloc::vec::Vec;

    use pretty_assertions::assert_eq;
    use ql_sqx::Team;
    use ql_sqx::scene::Player;
    use rstest::rstest;

    use super::*;
    use crate::preview::test_scenes;

    const SECOND: Duration = Duration::from_secs(1);

    /// Everyone is alive until the first death and stays dead, as in a round.
    fn survives(markers: &[Marker]) -> impl Fn(u8, Duration) -> bool {
        |client, at| deaths(markers, client).all(|death| death.at > at)
    }

    fn watched(markers: &[Marker], second: u64) -> Option<u8> {
        let time = SECOND * second as u32;
        stand_in(markers, 0, time, DEFAULT_DELAY, survives(markers), |_| None)
    }

    /// As `watched`, with the players up to number 3 to go to if there is no killer.
    fn watched_or_another(markers: &[Marker], second: u64) -> Option<u8> {
        let time = SECOND * second as u32;
        let another = |at| (1..=3).find(|&client| survives(markers)(client, at));
        stand_in(markers, 0, time, DEFAULT_DELAY, survives(markers), another)
    }

    #[rstest]
    #[case::alive(9, None)]
    #[case::just_died(12, None)]
    #[case::with_the_killer(13, Some(1))]
    #[case::the_killer_just_died(22, Some(1))]
    #[case::with_the_next_killer(23, Some(2))]
    #[case::who_survives(60, Some(2))]
    fn the_view_goes_from_killer_to_killer(#[case] second: u64, #[case] expected: Option<u8>) {
        let markers: Vec<Marker> = vec![test_scenes::kill(10, 1, 0), test_scenes::kill(20, 2, 1)];

        assert_eq!(watched(&markers, second), expected);
    }

    #[rstest]
    #[case::sooner(1, 11, Some(1))]
    #[case::not_yet(10, 19, None)]
    #[case::later(10, 20, Some(1))]
    fn the_view_stays_as_long_as_wanted(
        #[case] delay: u32,
        #[case] second: u32,
        #[case] expected: Option<u8>,
    ) {
        let markers = vec![test_scenes::kill(10, 1, 0)];

        let found = stand_in(
            &markers,
            0,
            SECOND * second,
            SECOND * delay,
            survives(&markers),
            |_| None,
        );

        assert_eq!(found, expected);
    }

    #[test]
    fn a_killer_who_is_dead_already_is_passed_over() {
        let markers = vec![test_scenes::kill(10, 1, 0), test_scenes::kill(11, 2, 1)];

        assert_eq!(watched(&markers, 13), Some(2));
    }

    #[rstest]
    #[case::by_the_own_hand(vec![test_scenes::kill(10, 0, 0)], Some(1))]
    #[case::each_other(vec![test_scenes::kill(10, 1, 0), test_scenes::kill(11, 0, 1)], Some(2))]
    fn without_a_living_killer_the_view_stays_or_goes_to_another(
        #[case] markers: Vec<Marker>,
        #[case] another: Option<u8>,
    ) {
        assert_eq!(watched(&markers, 20), None);
        assert_eq!(watched_or_another(&markers, 12), None);
        assert_eq!(watched_or_another(&markers, 20), another);
    }

    #[test]
    fn the_view_stays_with_a_killer_who_died_by_the_own_hand() {
        let markers = vec![test_scenes::kill(10, 1, 0), test_scenes::kill(20, 1, 1)];

        assert_eq!(watched(&markers, 30), Some(1));
        assert_eq!(watched_or_another(&markers, 22), Some(1));
        assert_eq!(watched_or_another(&markers, 23), Some(2));
    }

    #[test]
    fn after_another_player_the_view_goes_to_their_killer() {
        let markers = vec![test_scenes::kill(10, 0, 0), test_scenes::kill(20, 3, 1)];

        assert_eq!(watched_or_another(&markers, 19), Some(1));
        assert_eq!(watched_or_another(&markers, 23), Some(3));
    }

    #[test]
    fn a_player_who_is_back_is_followed_again() {
        let markers = vec![test_scenes::kill(10, 1, 0)];

        let back = stand_in(
            &markers,
            0,
            SECOND * 40,
            DEFAULT_DELAY,
            |_, _| true,
            |_| Some(1),
        );

        assert_eq!(back, None);
    }

    #[test]
    fn an_absence_after_a_new_round_is_not_explained_by_an_older_death() {
        let markers = vec![
            test_scenes::kill(10, 1, 0),
            test_scenes::marker(30, MarkerKind::RoundStart { number: 2 }),
        ];

        assert_eq!(watched(&markers, 20), Some(1));
        assert_eq!(watched(&markers, 31), None);
    }

    #[test]
    fn a_killer_who_came_back_can_be_gone_to_again() {
        let markers = vec![
            test_scenes::kill(10, 1, 0),
            test_scenes::kill(20, 2, 1),
            test_scenes::kill(30, 1, 2),
        ];
        // Player 1 respawns at once, as in games without rounds.
        let alive = |client: u8, at: Duration| match client {
            0 => false,
            1 => true,
            _ => at < SECOND * 30,
        };

        let found = stand_in(&markers, 0, SECOND * 40, DEFAULT_DELAY, alive, |_| None);

        assert_eq!(found, Some(1));
    }

    #[rstest]
    #[case::a_teammate_first(&[(1, Team::Blue, true), (2, Team::Red, true)], Some(2))]
    #[case::an_opponent_if_the_team_is_dead(
        &[(1, Team::Blue, true), (2, Team::Red, false)],
        Some(1)
    )]
    #[case::nobody(&[(1, Team::Blue, false)], None)]
    fn another_player_is_a_living_teammate_if_there_is_one(
        #[case] others: &[(u8, Team, bool)],
        #[case] expected: Option<u8>,
    ) {
        let others = others.iter().map(|&(client, team, alive)| Player {
            team,
            alive,
            ..test_scenes::player(client)
        });
        let dead = Player {
            alive: false,
            ..test_scenes::player(0)
        };
        let scene = Scene {
            players: core::iter::once(dead).chain(others).collect(),
            ..Scene::default()
        };

        assert_eq!(successor(&scene, 0), expected);
    }
}

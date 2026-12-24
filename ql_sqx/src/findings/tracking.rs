//! Hitscan weapons fired while the view is on an enemy, compared with the other players.
//!
//! The view is the one of the player state, so the same measure works for every player of a
//! frame. What counts is the share of the firing frames with the view on the nearest enemy,
//! against the average of the other human players of the recording: a good player is a bit above
//! it, aim assistance far above. Bots are neither judged nor part of the average.

use alloc::collections::BTreeMap;
use alloc::vec::Vec;
use core::time::Duration;

use super::game::Game;
use super::{Finding, FindingKind};
use crate::{Frame, PlayerState, Team, Weapon};

/// The flag of a player state that is set while the player fires.
const EF_FIRING: u32 = 0x100;
/// Half the width of the part of a player that a shot has to meet.
const TARGET_RADIUS: f32 = 16.0;
/// How many moments are kept for a player.
const MOMENTS_KEPT: usize = 20;
/// The least time between two moments.
const MOMENT_SPACING: Duration = Duration::from_secs(1);

#[derive(Debug, Default)]
struct Tally {
    firing: u32,
    on_target: u32,
    moments: Vec<Duration>,
}

/// Follows how well the view of the players stays on their enemies while they fire.
#[derive(Debug, Default)]
pub(super) struct Tracking {
    tallies: BTreeMap<usize, Tally>,
}

fn fires_hitscan(state: &PlayerState) -> bool {
    state.flags() & EF_FIRING != 0
        && matches!(
            state.weapon(),
            Some(Weapon::Machinegun | Weapon::LightningGun | Weapon::Railgun | Weapon::Shotgun)
        )
}

fn direction(pitch: f32, yaw: f32) -> [f32; 3] {
    let (pitch, yaw) = (pitch.to_radians(), yaw.to_radians());
    [
        pitch.cos() * yaw.cos(),
        pitch.cos() * yaw.sin(),
        -pitch.sin(),
    ]
}

/// How far off the target the view of the shooter is, in the angles under which the target is
/// seen; up to `1` the view is on the target.
fn off_target(shooter: &PlayerState, target: &PlayerState) -> f32 {
    let angles = shooter.view_angles();
    let aim = direction(angles[0], angles[1]);
    let (eye, middle) = (shooter.origin(), target.origin());
    let to: [f32; 3] = core::array::from_fn(|axis| {
        let height = if axis == 2 {
            shooter.view_height() as f32
        } else {
            0.0
        };
        middle[axis] - eye[axis] - height
    });
    let distance = to
        .iter()
        .map(|part| part * part)
        .sum::<f32>()
        .sqrt()
        .max(1.0);
    let cosine = aim
        .iter()
        .zip(to)
        .map(|(a, b)| a * b / distance)
        .sum::<f32>();
    cosine.clamp(-1.0, 1.0).acos() / (TARGET_RADIUS / distance).atan()
}

impl Tracking {
    /// To be told about every frame after the game has seen it.
    pub(super) fn frame(&mut self, game: &Game, frame: &Frame) {
        let playing: Vec<&(u8, PlayerState)> = frame
            .players
            .iter()
            .filter(|(client, _)| game.plays(*client))
            .collect();
        for (client, state) in &playing {
            if !fires_hitscan(state) || !game.is_human(*client) {
                continue;
            }
            let Some(stay) = game.stay_of(*client) else {
                continue;
            };
            let team = game.team(*client);
            let nearest = playing
                .iter()
                .filter(|(other, _)| {
                    other != client && (team == Some(Team::Free) || game.team(*other) != team)
                })
                .map(|(_, enemy)| off_target(state, enemy))
                .min_by(f32::total_cmp);
            let Some(off) = nearest else {
                continue;
            };
            let at = game.since_begin(frame.server_time);
            let tally = self.tallies.entry(stay).or_default();
            tally.firing += 1;
            if off <= 1.0 {
                tally.on_target += 1;
                let spaced = tally
                    .moments
                    .last()
                    .is_none_or(|last| at.saturating_sub(*last) >= MOMENT_SPACING);
                if spaced && tally.moments.len() < MOMENTS_KEPT {
                    tally.moments.push(at);
                }
            }
        }
    }

    /// The players whose share is at least `percent` and `factor` times the average of the other
    /// players with at least `frames` firing frames.
    pub(super) fn findings<'a>(
        &'a self,
        game: &'a Game,
        frames: u32,
        percent: u32,
        factor: u32,
    ) -> impl Iterator<Item = Finding> + 'a {
        let shares: Vec<(usize, f64)> = self
            .tallies
            .iter()
            .filter(|(_, tally)| tally.firing >= frames.max(1))
            .map(|(stay, tally)| (*stay, f64::from(tally.on_target) / f64::from(tally.firing)))
            .collect();
        shares.clone().into_iter().filter_map(move |(stay, share)| {
            let others: Vec<f64> = shares
                .iter()
                .filter(|(other, _)| *other != stay)
                .map(|(_, share)| *share)
                .collect();
            if others.is_empty() {
                return None;
            }
            let average = others.iter().sum::<f64>() / others.len() as f64;
            let reached =
                share * 100.0 >= f64::from(percent) && share >= average * f64::from(factor);
            let tally = self.tallies.get(&stay).filter(|_| reached)?;
            Some(Finding {
                stay: game.stay(stay)?.clone(),
                kind: FindingKind::Tracking {
                    on_target: tally.on_target,
                    firing: tally.firing,
                    others_percent: (average * 100.0).round() as u32,
                },
                moments: tally.moments.clone(),
            })
        })
    }
}

#[cfg(test)]
mod tracking_tests {
    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use crate::findings::test_recording::{Script, find_in, kinds};
    use crate::findings::{FindingKind, Scope};

    const SECONDS: i32 = 10;
    /// Frames of a script last 25 ms, so ten seconds are 400 firing frames.
    const FRAMES: u32 = 400;

    /// Three players in a free for all; each fires at the given yaw for ten seconds, and `on_share`
    /// of the frames of the first one go to the yaw that meets its enemy.
    fn script(yaws: [(f32, f32); 3], on_share: [u32; 3]) -> Script {
        let mut script = Script::match_with(&[(0, 0), (1, 0), (2, 0)]);
        script.place(1, [500.0, 0.0, 0.0]);
        script.place(2, [0.0, 500.0, 0.0]);
        for (client, ((on, off), share)) in (0..).zip(yaws.into_iter().zip(on_share)) {
            let on_time = i32::try_from(share).expect("small") * 25;
            script.fire(client, 1000, 1000 + on_time, on);
            script.fire(client, 1000 + on_time, 1000 + SECONDS * 1000, off);
        }
        script.frames_until(1000 + SECONDS * 1000 + 100);
        script
    }

    /// Each player meets an enemy with this yaw and none with the other one.
    const AIMS: [(f32, f32); 3] = [(0.0, 180.0), (180.0, 90.0), (270.0, 0.0)];

    #[test]
    #[cfg_attr(
        miri,
        ignore = "plays a made-up match frame by frame, which takes minutes in Miri"
    )]
    fn a_share_far_above_the_others_is_found() {
        let found = find_in(&script(AIMS, [200, 20, 20]), Scope::Match);

        assert_eq!(
            kinds(&found),
            [FindingKind::Tracking {
                on_target: 200,
                firing: FRAMES,
                others_percent: 5
            }]
        );
        assert!(!found[0].moments.is_empty());
    }

    #[rstest]
    #[case::everybody_alike([200, 200, 200])]
    #[case::too_small_a_share([40, 0, 0])]
    #[case::not_far_above_the_others([200, 100, 100])]
    #[cfg_attr(
        miri,
        ignore = "plays a made-up match frame by frame, which takes minutes in Miri"
    )]
    fn other_shares_are_not_found(#[case] share: [u32; 3]) {
        assert_eq!(kinds(&find_in(&script(AIMS, share), Scope::Match)), []);
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "plays a made-up match frame by frame, which takes minutes in Miri"
    )]
    fn a_player_who_fires_too_little_is_not_found() {
        let mut script = Script::match_with(&[(0, 0), (1, 0), (2, 0)]);
        script.place(1, [500.0, 0.0, 0.0]);
        script.place(2, [0.0, 500.0, 0.0]);
        script.fire(0, 1000, 2000, 0.0);
        script.fire(1, 1000, 11_000, 90.0);
        script.fire(2, 1000, 11_000, 0.0);
        script.frames_until(11_100);

        assert_eq!(kinds(&find_in(&script, Scope::Match)), []);
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "plays a made-up match frame by frame, which takes minutes in Miri"
    )]
    fn a_bot_is_not_judged() {
        let mut bot_aims = script(AIMS, [200, 20, 20]);
        bot_aims.bot(0);

        assert_eq!(kinds(&find_in(&bot_aims, Scope::Match)), []);
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "plays a made-up match frame by frame, which takes minutes in Miri"
    )]
    fn a_bot_is_not_part_of_the_average() {
        let mut bot_among_the_others = script(AIMS, [120, 200, 20]);
        bot_among_the_others.bot(1);

        assert_eq!(
            kinds(&find_in(&bot_among_the_others, Scope::Match)),
            [FindingKind::Tracking {
                on_target: 120,
                firing: FRAMES,
                others_percent: 5
            }]
        );
    }
}

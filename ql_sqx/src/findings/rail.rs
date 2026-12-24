//! Railgun hits fired in the very first command that aimed at the target.
//!
//! The view of a command is its angles plus the offsets of the player state; positions are taken
//! between the frames around the time of the command. Hits whose firing command does not aim at
//! the target in this model are left out, so that the model cannot make findings of its own.

use alloc::collections::{BTreeMap, VecDeque};
use alloc::vec::Vec;
use core::time::Duration;

use super::game::Game;
use super::{Finding, FindingKind};
use crate::{Damage, Input, MeansOfDeath, Shot, Weapon};

/// Commands kept per client to look back from a shot.
const COMMANDS_KEPT: usize = 64;
/// Half the width of a player as the crosshair has to meet it.
const TARGET_RADIUS: f32 = 22.0;
/// How far off a command may aim, in target radii, and still count as aiming at the target.
const ON_TARGET: f32 = 1.5;
/// The height of the middle of a player above its position.
const TARGET_MIDDLE: f32 = 4.0;

#[derive(Debug)]
struct Pending {
    shot: Shot,
    victim: Option<u8>,
}

#[derive(Debug, Default)]
struct Tally {
    hits: u32,
    moments: Vec<Duration>,
}

/// Follows railgun shots and the aim of the commands before them.
#[derive(Debug, Default)]
pub(super) struct Rail {
    commands: BTreeMap<u8, VecDeque<Input>>,
    pending: Vec<Pending>,
    tallies: BTreeMap<usize, Tally>,
}

fn short_to_degrees(angle: i32) -> f32 {
    f32::from(angle as u16 as i16) * 360.0 / 65536.0
}

fn direction(pitch: f32, yaw: f32) -> [f32; 3] {
    let (pitch, yaw) = (pitch.to_radians(), yaw.to_radians());
    [
        pitch.cos() * yaw.cos(),
        pitch.cos() * yaw.sin(),
        -pitch.sin(),
    ]
}

/// How far off the target a command aims, in target radii.
fn off_target(game: &Game, command: &Input, victim: u8) -> Option<f32> {
    let shooter = game.body_at(command.client, command.server_time)?;
    let target = game.body_at(victim, command.server_time)?;
    let to: [f32; 3] = core::array::from_fn(|axis| {
        let eye = shooter.origin[axis] + if axis == 2 { shooter.view_height } else { 0.0 };
        let middle = target.origin[axis] + if axis == 2 { TARGET_MIDDLE } else { 0.0 };
        middle - eye
    });
    let distance = to
        .iter()
        .map(|part| part * part)
        .sum::<f32>()
        .sqrt()
        .max(1.0);
    let pitch = short_to_degrees(command.angles[0].wrapping_add(shooter.delta_angles[0]))
        .clamp(-90.0, 90.0);
    let yaw = short_to_degrees(command.angles[1].wrapping_add(shooter.delta_angles[1]));
    let aim = direction(pitch, yaw);
    let cosine = aim
        .iter()
        .zip(to)
        .map(|(a, b)| a * b / distance)
        .sum::<f32>();
    let off = cosine.clamp(-1.0, 1.0).acos();
    Some(off / (TARGET_RADIUS / distance).atan())
}

impl Rail {
    pub(super) fn command(&mut self, input: &Input) {
        let commands = self.commands.entry(input.client).or_default();
        commands.push_back(*input);
        if commands.len() > COMMANDS_KEPT {
            commands.pop_front();
        }
    }

    pub(super) fn shot(&mut self, game: &Game, shot: &Shot) {
        if shot.weapon() == Some(Weapon::Railgun) && game.plays(shot.client) {
            self.pending.push(Pending {
                shot: *shot,
                victim: None,
            });
        }
    }

    pub(super) fn damage(&mut self, damage: &Damage) {
        if !matches!(
            damage.means(),
            Some(MeansOfDeath::Railgun | MeansOfDeath::RailgunHeadshot)
        ) {
            return;
        }
        let attacker = damage
            .attacker
            .and_then(|attacker| u8::try_from(attacker).ok());
        if let Some(pending) = self
            .pending
            .iter_mut()
            .find(|pending| Some(pending.shot.client) == attacker && pending.victim.is_none())
        {
            pending.victim = Some(damage.target);
        }
    }

    /// Judges the hits since the frame before, now that the frame after them is known.
    pub(super) fn frame(&mut self, game: &Game) {
        for pending in core::mem::take(&mut self.pending) {
            if let Some(victim) = pending.victim {
                self.judge(game, &pending.shot, victim);
            }
        }
    }

    fn judge(&mut self, game: &Game, shot: &Shot, victim: u8) {
        let Some(stay) = game.stay_of(shot.client) else {
            return;
        };
        let Some(commands) = self.commands.get(&shot.client) else {
            return;
        };
        let mut before_shot = commands
            .iter()
            .rev()
            .filter(|command| command.server_time <= shot.command_time);
        let (Some(firing), Some(earlier)) = (before_shot.next(), before_shot.next()) else {
            return;
        };
        if off_target(game, firing, victim).is_none_or(|off| off > ON_TARGET) {
            return;
        }
        let Some(earlier_aim) = off_target(game, earlier, victim) else {
            return;
        };
        let tally = self.tallies.entry(stay).or_default();
        tally.hits += 1;
        if earlier_aim > ON_TARGET {
            tally.moments.push(game.since_begin(shot.command_time));
        }
    }

    pub(super) fn left(&mut self, client: u8) {
        self.commands.remove(&client);
    }

    pub(super) fn findings<'a>(
        &'a self,
        game: &'a Game,
        hits: u32,
        percent: u32,
    ) -> impl Iterator<Item = Finding> + 'a {
        self.tallies.iter().filter_map(move |(stay, tally)| {
            let first = u32::try_from(tally.moments.len()).unwrap_or(u32::MAX);
            let share_reached =
                u64::from(first) * 100 >= u64::from(percent) * u64::from(tally.hits);
            (first >= hits && share_reached).then_some(())?;
            Some(Finding {
                stay: game.stay(*stay)?.clone(),
                kind: FindingKind::RailFirstCommand {
                    first,
                    hits: tally.hits,
                },
                moments: tally.moments.clone(),
            })
        })
    }
}

#[cfg(test)]
mod rail_tests {
    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use crate::findings::test_recording::{Script, find_in, kinds};
    use crate::findings::{FindingKind, Scope};

    /// A short of 360/65536 degrees for 30 degrees to the left.
    const AWAY: i32 = 5461;

    /// Hits on a target straight ahead; `aimed` commands before each shot already point at it.
    fn hits(count: i32, aimed: i32, firing_on_target: bool) -> Script {
        let mut script = Script::match_with(&[(0, 1), (1, 2)]);
        script.place(1, [500.0, 0.0, -4.0]);
        let mut time = 1000;
        for _ in 0..count {
            script.play(0, time, time + 200, |_, mut input| {
                input.angles[1] = AWAY;
                input
            });
            time += 208;
            for _ in 0..aimed {
                script.input(0, time, |input| input.angles[1] = 0);
                time += 8;
            }
            let fire_angle = if firing_on_target { 0 } else { AWAY };
            script.input(0, time, |input| input.angles[1] = fire_angle);
            script.rail_hit(0, 1, time);
            time += 8;
        }
        script.frames_until(time + 100);
        script
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "plays a made-up match frame by frame, which takes minutes in Miri"
    )]
    fn hits_in_the_first_command_on_target_are_found() {
        let found = find_in(&hits(6, 0, true), Scope::Match);

        assert_eq!(
            kinds(&found),
            [FindingKind::RailFirstCommand { first: 6, hits: 6 }]
        );
        assert_eq!(found[0].moments.len(), 6);
    }

    #[rstest]
    #[case::too_few_hits(5, 0, true)]
    #[case::aimed_before(6, 3, true)]
    #[case::firing_off_target_in_the_model(6, 0, false)]
    #[cfg_attr(
        miri,
        ignore = "plays a made-up match frame by frame, which takes minutes in Miri"
    )]
    fn other_hits_are_not_found(
        #[case] count: i32,
        #[case] aimed: i32,
        #[case] firing_on_target: bool,
    ) {
        assert_eq!(
            kinds(&find_in(
                &hits(count, aimed, firing_on_target),
                Scope::Match
            )),
            []
        );
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "plays a made-up match frame by frame, which takes minutes in Miri"
    )]
    fn a_small_share_among_many_hits_is_not_found() {
        let mut script = hits(6, 0, true);
        script.extend(hits(20, 3, true), 10_000);

        assert_eq!(kinds(&find_in(&script, Scope::Match)), []);
    }
}

//! Players who hurt their team mates.

use alloc::collections::BTreeMap;
use alloc::vec::Vec;
use core::time::Duration;

use super::game::Game;
use super::{Finding, FindingKind};
use crate::{Damage, MeansOfDeath, Team};

#[derive(Debug, Default)]
struct Tally {
    damage: u32,
    moments: Vec<Duration>,
}

/// The health and armor team mates lose through a player.
#[derive(Debug, Default)]
pub(super) struct TeamDamage {
    tallies: BTreeMap<usize, Tally>,
}

impl TeamDamage {
    pub(super) fn damage(&mut self, game: &Game, damage: &Damage) {
        // Spawning or teleporting onto a team mate is no attack.
        if !game.counts() || damage.means() == Some(MeansOfDeath::Telefrag) {
            return;
        }
        let Some(attacker) = damage
            .attacker
            .and_then(|attacker| u8::try_from(attacker).ok())
            .filter(|&attacker| attacker != damage.target)
        else {
            return;
        };
        let same_team = matches!(
            (game.team(attacker), game.team(damage.target)),
            (Some(Team::Red), Some(Team::Red)) | (Some(Team::Blue), Some(Team::Blue))
        );
        let lost = damage
            .health_lost
            .max(0)
            .saturating_add(damage.armor_lost.max(0));
        let (Some(stay), Ok(lost @ 1..)) = (game.stay_of(attacker), u32::try_from(lost)) else {
            return;
        };
        if same_team {
            let tally = self.tallies.entry(stay).or_default();
            tally.damage = tally.damage.saturating_add(lost);
            tally.moments.push(game.since_begin(game.server_time()));
        }
    }

    pub(super) fn findings<'a>(
        &'a self,
        game: &'a Game,
        threshold: u32,
    ) -> impl Iterator<Item = Finding> + 'a {
        self.tallies
            .iter()
            .filter(move |(_, tally)| tally.damage >= threshold)
            .filter_map(|(stay, tally)| {
                Some(Finding {
                    stay: game.stay(*stay)?.clone(),
                    kind: FindingKind::TeamDamage {
                        damage: tally.damage,
                    },
                    moments: tally.moments.clone(),
                })
            })
    }
}

#[cfg(test)]
mod team_damage_tests {
    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use crate::MeansOfDeath;
    use crate::findings::test_recording::{Script, find_in, kinds};
    use crate::findings::{FindingKind, Scope};

    #[rstest]
    #[case::team_mate(1, MeansOfDeath::Rocket, vec![FindingKind::TeamDamage { damage: 120 }])]
    #[case::enemy(2, MeansOfDeath::Rocket, vec![])]
    #[case::telefrag(1, MeansOfDeath::Telefrag, vec![])]
    #[cfg_attr(
        miri,
        ignore = "plays a made-up match frame by frame, which takes minutes in Miri"
    )]
    fn damage_to_team_mates_is_found(
        #[case] target_team: u8,
        #[case] means: MeansOfDeath,
        #[case] expected: Vec<FindingKind>,
    ) {
        let mut script = Script::match_with(&[(0, 1), (1, target_team)]);
        script.frames_until(2000);
        script.damage(0, 1, means, 60);
        script.frames_until(3000);
        script.damage(0, 1, means, 60);
        script.frames_until(4000);

        assert_eq!(kinds(&find_in(&script, Scope::Match)), expected);
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "plays a made-up match frame by frame, which takes minutes in Miri"
    )]
    fn little_damage_is_not_found() {
        let mut script = Script::match_with(&[(0, 1), (1, 1)]);
        script.frames_until(2000);
        script.damage(0, 1, MeansOfDeath::Plasma, 40);
        script.frames_until(3000);

        assert_eq!(kinds(&find_in(&script, Scope::Match)), []);
    }
}

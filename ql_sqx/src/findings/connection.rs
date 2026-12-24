//! Players whose commands pause again and again while they play.

use alloc::collections::BTreeMap;
use alloc::vec::Vec;
use core::time::Duration;

use super::game::Game;
use super::{Finding, FindingKind};
use crate::Input;

#[derive(Debug, Default)]
struct Tally {
    longest: Duration,
    moments: Vec<Duration>,
}

/// Pauses between two commands of a playing player.
#[derive(Debug, Default)]
pub(super) struct Connection {
    last: BTreeMap<u8, i32>,
    tallies: BTreeMap<usize, Tally>,
}

impl Connection {
    pub(super) fn command(&mut self, game: &Game, input: &Input, gap: Duration) {
        let Some(stay) = game
            .stay_of(input.client)
            .filter(|_| game.plays(input.client))
        else {
            self.last.remove(&input.client);
            return;
        };
        let Some(before) = self.last.insert(input.client, input.server_time) else {
            return;
        };
        let pause = game
            .since_begin(input.server_time)
            .saturating_sub(game.since_begin(before));
        if pause >= gap {
            let tally = self.tallies.entry(stay).or_default();
            tally.longest = tally.longest.max(pause);
            tally.moments.push(game.since_begin(before));
        }
    }

    pub(super) fn left(&mut self, client: u8) {
        self.last.remove(&client);
    }

    pub(super) fn findings<'a>(
        &'a self,
        game: &'a Game,
        threshold: u32,
    ) -> impl Iterator<Item = Finding> + 'a {
        self.tallies.iter().filter_map(move |(stay, tally)| {
            let gaps = u32::try_from(tally.moments.len()).unwrap_or(u32::MAX);
            (gaps >= threshold).then_some(())?;
            Some(Finding {
                stay: game.stay(*stay)?.clone(),
                kind: FindingKind::Connection {
                    gaps,
                    longest: tally.longest,
                },
                moments: tally.moments.clone(),
            })
        })
    }
}

#[cfg(test)]
mod connection_tests {
    use core::time::Duration;

    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use crate::findings::test_recording::{Script, find_in, kinds};
    use crate::findings::{FindingKind, Scope};

    fn pausing(pauses: i32, pause: i32) -> Script {
        let mut script = Script::match_with(&[(0, 1)]);
        let mut time = 1000;
        for _ in 0..pauses {
            script.play(0, time, time + 1000, |time, mut input| {
                input.angles[1] = time;
                input
            });
            time += 1000 + pause;
        }
        script.play(0, time, time + 1000, |time, mut input| {
            input.angles[1] = time;
            input
        });
        script
    }

    #[rstest]
    #[case::enough(5, 150, 1)]
    #[case::too_few(4, 150, 0)]
    #[case::too_short(5, 90, 0)]
    #[cfg_attr(
        miri,
        ignore = "plays a made-up match frame by frame, which takes minutes in Miri"
    )]
    fn repeated_pauses_are_found(#[case] pauses: i32, #[case] pause: i32, #[case] expected: usize) {
        assert_eq!(
            find_in(&pausing(pauses, pause), Scope::Match).len(),
            expected
        );
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "plays a made-up match frame by frame, which takes minutes in Miri"
    )]
    fn the_finding_tells_the_count_and_the_longest_pause() {
        let found = find_in(&pausing(5, 150), Scope::Match);

        assert_eq!(
            kinds(&found),
            [FindingKind::Connection {
                gaps: 5,
                longest: Duration::from_millis(150)
            }]
        );
        assert_eq!(found[0].moments.len(), 5);
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "plays a made-up match frame by frame, which takes minutes in Miri"
    )]
    fn pauses_while_dead_do_not_count() {
        let mut script = pausing(5, 150);
        script.kill(0, 500);

        assert_eq!(kinds(&find_in(&script, Scope::Match)), []);
    }
}

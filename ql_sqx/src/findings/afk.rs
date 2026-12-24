//! Players who make no input at all while they play.

use alloc::collections::BTreeMap;
use alloc::vec::Vec;
use core::time::Duration;

use super::game::Game;
use super::{Finding, FindingKind};
use crate::Input;

#[derive(Debug, Clone, Copy)]
struct Idle {
    stay: usize,
    since: i32,
    until: i32,
}

#[derive(Debug, Default)]
struct Tally {
    longest: Duration,
    moments: Vec<Duration>,
}

/// Times without any change of the commands of a playing player.
#[derive(Debug, Default)]
pub(super) struct Afk {
    last: BTreeMap<u8, Input>,
    idle: BTreeMap<u8, Idle>,
    times: Vec<(Idle, Duration)>,
}

fn unchanged(before: &Input, now: &Input) -> bool {
    Input {
        server_time: now.server_time,
        ..*before
    } == *now
}

impl Afk {
    pub(super) fn command(&mut self, game: &Game, input: &Input) {
        let before = self.last.insert(input.client, *input);
        let stay = game.stay_of(input.client);
        match (before, stay) {
            (Some(before), Some(stay)) if game.plays(input.client) && unchanged(&before, input) => {
                let idle = self.idle.entry(input.client).or_insert(Idle {
                    stay,
                    since: before.server_time,
                    until: before.server_time,
                });
                idle.until = input.server_time;
            }
            _ => self.close(game, input.client),
        }
    }

    pub(super) fn left(&mut self, game: &Game, client: u8) {
        self.close(game, client);
        self.last.remove(&client);
    }

    pub(super) fn finish(&mut self, game: &Game) {
        let clients: Vec<u8> = self.idle.keys().copied().collect();
        for client in clients {
            self.close(game, client);
        }
    }

    fn close(&mut self, game: &Game, client: u8) {
        if let Some(idle) = self.idle.remove(&client) {
            let length = game
                .since_begin(idle.until)
                .saturating_sub(game.since_begin(idle.since));
            self.times.push((idle, length));
        }
    }

    pub(super) fn findings<'a>(
        &'a self,
        game: &'a Game,
        threshold: Duration,
    ) -> impl Iterator<Item = Finding> + 'a {
        let mut tallies: BTreeMap<usize, Tally> = BTreeMap::new();
        for (idle, length) in self.times.iter().filter(|(_, length)| *length >= threshold) {
            let tally = tallies.entry(idle.stay).or_default();
            tally.longest = tally.longest.max(*length);
            tally.moments.push(game.since_begin(idle.since));
        }
        tallies.into_iter().filter_map(|(stay, tally)| {
            Some(Finding {
                stay: game.stay(stay)?.clone(),
                kind: FindingKind::Afk {
                    longest: tally.longest,
                },
                moments: tally.moments,
            })
        })
    }
}

#[cfg(test)]
mod afk_tests {
    use core::time::Duration;

    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use crate::findings::test_recording::{Script, find_in, kinds};
    use crate::findings::{FindingKind, Scope};

    fn idle_for(seconds: i32) -> Script {
        let mut script = Script::match_with(&[(0, 1)]);
        script.play(0, 1000, 1000 + seconds * 1000, |_, input| input);
        script.input(0, 2000 + seconds * 1000, |input| input.forward = 127);
        script
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "plays a made-up match frame by frame, which takes minutes in Miri"
    )]
    fn a_player_without_input_for_long_is_found() {
        let found = find_in(&idle_for(16), Scope::Match);

        assert_eq!(
            kinds(&found),
            [FindingKind::Afk {
                longest: Duration::from_secs(16)
            }]
        );
        assert_eq!(found[0].moments, [Duration::from_secs(1)]);
        assert_eq!(found[0].stay.name.as_deref(), Some("Player0"));
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "plays a made-up match frame by frame, which takes minutes in Miri"
    )]
    fn a_short_pause_is_not_found() {
        assert_eq!(kinds(&find_in(&idle_for(14), Scope::Match)), []);
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "plays a made-up match frame by frame, which takes minutes in Miri"
    )]
    fn moving_the_mouse_is_input() {
        let mut script = Script::match_with(&[(0, 1)]);
        script.play(0, 1000, 20_000, |time, mut input| {
            input.angles[1] = time / 1000;
            input
        });

        assert_eq!(kinds(&find_in(&script, Scope::Match)), []);
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "plays a made-up match frame by frame, which takes minutes in Miri"
    )]
    fn the_dead_are_not_afk() {
        let mut script = idle_for(16);
        script.kill(0, 500);

        assert_eq!(kinds(&find_in(&script, Scope::Match)), []);
    }

    #[rstest]
    #[case::match_only(Scope::Match, 0)]
    #[case::with_warmup(Scope::MatchAndWarmup, 1)]
    #[cfg_attr(
        miri,
        ignore = "plays a made-up match frame by frame, which takes minutes in Miri"
    )]
    fn the_warmup_counts_only_when_asked(#[case] scope: Scope, #[case] expected: usize) {
        let mut script = idle_for(16);
        script.warmup();

        assert_eq!(find_in(&script, scope).len(), expected);
    }
}

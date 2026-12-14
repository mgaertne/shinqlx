//! The time that is shown and how it advances.

use core::time::Duration;

use ql_sqx::scene::Pause;

pub(super) const SPEEDS: [f32; 6] = [0.1, 0.25, 0.5, 1.0, 2.0, 4.0];
/// How much of a skipped pause is still played at its begin and before its end.
const PAUSE_BEGIN: Duration = Duration::from_secs(1);
const PAUSE_END: Duration = Duration::from_secs(2);

/// The part of a pause that skipping leaves out, `None` for a short one.
pub(super) fn left_out(pause: &Pause) -> Option<(Duration, Duration)> {
    let from = pause.from + PAUSE_BEGIN;
    let to = pause.to.saturating_sub(PAUSE_END);
    (from < to).then_some((from, to))
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Playback {
    pub(super) time: Duration,
    pub(super) length: Duration,
    pub(super) playing: bool,
    pub(super) speed: f32,
}

impl Playback {
    pub(super) fn new(length: Duration) -> Self {
        Self {
            time: Duration::ZERO,
            length,
            playing: false,
            speed: 1.0,
        }
    }

    /// Starts or pauses; starting at the end begins anew.
    pub(super) fn toggle(&mut self) {
        if !self.playing && self.time >= self.length {
            self.time = Duration::ZERO;
        }
        self.playing = !self.playing;
    }

    pub(super) fn seek(&mut self, time: Duration) {
        self.time = time.min(self.length);
    }

    /// Moves by seconds, backward for negative ones.
    pub(super) fn skip(&mut self, seconds: f32) {
        let distance = Duration::from_secs_f32(seconds.abs());
        self.seek(if seconds < 0.0 {
            self.time.saturating_sub(distance)
        } else {
            self.time.saturating_add(distance)
        });
    }

    /// Jumps to the end of a pause while playing through one.
    pub(super) fn skip_pause(&mut self, pauses: &[Pause]) {
        let skipped = pauses
            .iter()
            .filter_map(left_out)
            .find(|&(from, to)| self.time >= from && self.time < to);
        if let Some((_, to)) = skipped.filter(|_| self.playing) {
            self.seek(to);
        }
    }

    /// Lets the time that has passed on the clock go by.
    pub(super) fn advance(&mut self, passed: Duration) {
        if self.playing {
            self.seek(self.time + passed.mul_f32(self.speed));
            self.playing = self.time < self.length;
        }
    }

    /// The next faster speed, if there is one.
    pub(super) fn faster(&mut self) {
        if let Some(&next) = SPEEDS.iter().find(|&&speed| speed > self.speed) {
            self.speed = next;
        }
    }

    /// The next slower speed, if there is one.
    pub(super) fn slower(&mut self) {
        if let Some(&next) = SPEEDS.iter().rev().find(|&&speed| speed < self.speed) {
            self.speed = next;
        }
    }
}

#[cfg(test)]
mod playback_tests {
    use pretty_assertions::assert_eq;

    use super::*;

    const SECOND: Duration = Duration::from_secs(1);

    #[test]
    fn time_advances_at_the_chosen_speed_until_the_end() {
        let mut playback = Playback::new(SECOND * 10);
        playback.advance(SECOND);
        assert_eq!(playback.time, Duration::ZERO);

        playback.toggle();
        playback.faster();
        playback.advance(SECOND);
        assert_eq!(playback.time, SECOND * 2);
        playback.advance(SECOND * 20);

        assert_eq!((playback.time, playback.playing), (SECOND * 10, false));
        playback.toggle();
        assert_eq!((playback.time, playback.playing), (Duration::ZERO, true));
    }

    #[test]
    fn only_playing_jumps_over_the_middle_of_a_pause() {
        let pauses = [Pause {
            from: SECOND * 10,
            to: SECOND * 60,
        }];
        let after = |seconds, playing| {
            let mut playback = Playback::new(SECOND * 100);
            playback.playing = playing;
            playback.seek(SECOND * seconds);
            playback.skip_pause(&pauses);
            playback.time.as_secs()
        };

        assert_eq!(
            [
                after(10, true),
                after(11, true),
                after(40, true),
                after(58, true),
                after(40, false),
            ],
            [10, 58, 58, 58, 40]
        );
    }

    #[test]
    fn skipping_stays_inside_the_recording() {
        let mut playback = Playback::new(SECOND * 10);

        playback.skip(-5.0);
        assert_eq!(playback.time, Duration::ZERO);
        playback.skip(25.0);
        assert_eq!(playback.time, SECOND * 10);
    }

    #[test]
    fn the_speed_stays_within_its_choices() {
        let mut playback = Playback::new(SECOND);
        for _ in 0..10 {
            playback.slower();
        }
        assert_eq!(playback.speed, SPEEDS[0]);
        for _ in 0..10 {
            playback.faster();
        }
        assert_eq!(Some(&playback.speed), SPEEDS.last());
    }
}

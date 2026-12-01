//! The time of a recording, which its frames only tell as the time of the server.

use core::time::Duration;

/// A longer pause between two frames, or time running backwards, is a restart of the map.
const LONGEST_STEP: i32 = 1000;
const STEP_WITHOUT_RATE: u32 = 25;

/// Counts the time since the first frame, also across restarts of the map.
#[derive(Debug)]
pub(crate) struct Clock {
    step: u32,
    at: u32,
    server_time: Option<i32>,
}

impl Default for Clock {
    fn default() -> Self {
        Self {
            step: STEP_WITHOUT_RATE,
            at: 0,
            server_time: None,
        }
    }
}

impl Clock {
    /// Takes the length of a step from the frames per second of the server.
    pub(crate) fn set_rate(&mut self, rate: &str) {
        if let Some(rate) = rate.parse::<u32>().ok().filter(|&rate| rate > 0) {
            self.step = (1000 / rate).max(1);
        }
    }

    /// The time of the next frame in milliseconds.
    pub(crate) fn frame(&mut self, server_time: i32) -> u32 {
        if let Some(before) = self.server_time.replace(server_time) {
            let step = server_time.saturating_sub(before);
            self.at = self.at.saturating_add(
                u32::try_from(step)
                    .ok()
                    .filter(|_| step <= LONGEST_STEP)
                    .unwrap_or(self.step),
            );
        }
        self.at
    }

    /// The time of the latest frame.
    pub(crate) fn now(&self) -> Duration {
        Duration::from_millis(u64::from(self.at))
    }
}

#[cfg(test)]
mod clock_tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn restarts_of_the_map_count_as_one_step() {
        let mut clock = Clock::default();
        clock.set_rate("40");
        clock.set_rate("none");

        let times = [5000, 5025, 5525, 100, 150, 90_000].map(|time| clock.frame(time));

        assert_eq!(times, [0, 25, 525, 550, 600, 625]);
        assert_eq!(clock.now(), Duration::from_millis(625));
    }
}

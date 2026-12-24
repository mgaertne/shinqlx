//! Which moments of a recording the pictures of a video show, and how large they are.

use alloc::format;
use alloc::vec::Vec;
use core::time::Duration;
use std::path::{Path, PathBuf};

/// Size and pictures per second of a video.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Quality {
    pub(super) size: [u32; 2],
    pub(super) rate: u32,
}

impl Quality {
    pub(crate) const ALL: [Self; 4] = [
        Self::new([1280, 720], 30),
        Self::new([1280, 720], 60),
        Self::new([1920, 1080], 30),
        Self::new([1920, 1080], 60),
    ];

    const fn new(size: [u32; 2], rate: u32) -> Self {
        Self { size, rate }
    }

    pub(crate) fn title(self) -> String {
        format!("{}p, {} fps", self.size[1], self.rate)
    }
}

impl Default for Quality {
    fn default() -> Self {
        Self::ALL[0]
    }
}

/// A section of a recording, played at a speed.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Plan {
    /// The parts of the section the video leaves out, in the order of time and apart.
    pub(crate) left_out: Vec<(Duration, Duration)>,
    pub(crate) from: Duration,
    pub(crate) to: Duration,
    pub(crate) speed: f32,
    pub(crate) quality: Quality,
}

impl Plan {
    pub(super) fn pictures(&self) -> u32 {
        let skipped: Duration = self
            .left_out
            .iter()
            .map(|&(from, to)| to.min(self.to).saturating_sub(from.max(self.from)))
            .sum();
        let section = self.to.saturating_sub(self.from).saturating_sub(skipped);
        let shown = section.as_secs_f64() / f64::from(self.speed);
        // The tolerance keeps rounding errors from adding a picture.
        let pictures = (shown * f64::from(self.quality.rate) - 1e-6).ceil();
        pictures.max(1.0) as u32
    }

    /// The time of the recording that a picture shows.
    pub(super) fn time(&self, picture: u32) -> Duration {
        let passed = f64::from(picture) / f64::from(self.quality.rate) * f64::from(self.speed);
        let mut time = self.from + Duration::from_secs_f64(passed);
        for &(from, to) in &self.left_out {
            let from = from.max(self.from);
            if from < to && time >= from {
                time += to - from;
            }
        }
        time.min(self.to)
    }

    /// A file in `folder` that does not exist yet, named after the recording and the section.
    pub(crate) fn target(&self, folder: &Path, recording: &str) -> PathBuf {
        let stem = recording.strip_suffix(".dm_sqx").unwrap_or(recording);
        // The name may come from a server.
        let stem = ql_sqx::file_name_part(stem.chars());
        let at = |time: Duration| format!("{}m{:02}s", time.as_secs() / 60, time.as_secs() % 60);
        let name = format!("{stem}_{}-{}", at(self.from), at(self.to));
        (1_u32..)
            .map(|number| match number {
                1 => folder.join(format!("{name}.mp4")),
                _ => folder.join(format!("{name}_{number}.mp4")),
            })
            .find(|path| !path.exists())
            .unwrap_or_else(|| folder.join(format!("{name}.mp4")))
    }
}

#[cfg(test)]
mod plan_tests {
    use std::fs;

    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use super::*;

    fn plan(from: u64, to: u64, speed: f32) -> Plan {
        Plan {
            left_out: Vec::new(),
            from: Duration::from_secs(from),
            to: Duration::from_secs(to),
            speed,
            quality: Quality::default(),
        }
    }

    #[rstest]
    #[case::normal(1.0, 60, 11_000)]
    #[case::slow(0.5, 120, 10_500)]
    #[case::fast(4.0, 15, 14_000)]
    fn the_speed_decides_how_many_pictures_there_are(
        #[case] speed: f32,
        #[case] pictures: u32,
        #[case] after_a_second: u64,
    ) {
        let plan = plan(10, 12, speed);

        assert_eq!(plan.pictures(), pictures);
        assert_eq!(plan.time(0), Duration::from_secs(10));
        assert_eq!(
            plan.time(30),
            Duration::from_millis(after_a_second).min(plan.to)
        );
    }

    #[rstest]
    #[case::before(0, 10_000)]
    #[case::after_it(30, 41_000)]
    fn what_is_left_out_has_no_pictures(#[case] picture: u32, #[case] shown: u64) {
        let second = Duration::from_secs(1);
        let plan = Plan {
            left_out: Vec::from([(second * 11, second * 41)]),
            ..plan(10, 50, 1.0)
        };

        assert_eq!(plan.pictures(), 300);
        assert_eq!(plan.time(picture), Duration::from_millis(shown));
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "reads and writes files, which Miri's isolation forbids"
    )]
    fn existing_videos_are_kept() {
        let folder = tempfile::tempdir().expect("a directory");
        let plan = plan(65, 130, 1.0);

        let first = plan.target(folder.path(), "../a match.dm_sqx");
        fs::write(&first, "taken").expect("written");
        let second = plan.target(folder.path(), "../a match.dm_sqx");

        assert_eq!(first, folder.path().join("___a_match_1m05s-2m10s.mp4"));
        assert_eq!(second, folder.path().join("___a_match_1m05s-2m10s_2.mp4"));
    }
}

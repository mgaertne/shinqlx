//! The animations of player models, as `animation.cfg` lists them.

use alloc::string::String;
use alloc::vec::Vec;
use core::time::Duration;

/// The first animation of the legs alone, numbered as the game numbers them.
const FIRST_OF_LEGS: usize = 13;
/// The first animation of both halves that the file may list after those of the legs.
const AFTER_LEGS: usize = 25;
/// The animation of the torso alone whose first frame the numbering of the legs starts at.
const FIRST_OF_TORSO: usize = 6;
const DEFAULT_RATE: f32 = 15.0;

/// A run of frames.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Animation {
    first: usize,
    count: usize,
    /// How many frames at the end repeat, `0` to stay on the last one.
    looping: usize,
    rate: f32,
    reversed: bool,
}

/// Two frames and how far it is from the first to the second.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Blend {
    /// The frame to start from.
    pub from: usize,
    /// The frame to go to.
    pub to: usize,
    /// From 0 for the first to 1 for the second.
    pub part: f32,
}

impl Animation {
    /// The frame of the `index`th step after the begin.
    fn frame(&self, index: usize) -> usize {
        let count = self.count.max(1);
        let looping = self.looping.min(count);
        let step = match index {
            index if index < count => index,
            _ if looping == 0 => count - 1,
            index => count - looping + (index - count) % looping,
        };
        self.first
            + if self.reversed {
                count - 1 - step
            } else {
                step
            }
    }

    /// What is shown a time after the animation began.
    pub fn at(&self, passed: Duration) -> Blend {
        let steps = passed.as_secs_f32() * self.rate;
        let index = steps.floor() as usize;
        Blend {
            from: self.frame(index),
            to: self.frame(index.saturating_add(1)),
            part: steps.fract(),
        }
    }
}

/// The animations of a player model.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Animations(Vec<Animation>);

impl Animations {
    /// Reads an `animation.cfg`. Lines that do not start with four numbers say other things.
    pub fn parse(content: &[u8]) -> Self {
        let text = String::from_utf8_lossy(content);
        let mut animations: Vec<Animation> = text
            .lines()
            .filter_map(|line| {
                let mut words = line.split("//").next()?.split_whitespace();
                let mut number = || words.next()?.parse::<i32>().ok();
                let (first, count, looping) = (number()?, number()?, number()?);
                let rate = words.next()?.parse::<f32>().ok()?;
                Some(Animation {
                    first: usize::try_from(first).ok()?,
                    count: count.unsigned_abs() as usize,
                    looping: usize::try_from(looping).unwrap_or_default(),
                    rate: if rate > 0.0 { rate } else { DEFAULT_RATE },
                    reversed: count < 0,
                })
            })
            .collect();
        // The file counts the frames of the legs as if they followed those of the torso.
        let skipped = match (
            animations.get(FIRST_OF_LEGS),
            animations.get(FIRST_OF_TORSO),
        ) {
            (Some(legs), Some(torso)) => legs.first.saturating_sub(torso.first),
            _ => 0,
        };
        for animation in animations.iter_mut().take(AFTER_LEGS).skip(FIRST_OF_LEGS) {
            animation.first = animation.first.saturating_sub(skipped);
        }
        Self(animations)
    }

    /// The animation with the number the game gives it; one that is not listed stays on the first frame.
    pub fn get(&self, number: u8) -> Animation {
        self.0.get(usize::from(number)).copied().unwrap_or_default()
    }
}

#[cfg(test)]
mod animation_tests {
    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use super::*;

    fn walking(looping: usize, reversed: bool) -> Animation {
        Animation {
            first: 10,
            count: 4,
            looping,
            rate: 10.0,
            reversed,
        }
    }

    #[rstest]
    #[case::begin(walking(0, false), 0, 10, 11)]
    #[case::stays_on_the_last(walking(0, false), 900, 13, 13)]
    #[case::repeats(walking(4, false), 300, 13, 10)]
    #[case::repeats_the_end(walking(2, false), 500, 13, 12)]
    #[case::backward(walking(0, true), 100, 12, 11)]
    fn frames_follow_the_time(
        #[case] animation: Animation,
        #[case] milliseconds: u64,
        #[case] from: usize,
        #[case] to: usize,
    ) {
        let blend = animation.at(Duration::from_millis(milliseconds));

        assert_eq!((blend.from, blend.to), (from, to));
    }

    #[test]
    fn the_frames_of_the_legs_are_counted_for_their_own_model() {
        let mut file = String::from("sex m\n// comment\n");
        for number in 0..25 {
            let first = number * 10;
            file.push_str(&alloc::format!("{first} 5 0 20 // number {number}\n"));
        }

        let animations = Animations::parse(file.as_bytes());

        assert_eq!(animations.get(6).first, 60);
        assert_eq!(animations.get(13).first, 60);
        assert_eq!(animations.get(24).first, 170);
        assert_eq!(animations.get(99), Animation::default());
    }
}

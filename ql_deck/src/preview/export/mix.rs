//! Puts the voices of a video together into a wave file.

use alloc::{collections::VecDeque, vec::Vec};
use std::io::{self, Write};

use crate::preview::audio::Voice;

pub(super) const RATE: u32 = 48_000;
/// Two channels of two bytes.
const FRAME: u32 = 4;
/// Louder moments are turned down, so that voices that add up do not distort.
const LOUDEST: f32 = 0.9;
/// How much of its volume the sound gets back with every sample.
const RECOVERY: f32 = 1.0 / (RATE as f32 * 0.2);

/// Writes sound as it goes on: voices begin where the writing is.
pub(super) struct Mixer<W> {
    output: W,
    /// What is still to be written of the voices that have begun.
    ahead: VecDeque<[f32; 2]>,
    left: u32,
    gain: f32,
}

impl<W: Write> Mixer<W> {
    /// Begins a wave file of this many samples per channel.
    pub(super) fn new(mut output: W, samples: u32) -> io::Result<Self> {
        let data = samples.saturating_mul(FRAME);
        output.write_all(b"RIFF")?;
        output.write_all(&data.saturating_add(36).to_le_bytes())?;
        output.write_all(b"WAVEfmt ")?;
        output.write_all(&16_u32.to_le_bytes())?;
        for value in [1_u16, 2] {
            output.write_all(&value.to_le_bytes())?;
        }
        for value in [RATE, RATE * FRAME] {
            output.write_all(&value.to_le_bytes())?;
        }
        for value in [4_u16, 16] {
            output.write_all(&value.to_le_bytes())?;
        }
        output.write_all(b"data")?;
        output.write_all(&data.to_le_bytes())?;
        Ok(Self {
            output,
            ahead: VecDeque::new(),
            left: samples,
            gain: 1.0,
        })
    }

    pub(super) fn begin(&mut self, voice: &Voice, volume: f32) {
        let samples = &voice.clip.samples;
        let step = f64::from(voice.clip.rate.get()) / f64::from(RATE);
        let length = (samples.len() as f64 / step) as usize;
        if self.ahead.len() < length {
            self.ahead.resize(length, [0.0; 2]);
        }
        let ears = [voice.left * volume, voice.right * volume];
        for (position, heard) in self.ahead.iter_mut().take(length).enumerate() {
            let at = position as f64 * step;
            let (before, part) = (at as usize, at.fract() as f32);
            let Some(&first) = samples.get(before) else {
                break;
            };
            let second = samples.get(before + 1).copied().unwrap_or(first);
            let sample = first + (second - first) * part;
            *heard = [heard[0] + sample * ears[0], heard[1] + sample * ears[1]];
        }
    }

    /// Writes the next `samples` of what is heard.
    pub(super) fn go_on(&mut self, samples: u32) -> io::Result<()> {
        let samples = samples.min(self.left);
        self.left -= samples;
        let mut bytes = Vec::with_capacity(samples as usize * FRAME as usize);
        for _ in 0..samples {
            let heard = self.ahead.pop_front().unwrap_or_default();
            let peak = heard[0].abs().max(heard[1].abs());
            self.gain = (self.gain + RECOVERY).min(LOUDEST / peak.max(LOUDEST));
            for value in heard {
                let value = (value * self.gain * f32::from(i16::MAX)) as i16;
                bytes.extend(value.to_le_bytes());
            }
        }
        self.output.write_all(&bytes)
    }

    /// Fills what is missing and returns the output.
    pub(super) fn finish(mut self) -> io::Result<W> {
        self.go_on(self.left)?;
        self.output.flush()?;
        Ok(self.output)
    }
}

#[cfg(test)]
mod mix_tests {
    use core::num::NonZero;

    use pretty_assertions::assert_eq;

    use super::*;
    use crate::preview::audio::Clip;

    #[test]
    fn voices_are_resampled_added_and_cut_at_the_end() {
        let voice = Voice {
            clip: Clip {
                rate: NonZero::new(RATE / 2).expect("not zero"),
                samples: [0.5, -0.5].into(),
            },
            left: 1.0,
            right: 0.5,
        };
        let mut mixer = Mixer::new(Vec::new(), 5).expect("started");

        mixer.begin(&voice, 1.0);
        mixer.go_on(1).expect("written");
        mixer.begin(&voice, 1.0);
        let file = mixer.finish().expect("finished");

        let values: Vec<i16> = file[44..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&bytes| i16::from_le_bytes(bytes))
            .collect();
        let left: Vec<i16> = values.iter().step_by(2).copied().collect();
        assert_eq!(left[..3], [16383, 16383, -16383]);
        assert!((-29_491..=-29_489).contains(&left[3]), "{left:?}");
        assert!(
            (-14_760..=-14_740).contains(&left[4]),
            "recovers slowly: {left:?}"
        );
        assert_eq!(values[1], 8191);
        assert_eq!(file[40..44], 20_u32.to_le_bytes());
    }
}

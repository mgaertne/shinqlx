//! The sounds of a recording, read from the files of the game and decoded.

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::num::NonZero;
use std::io::Cursor;

use rodio::{Decoder, Source};

use crate::map::{self, AssetSource, MapError};

/// More than any sound of the game lasts, in samples.
const LONGEST: usize = 48_000 * 60;
const ENDINGS: [&str; 2] = ["ogg", "wav"];

/// A sound of one channel.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Clip {
    pub(crate) rate: NonZero<u32>,
    pub(crate) samples: Arc<[f32]>,
}

impl Clip {
    /// `None` for what is no sound that can be read.
    fn decode(content: Vec<u8>) -> Option<Self> {
        let length = content.len() as u64;
        let decoder = Decoder::builder()
            .with_data(Cursor::new(content))
            .with_byte_len(length)
            .build()
            .ok()?;
        let channels = usize::from(decoder.channels().get());
        let rate = decoder.sample_rate();
        let interleaved: Vec<f32> = decoder.take(LONGEST).collect();
        let samples: Arc<[f32]> = interleaved
            .chunks_exact(channels)
            .map(|sample| sample.iter().sum::<f32>() / channels as f32)
            .collect();
        (!samples.is_empty()).then_some(Self { rate, samples })
    }
}

/// The sounds by their names without ending.
#[derive(Debug, Default)]
pub(crate) struct Bank(BTreeMap<String, Clip>);

impl Bank {
    /// Loads those of the sounds that are there and can be read.
    pub(crate) fn load(
        names: impl Iterator<Item = String>,
        source: &dyn AssetSource,
    ) -> Result<Self, MapError> {
        // Some names come from the recording.
        let names: BTreeSet<String> = names.filter(|name| map::is_asset_name(name)).collect();
        let files: Vec<String> = names
            .iter()
            .flat_map(|name| ENDINGS.map(|ending| format!("{name}.{ending}")))
            .collect();
        if files.is_empty() {
            return Ok(Self::default());
        }
        let mut found = source.files(&files)?;
        let clips = names
            .into_iter()
            .filter_map(|name| {
                let clip = ENDINGS
                    .iter()
                    .find_map(|ending| Clip::decode(found.remove(&format!("{name}.{ending}"))?))?;
                Some((name, clip))
            })
            .collect();
        Ok(Self(clips))
    }

    pub(super) fn get(&self, name: &str) -> Option<&Clip> {
        self.0.get(name)
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

#[cfg(test)]
mod bank_tests {
    use pretty_assertions::assert_eq;

    use super::*;

    struct Invented;

    /// A wave file of two channels with two samples each.
    fn wave() -> Vec<u8> {
        let samples: [i16; 4] = [16_384, 0, -16_384, -16_384];
        let data: Vec<u8> = samples
            .iter()
            .flat_map(|value| value.to_le_bytes())
            .collect();
        let mut file = Vec::from(*b"RIFF");
        file.extend((36 + data.len() as u32).to_le_bytes());
        file.extend(b"WAVEfmt ");
        file.extend(16_u32.to_le_bytes());
        file.extend([1_u16, 2].into_iter().flat_map(u16::to_le_bytes));
        file.extend([8000_u32, 32_000].into_iter().flat_map(u32::to_le_bytes));
        file.extend([4_u16, 16].into_iter().flat_map(u16::to_le_bytes));
        file.extend(b"data");
        file.extend((data.len() as u32).to_le_bytes());
        file.extend(data);
        file
    }

    impl AssetSource for Invented {
        fn shader_scripts(&self) -> Result<Vec<Vec<u8>>, MapError> {
            Ok(Vec::new())
        }

        fn files(&self, names: &[String]) -> Result<BTreeMap<String, Vec<u8>>, MapError> {
            assert!(names.iter().all(|name| !name.contains("..")), "{names:?}");
            let held = [
                ("sound/beep.wav", wave()),
                ("sound/noise.ogg", Vec::from(*b"no sound")),
            ];
            Ok(held
                .into_iter()
                .filter(|(name, _)| names.iter().any(|wanted| wanted == name))
                .map(|(name, content)| (name.into(), content))
                .collect())
        }
    }

    #[test]
    fn sounds_are_decoded_and_mixed_to_one_channel() {
        let names = ["sound/beep", "sound/noise", "sound/missing", "../secret"];

        let bank = Bank::load(names.into_iter().map(String::from), &Invented).expect("loaded");

        let clip = bank.get("sound/beep").expect("there");
        assert_eq!(clip.rate.get(), 8000);
        assert_eq!(clip.samples.as_ref(), [0.25, -0.5]);
        assert_eq!(bank.0.len(), 1);
        assert!(!bank.is_empty());
    }
}

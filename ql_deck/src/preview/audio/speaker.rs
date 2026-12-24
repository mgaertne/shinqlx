//! Plays voices on the sound device of this machine.

use alloc::boxed::Box;
use alloc::collections::BTreeMap;
use alloc::string::{String, ToString};
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::num::NonZero;
use core::sync::atomic::{AtomicU32, Ordering};
use core::time::Duration;

use rodio::buffer::SamplesBuffer;
use rodio::{DeviceSinkBuilder, MixerDeviceSink, Player, Source};

use super::{Clip, Loop, Voice};

/// How many sounds can be heard together.
const MOST: usize = 32;

/// Something voices can be heard from.
pub(crate) trait Speaker {
    /// Begins a voice at this overall volume.
    fn play(&mut self, voice: &Voice, volume: f32);
    /// Lets exactly these go on, at this overall volume.
    fn hum(&mut self, hums: &[Loop], volume: f32);
    /// Stops everything.
    fn silence(&mut self);
}

/// Opens a speaker or tells why there is none.
pub(crate) type SpeakerOpener = fn() -> Result<Box<dyn Speaker>, String>;

/// A speaker that plays nothing.
pub(crate) struct Silent;

pub(crate) fn silent() -> Result<Box<dyn Speaker>, String> {
    Ok(Box::new(Silent))
}

impl Speaker for Silent {
    fn play(&mut self, _voice: &Voice, _volume: f32) {}

    fn hum(&mut self, _hums: &[Loop], _volume: f32) {}

    fn silence(&mut self) {}
}

/// The volumes of both ears of a sound that goes on, which can change while it does.
#[derive(Debug, Default)]
struct Ears([AtomicU32; 2]);

impl Ears {
    fn set(&self, volumes: [f32; 2]) {
        for (ear, volume) in self.0.iter().zip(volumes) {
            ear.store(volume.to_bits(), Ordering::Relaxed);
        }
    }

    fn of(&self, ear: usize) -> f32 {
        f32::from_bits(self.0[ear].load(Ordering::Relaxed))
    }
}

/// A clip that begins anew whenever it ends, one sample for each ear in turn.
struct Endless {
    clip: Clip,
    ears: Arc<Ears>,
    at: usize,
}

impl Iterator for Endless {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        let sample = self.clip.samples[(self.at / 2) % self.clip.samples.len()];
        let volume = self.ears.of(self.at % 2);
        self.at = (self.at + 1) % (self.clip.samples.len() * 2);
        Some(sample * volume)
    }
}

impl Source for Endless {
    fn current_span_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> NonZero<u16> {
        const { NonZero::new(2).expect("two is not zero") }
    }

    fn sample_rate(&self) -> NonZero<u32> {
        self.clip.rate
    }

    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

/// A sound that goes on.
struct Going {
    clip: Clip,
    ears: Arc<Ears>,
    /// Dropping it stops the sound.
    _player: Player,
}

struct Loudspeaker {
    // The players are dropped before the device they play on.
    playing: Vec<Player>,
    humming: BTreeMap<u16, Going>,
    device: MixerDeviceSink,
}

/// The default sound device.
pub(crate) fn loudspeaker() -> Result<Box<dyn Speaker>, String> {
    let mut device = DeviceSinkBuilder::open_default_sink().map_err(|error| error.to_string())?;
    device.log_on_drop(false);
    Ok(Box::new(Loudspeaker {
        playing: Vec::new(),
        humming: BTreeMap::new(),
        device,
    }))
}

impl Speaker for Loudspeaker {
    fn play(&mut self, voice: &Voice, volume: f32) {
        self.playing.retain(|player| !player.empty());
        if self.playing.len() >= MOST {
            self.playing.remove(0);
        }
        let ears = [voice.left * volume, voice.right * volume];
        let samples: Vec<f32> = voice
            .clip
            .samples
            .iter()
            .flat_map(|&sample| ears.map(|ear| sample * ear))
            .collect();
        let stereo = const { NonZero::new(2).expect("two is not zero") };
        let player = Player::connect_new(self.device.mixer());
        player.append(SamplesBuffer::new(stereo, voice.clip.rate, samples));
        self.playing.push(player);
    }

    fn hum(&mut self, hums: &[Loop], volume: f32) {
        self.humming
            .retain(|key, _| hums.iter().any(|hum| hum.key == *key));
        for hum in hums {
            let volumes = [hum.voice.left * volume, hum.voice.right * volume];
            if let Some(going) = self.humming.get(&hum.key)
                && going.clip == hum.voice.clip
            {
                going.ears.set(volumes);
                continue;
            }
            let ears = Arc::new(Ears::default());
            ears.set(volumes);
            let player = Player::connect_new(self.device.mixer());
            player.append(Endless {
                clip: hum.voice.clip.clone(),
                ears: Arc::clone(&ears),
                at: 0,
            });
            let going = Going {
                clip: hum.voice.clip.clone(),
                ears,
                _player: player,
            };
            self.humming.insert(hum.key, going);
        }
    }

    fn silence(&mut self) {
        self.playing.clear();
        self.humming.clear();
    }
}

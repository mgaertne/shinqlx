//! Plays voices on the sound device of this machine.

use alloc::{
    boxed::Box,
    string::{String, ToString},
    vec::Vec,
};
use core::num::NonZero;

use rodio::{DeviceSinkBuilder, MixerDeviceSink, Player, buffer::SamplesBuffer};

use super::Voice;

/// How many sounds can be heard together.
const MOST: usize = 32;

/// Something voices can be heard from.
pub(crate) trait Speaker {
    /// Begins a voice at this overall volume.
    fn play(&mut self, voice: &Voice, volume: f32);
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

    fn silence(&mut self) {}
}

struct Loudspeaker {
    // The players are dropped before the device they play on.
    playing: Vec<Player>,
    device: MixerDeviceSink,
}

/// The default sound device.
pub(crate) fn loudspeaker() -> Result<Box<dyn Speaker>, String> {
    let mut device = DeviceSinkBuilder::open_default_sink().map_err(|error| error.to_string())?;
    device.log_on_drop(false);
    Ok(Box::new(Loudspeaker {
        playing: Vec::new(),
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

    fn silence(&mut self) {
        self.playing.clear();
    }
}

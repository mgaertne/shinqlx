//! The sound of a preview: which effects are heard, how loud and from which side.

mod announcer;
mod bank;
mod cues;
mod speaker;

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;
use core::time::Duration;

pub(super) use announcer::{Announcer, announcements};
pub(super) use bank::Bank;
pub(crate) use bank::Clip;
use glam::Vec3;
use ql_sqx::Weapon;
use ql_sqx::scene::{Hum, HumSource, Occurrence, Replay};
pub(crate) use speaker::{Silent, Speaker, SpeakerOpener, loudspeaker, silent};

use super::camera::{self, View};

/// What is closer than this is heard at full volume.
const NEAR: f32 = 80.0;
/// How far beyond that a sound fades away.
const REACH: f32 = 1250.0;
/// How much of its volume a sound loses at the ear turned away from it.
const SHADOW: f32 = 0.7;
/// A longer step of the time is a jump, whose sounds are not played.
const LONGEST_STEP: f32 = 0.3;
const MOST_AT_ONCE: usize = 16;
const MOST_HUMS: usize = 8;
/// Sounds that go on are kept below the others.
const HUM_LOUDNESS: f32 = 0.6;

/// A clip to play with its volume at each ear.
#[derive(Debug, Clone)]
pub(crate) struct Voice {
    pub(crate) clip: Clip,
    pub(crate) left: f32,
    pub(crate) right: f32,
}

/// A clip that goes on, with what tells it apart from the others.
#[derive(Debug, Clone)]
pub(crate) struct Loop {
    pub(crate) key: u16,
    pub(crate) voice: Voice,
}

/// Where the sounds are heard from.
#[derive(Debug, Clone, Copy)]
pub(super) struct Listener {
    pub(super) view: View,
    /// The player the camera is with, whose own sounds are heard from the middle.
    pub(super) companion: Option<u8>,
}

impl Listener {
    /// The volumes of both ears for what happens at an occurrence.
    fn hears(&self, occurrence: &Occurrence) -> [f32; 2] {
        if occurrence.client.is_some() && occurrence.client == self.companion {
            return [1.0, 1.0];
        }
        self.hears_from(occurrence.position)
    }

    fn hears_from(&self, position: [f32; 3]) -> [f32; 2] {
        let towards = Vec3::from(position) - self.view.eye;
        let volume = (1.0 - (towards.length() - NEAR) / REACH).clamp(0.0, 1.0);
        let right = camera::direction(0.0, self.view.yaw - 90.0).dot(towards.normalize_or_zero());
        [right, -right].map(|away| volume * (1.0 - SHADOW * away.max(0.0)))
    }
}

/// The time of the playback.
#[derive(Debug, Clone, Copy)]
pub(super) struct Clock {
    pub(super) time: Duration,
    pub(super) playing: bool,
    pub(super) speed: f32,
}

/// What is to be done with the sound now.
#[derive(Debug)]
pub(super) enum Heard {
    /// Everything stops, like in a pause or after a jump.
    Silence,
    /// These begin, and these go on.
    Sounds { voices: Vec<Voice>, hums: Vec<Loop> },
}

/// What there is to hear in a recording.
#[derive(Clone, Copy)]
pub(super) struct Score<'a> {
    pub(super) replay: &'a Replay,
    pub(super) bank: &'a Bank,
    /// What the announcer says, in the order of time.
    pub(super) announced: &'a [Occurrence],
    pub(super) announcer: Announcer,
}

/// Follows the playback and picks what begins to sound.
#[derive(Debug, Default)]
pub(super) struct Ears {
    heard_up_to: Option<Duration>,
    /// When each sound of each player last began.
    began: BTreeMap<(String, Option<u8>), Duration>,
}

impl Ears {
    pub(super) fn follow(&mut self, score: Score<'_>, listener: Listener, clock: Clock) -> Heard {
        let longest = Duration::from_secs_f32(LONGEST_STEP * clock.speed.max(1.0));
        let from = self
            .heard_up_to
            .filter(|&from| from <= clock.time && clock.time - from <= longest);
        self.heard_up_to = clock.playing.then_some(clock.time);
        let Some(from) = from.filter(|_| clock.playing) else {
            self.began.clear();
            return Heard::Silence;
        };
        let mut voices: Vec<Voice> = score
            .replay
            .occurrences(from, clock.time)
            .iter()
            .chain(announcer::between(score.announced, from, clock.time))
            .filter_map(|occurrence| self.voice(score, listener, occurrence))
            .collect();
        let volume = |voice: &Voice| voice.left + voice.right;
        voices.sort_by(|one, other| volume(other).total_cmp(&volume(one)));
        voices.truncate(MOST_AT_ONCE);
        let hums = hums(score, listener, clock.time);
        Heard::Sounds { voices, hums }
    }

    fn voice(
        &mut self,
        score: Score<'_>,
        listener: Listener,
        occurrence: &Occurrence,
    ) -> Option<Voice> {
        let model = occurrence
            .client
            .and_then(|client| score.replay.model_of(client, occurrence.at));
        let cue = cues::cue(occurrence, model.unwrap_or_default())?;
        let [left, right] = if cue.everywhere {
            [1.0, 1.0]
        } else {
            listener.hears(occurrence)
        };
        if left <= 0.0 && right <= 0.0 {
            return None;
        }
        let (name, clip) = cue
            .names
            .iter()
            .flat_map(|name| score.announcer.files(name))
            .find_map(|name| {
                let clip = score.bank.get(&name)?;
                Some((name, clip))
            })?;
        let key = (name, occurrence.client);
        let too_soon = self
            .began
            .get(&key)
            .is_some_and(|&last| occurrence.at.saturating_sub(last) < cue.pause);
        if too_soon {
            return None;
        }
        self.began.insert(key, occurrence.at);
        Some(Voice {
            clip: clip.clone(),
            left: left * cue.loudness,
            right: right * cue.loudness,
        })
    }
}

/// The file of a sound that goes on, without ending.
fn hum_name(source: &HumSource) -> Option<&str> {
    match source {
        HumSource::Projectile(Weapon::RocketLauncher | Weapon::Bfg) => {
            Some("sound/weapons/rocket/rockfly")
        }
        HumSource::Projectile(Weapon::Plasmagun) => Some("sound/weapons/plasma/lasfly"),
        HumSource::Sound(name) => Some(cues::file_stem(name)),
        _ => None,
    }
}

/// The loudest of the sounds that go on at this time.
fn hums(score: Score<'_>, listener: Listener, time: Duration) -> Vec<Loop> {
    let mut heard: Vec<Loop> = score
        .replay
        .hums(time)
        .iter()
        .filter_map(|hum: &Hum| {
            let clip = score.bank.get(hum_name(&hum.source)?)?;
            let [left, right] = listener.hears_from(hum.position);
            (left > 0.0 || right > 0.0).then(|| Loop {
                key: hum.entity,
                voice: Voice {
                    clip: clip.clone(),
                    left: left * HUM_LOUDNESS,
                    right: right * HUM_LOUDNESS,
                },
            })
        })
        .collect();
    let volume = |hum: &Loop| hum.voice.left + hum.voice.right;
    heard.sort_by(|one, other| volume(other).total_cmp(&volume(one)));
    heard.truncate(MOST_HUMS);
    heard
}

/// The names of all sounds a recording and its announcer can ask for, in every voice.
pub(super) fn wanted<'a>(
    replay: &'a Replay,
    announced: &'a [Occurrence],
) -> impl Iterator<Item = String> + 'a {
    replay
        .occurrences(Duration::ZERO, Duration::MAX)
        .iter()
        .chain(announced)
        .filter_map(|occurrence| {
            let model = occurrence
                .client
                .and_then(|client| replay.model_of(client, occurrence.at));
            cues::cue(occurrence, model.unwrap_or_default())
        })
        .flat_map(|cue| cue.names)
        .chain(
            replay
                .sound_names()
                .filter_map(|name| hum_name(&HumSource::Sound(name.into())).map(String::from)),
        )
        .chain(
            [Weapon::RocketLauncher, Weapon::Plasmagun]
                .into_iter()
                .filter_map(|weapon| hum_name(&HumSource::Projectile(weapon)).map(String::from)),
        )
        .flat_map(|name| {
            Announcer::ALL
                .into_iter()
                .flat_map(move |announcer| announcer.files(&name))
        })
}

#[cfg(test)]
mod audio_tests {
    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use super::*;

    #[rstest]
    #[case::own([5000.0, 0.0, 0.0], Some(1), [1.0, 1.0])]
    #[case::ahead([80.0, 0.0, 0.0], None, [1.0, 1.0])]
    #[case::right([0.0, -80.0, 0.0], None, [0.3, 1.0])]
    #[case::left([0.0, 705.0, 0.0], None, [0.5, 0.15])]
    #[case::too_far([5000.0, 0.0, 0.0], Some(2), [0.0, 0.0])]
    fn sounds_fade_and_come_from_a_side(
        #[case] position: [f32; 3],
        #[case] client: Option<u8>,
        #[case] expected: [f32; 2],
    ) {
        let listener = Listener {
            view: View::default(),
            companion: Some(1),
        };
        let occurrence = Occurrence {
            at: Duration::ZERO,
            client,
            position,
            effect: ql_sqx::scene::Effect::Jump,
        };

        let heard = listener.hears(&occurrence);

        for (heard, expected) in heard.into_iter().zip(expected) {
            assert!((heard - expected).abs() < 1e-3, "{heard} {expected}");
        }
    }

    #[test]
    fn jumps_and_pauses_are_silent() {
        let (replay, bank) = (Replay::default(), Bank::default());
        let listener = Listener {
            view: View::default(),
            companion: None,
        };
        let mut ears = Ears::default();
        let mut follow = |milliseconds, playing| {
            let clock = Clock {
                time: Duration::from_millis(milliseconds),
                playing,
                speed: 1.0,
            };
            let score = Score {
                replay: &replay,
                bank: &bank,
                announced: &[],
                announcer: Announcer::default(),
            };
            matches!(ears.follow(score, listener, clock), Heard::Silence)
        };

        let silences = [
            follow(0, true),
            follow(100, true),
            follow(5000, true),
            follow(5100, true),
            follow(5000, true),
            follow(5100, false),
            follow(5200, true),
        ];

        assert_eq!(silences, [true, false, true, false, true, true, true]);
    }
}

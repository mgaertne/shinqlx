//! How the shader scripts let a material move and change its light over time.

use alloc::vec::Vec;
use core::f64::consts::TAU;

/// The shape of a [`Wave`], as the shader scripts name them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Form {
    Sine,
    Square,
    Triangle,
    Sawtooth,
    InverseSawtooth,
    Noise,
}

/// A value that goes up and down over time.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Wave {
    pub form: Form,
    pub base: f64,
    pub amplitude: f64,
    /// Where in its cycle the wave starts, in cycles.
    pub phase: f64,
    /// Cycles each second.
    pub frequency: f64,
}

fn number(word: &str) -> Option<f64> {
    word.parse().ok().filter(|value: &f64| value.is_finite())
}

/// A random but repeatable value between -1 and 1 for each whole number.
fn lattice(whole: f64) -> f64 {
    let bits = (whole as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let mixed = (bits ^ (bits >> 31)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    let mixed = mixed ^ (mixed >> 29);
    (mixed >> 11) as f64 / (1_u64 << 53) as f64 * 2.0 - 1.0
}

fn noise(time: f64) -> f64 {
    let whole = time.floor();
    let part = time - whole;
    let smooth = part * part * (3.0 - 2.0 * part);
    lattice(whole) + (lattice(whole + 1.0) - lattice(whole)) * smooth
}

impl Wave {
    /// Reads `<form> <base> <amplitude> <phase> <frequency>`.
    pub(crate) fn parse(words: &[&str]) -> Option<Self> {
        let [form, rest @ ..] = words else {
            return None;
        };
        let form = match *form {
            "sin" => Form::Sine,
            "square" => Form::Square,
            "triangle" => Form::Triangle,
            "sawtooth" => Form::Sawtooth,
            "inversesawtooth" => Form::InverseSawtooth,
            "noise" => Form::Noise,
            _ => return None,
        };
        Self::parse_numbers(form, rest)
    }

    fn parse_numbers(form: Form, words: &[&str]) -> Option<Self> {
        let [base, amplitude, phase, frequency, ..] = words else {
            return None;
        };
        Some(Self {
            form,
            base: number(base)?,
            amplitude: number(amplitude)?,
            phase: number(phase)?,
            frequency: number(frequency)?,
        })
    }

    fn turn(&self, seconds: f64) -> f64 {
        self.phase + seconds * self.frequency
    }

    /// The value after `seconds`.
    pub fn at(&self, seconds: f64) -> f64 {
        let turn = self.turn(seconds);
        let part = turn.rem_euclid(1.0);
        let shape = match self.form {
            Form::Sine => (turn * TAU).sin(),
            Form::Square if part < 0.5 => 1.0,
            Form::Square => -1.0,
            Form::Triangle => (4.0 * (turn - 0.25).rem_euclid(1.0) - 2.0).abs() - 1.0,
            Form::Sawtooth => part,
            Form::InverseSawtooth => 1.0 - part,
            Form::Noise => noise((seconds + self.phase) * self.frequency),
        };
        self.base + shape * self.amplitude
    }
}

/// A change of the texture coordinates, a `tcMod` of the shader scripts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TexMod {
    /// Moves the picture by this much of its size each second.
    Scroll([f64; 2]),
    Scale([f64; 2]),
    /// Turns the picture around its centre.
    Rotate {
        degrees_per_second: f64,
    },
    /// Grows and shrinks the picture around its centre.
    Stretch(Wave),
    Transform {
        matrix: [[f64; 2]; 2],
        translation: [f64; 2],
    },
    /// Lets the picture ripple like water, depending on the place of each corner.
    Turbulence(Wave),
}

impl TexMod {
    /// Reads the words after `tcMod`.
    pub(crate) fn parse(words: &[&str]) -> Option<Self> {
        let numbers = |words: &[&str]| {
            words
                .iter()
                .map(|word| number(word))
                .collect::<Option<Vec<f64>>>()
        };
        match words {
            ["scroll", s, t, ..] => Some(Self::Scroll([number(s)?, number(t)?])),
            ["scale", s, t, ..] => Some(Self::Scale([number(s)?, number(t)?])),
            ["rotate", degrees, ..] => Some(Self::Rotate {
                degrees_per_second: number(degrees)?,
            }),
            ["stretch", wave @ ..] => Wave::parse(wave).map(Self::Stretch),
            ["transform", values @ ..] => match numbers(values.get(..6)?)?.as_slice() {
                &[m00, m01, m10, m11, t0, t1] => Some(Self::Transform {
                    matrix: [[m00, m01], [m10, m11]],
                    translation: [t0, t1],
                }),
                _ => None,
            },
            // Some scripts name the form, which the game passes over.
            ["turb", "sin", wave @ ..] | ["turb", wave @ ..] => {
                Wave::parse_numbers(Form::Sine, wave).map(Self::Turbulence)
            }
            _ => None,
        }
    }
}

/// Texture coordinates `s` and `t` made from the old ones: each row gives the factors of `s`, `t`
/// and the amount added.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Affine(pub [[f64; 3]; 2]);

impl Affine {
    pub const IDENTITY: Self = Self([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]);

    /// First `self`, then `next`.
    fn then(self, next: Self) -> Self {
        let [s, t] = self.0;
        let row = |[for_s, for_t, added]: [f64; 3]| {
            [
                for_s * s[0] + for_t * t[0],
                for_s * s[1] + for_t * t[1],
                for_s * s[2] + for_t * t[2] + added,
            ]
        };
        let [next_s, next_t] = next.0;
        Self([row(next_s), row(next_t)])
    }

    /// Scales by `factor` around the centre of the picture.
    fn around_centre(factor: f64) -> Self {
        let kept = 0.5 - 0.5 * factor;
        Self([[factor, 0.0, kept], [0.0, factor, kept]])
    }

    fn of(change: &TexMod, seconds: f64) -> Self {
        match *change {
            // Only the part beyond whole pictures counts, which keeps the numbers small.
            TexMod::Scroll([s, t]) => Self([
                [1.0, 0.0, (s * seconds).rem_euclid(1.0)],
                [0.0, 1.0, (t * seconds).rem_euclid(1.0)],
            ]),
            TexMod::Scale([s, t]) => Self([[s, 0.0, 0.0], [0.0, t, 0.0]]),
            TexMod::Rotate { degrees_per_second } => {
                let (sin, cos) = (-degrees_per_second * seconds).to_radians().sin_cos();
                Self([
                    [cos, -sin, 0.5 - 0.5 * cos + 0.5 * sin],
                    [sin, cos, 0.5 - 0.5 * sin - 0.5 * cos],
                ])
            }
            TexMod::Stretch(wave) => {
                let size = wave.at(seconds);
                if size == 0.0 {
                    Self::IDENTITY
                } else {
                    Self::around_centre(size.recip())
                }
            }
            TexMod::Transform {
                matrix: [[m00, m01], [m10, m11]],
                translation: [t0, t1],
            } => Self([[m00, m10, t0], [m01, m11, t1]]),
            TexMod::Turbulence(_) => Self::IDENTITY,
        }
    }
}

/// How a material moves and changes its light over time.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Animation {
    /// The changes of the texture coordinates, in the order they are made.
    pub texture_changes: Vec<TexMod>,
    /// A colour the picture is multiplied with, all the time.
    pub color: Option<[f64; 3]>,
    pub brightness: Option<Wave>,
    pub opacity: Option<Wave>,
    /// The opacity when it has no [`Animation::opacity`].
    pub constant_opacity: Option<f64>,
    /// How many of its pictures a material that has several shows each second.
    pub frames_per_second: f64,
}

/// What a material looks like at one moment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Moment {
    /// The texture coordinates before the turbulence.
    pub before: Affine,
    /// The amplitude of the turbulence and where in its cycle it is.
    pub turbulence: [f64; 2],
    /// The texture coordinates after the turbulence.
    pub after: Affine,
    /// Red, green and blue, from 0 to 1 each.
    pub color: [f64; 3],
    /// From 0 to 1.
    pub opacity: f64,
    /// The number of the picture shown.
    pub frame: usize,
}

impl Animation {
    /// Whether the material looks the same all the time.
    pub fn is_still(&self) -> bool {
        self.texture_changes.is_empty()
            && self.brightness.is_none()
            && self.opacity.is_none()
            && self.frames_per_second == 0.0
    }

    /// The look after `seconds`, for a material with `frames` pictures.
    pub fn at(&self, seconds: f64, frames: usize) -> Moment {
        let mut moment = Moment {
            before: Affine::IDENTITY,
            turbulence: [0.0; 2],
            after: Affine::IDENTITY,
            color: [1.0; 3],
            opacity: 1.0,
            frame: 0,
        };
        for change in &self.texture_changes {
            match change {
                TexMod::Turbulence(wave) if moment.turbulence[0] == 0.0 => {
                    moment.turbulence = [wave.amplitude, wave.turn(seconds).rem_euclid(1.0)];
                }
                change if moment.turbulence[0] == 0.0 => {
                    moment.before = moment.before.then(Affine::of(change, seconds));
                }
                change => moment.after = moment.after.then(Affine::of(change, seconds)),
            }
        }
        let level = |wave: Option<Wave>| wave.map_or(1.0, |wave| wave.at(seconds).clamp(0.0, 1.0));
        let brightness = level(self.brightness);
        moment.color = self.color.unwrap_or([1.0; 3]).map(|part| part * brightness);
        moment.opacity = match self.opacity {
            Some(_) => level(self.opacity),
            None => self.constant_opacity.unwrap_or(1.0).clamp(0.0, 1.0),
        };
        if frames > 1 {
            moment.frame = (seconds * self.frames_per_second).max(0.0) as usize % frames;
        }
        moment
    }
}

#[cfg(test)]
mod animation_tests {
    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use super::*;

    fn wave(form: Form) -> Wave {
        Wave {
            form,
            base: 0.0,
            amplitude: 1.0,
            phase: 0.0,
            frequency: 1.0,
        }
    }

    fn close(left: f64, right: f64) -> bool {
        (left - right).abs() < 1e-9
    }

    fn apply(affine: Affine, [s, t]: [f64; 2]) -> [f64; 2] {
        affine
            .0
            .map(|[for_s, for_t, added]| for_s * s + for_t * t + added)
    }

    #[rstest]
    #[case(Form::Sine, [0.0, 1.0, 0.0, -1.0])]
    #[case(Form::Square, [1.0, 1.0, -1.0, -1.0])]
    #[case(Form::Triangle, [0.0, 1.0, 0.0, -1.0])]
    #[case(Form::Sawtooth, [0.0, 0.25, 0.5, 0.75])]
    #[case(Form::InverseSawtooth, [1.0, 0.75, 0.5, 0.25])]
    fn waves_have_the_shapes_of_the_game(#[case] form: Form, #[case] quarters: [f64; 4]) {
        let values = [0.0, 0.25, 0.5, 0.75].map(|seconds| wave(form).at(seconds));

        assert!(
            values
                .iter()
                .zip(quarters)
                .all(|(&value, expected)| close(value, expected)),
            "{values:?}"
        );
    }

    #[test]
    fn noise_stays_in_its_range_and_repeats() {
        let values: Vec<f64> = (0..200)
            .map(|step| wave(Form::Noise).at(f64::from(step) * 0.37))
            .collect();
        let again: Vec<f64> = (0..200)
            .map(|step| wave(Form::Noise).at(f64::from(step) * 0.37))
            .collect();

        assert!(values.iter().all(|value| (-1.0..=1.0).contains(value)));
        assert_eq!(values, again);
    }

    #[rstest]
    #[case("scroll 0.5 -1", TexMod::Scroll([0.5, -1.0]))]
    #[case("rotate 90", TexMod::Rotate { degrees_per_second: 90.0 })]
    #[case("stretch sin 1 0.5 0 2", TexMod::Stretch(Wave { base: 1.0, amplitude: 0.5, frequency: 2.0, ..wave(Form::Sine) }))]
    #[case("turb 0 0.25 0 0.5", TexMod::Turbulence(Wave { amplitude: 0.25, frequency: 0.5, ..wave(Form::Sine) }))]
    #[case("turb sin 0 0.25 0 0.5", TexMod::Turbulence(Wave { amplitude: 0.25, frequency: 0.5, ..wave(Form::Sine) }))]
    #[case("transform 1 0 0 1 0.5 0", TexMod::Transform { matrix: [[1.0, 0.0], [0.0, 1.0]], translation: [0.5, 0.0] })]
    fn texture_changes_are_read(#[case] words: &str, #[case] expected: TexMod) {
        let words: Vec<&str> = words.split_whitespace().collect();

        assert_eq!(TexMod::parse(&words), Some(expected));
    }

    #[rstest]
    #[case("scroll 1")]
    #[case("rotate fast")]
    #[case("transform 1 0 0 1")]
    #[case("entitytranslate")]
    fn broken_texture_changes_are_passed_over(#[case] words: &str) {
        let words: Vec<&str> = words.split_whitespace().collect();

        assert_eq!(TexMod::parse(&words), None);
    }

    #[test]
    fn changes_follow_each_other_in_their_order() {
        let animation = Animation {
            texture_changes: Vec::from([TexMod::Scale([2.0, 2.0]), TexMod::Scroll([0.25, 0.0])]),
            ..Animation::default()
        };

        let moment = animation.at(1.0, 1);

        assert_eq!(apply(moment.before, [1.0, 1.0]), [2.25, 2.0]);
    }

    #[test]
    fn a_quarter_turn_keeps_the_centre_in_place() {
        let animation = Animation {
            texture_changes: Vec::from([TexMod::Rotate {
                degrees_per_second: 90.0,
            }]),
            ..Animation::default()
        };

        let moment = animation.at(1.0, 1);
        let [s, t] = apply(moment.before, [0.5, 0.5]);
        let [corner_s, corner_t] = apply(moment.before, [1.0, 0.5]);

        assert!(close(s, 0.5) && close(t, 0.5));
        assert!(
            close(corner_s, 0.5) && close(corner_t, 0.0),
            "{corner_s} {corner_t}"
        );
    }

    #[test]
    fn changes_after_the_turbulence_come_after_it() {
        let animation = Animation {
            texture_changes: Vec::from([
                TexMod::Scale([2.0, 2.0]),
                TexMod::Turbulence(Wave {
                    amplitude: 0.1,
                    phase: 0.5,
                    frequency: 0.25,
                    ..wave(Form::Sine)
                }),
                TexMod::Scale([3.0, 3.0]),
            ]),
            ..Animation::default()
        };

        let moment = animation.at(1.0, 1);

        assert_eq!(apply(moment.before, [1.0, 1.0]), [2.0, 2.0]);
        assert_eq!(moment.turbulence, [0.1, 0.75]);
        assert_eq!(apply(moment.after, [1.0, 1.0]), [3.0, 3.0]);
    }

    #[test]
    fn light_waves_stay_between_dark_and_full() {
        let animation = Animation {
            color: Some([0.5, 1.0, 0.25]),
            brightness: Some(Wave {
                amplitude: 2.0,
                ..wave(Form::Sine)
            }),
            opacity: Some(Wave {
                base: 0.5,
                amplitude: 0.0,
                ..wave(Form::Sine)
            }),
            ..Animation::default()
        };

        let peak = animation.at(0.25, 1);
        let trough = animation.at(0.75, 1);

        assert_eq!(
            (peak.color, trough.color, peak.opacity),
            ([0.5, 1.0, 0.25], [0.0; 3], 0.5)
        );
    }

    #[rstest]
    #[case(0.0, 0)]
    #[case(0.3, 2)]
    #[case(0.5, 0)]
    #[case(1.3, 2)]
    fn pictures_are_shown_in_turn(#[case] seconds: f64, #[case] frame: usize) {
        let animation = Animation {
            frames_per_second: 8.0,
            ..Animation::default()
        };

        assert_eq!(animation.at(seconds, 4).frame, frame);
    }

    #[test]
    fn a_material_without_changes_is_still() {
        assert!(Animation::default().is_still());
        assert_eq!(Animation::default().at(12.0, 1).before, Affine::IDENTITY);
    }
}

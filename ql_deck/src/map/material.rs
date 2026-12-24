//! How the map draws a material: its stages one after the other, as its shader script tells.

use alloc::vec::Vec;

use crate::map::animation::Animation;
use crate::map::deform::Deform;

/// What a colour is multiplied with before it is added to the other one, `GL_*` in the scripts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Factor {
    Zero,
    One,
    SourceColor,
    OneMinusSourceColor,
    SourceAlpha,
    OneMinusSourceAlpha,
    DestinationColor,
    OneMinusDestinationColor,
    DestinationAlpha,
    OneMinusDestinationAlpha,
    SourceAlphaSaturated,
}

impl Factor {
    fn parse(word: &str) -> Option<Self> {
        Some(match word {
            "gl_zero" => Self::Zero,
            "gl_one" => Self::One,
            "gl_src_color" => Self::SourceColor,
            "gl_one_minus_src_color" => Self::OneMinusSourceColor,
            "gl_src_alpha" => Self::SourceAlpha,
            "gl_one_minus_src_alpha" => Self::OneMinusSourceAlpha,
            "gl_dst_color" => Self::DestinationColor,
            "gl_one_minus_dst_color" => Self::OneMinusDestinationColor,
            "gl_dst_alpha" => Self::DestinationAlpha,
            "gl_one_minus_dst_alpha" => Self::OneMinusDestinationAlpha,
            "gl_src_alpha_saturate" => Self::SourceAlphaSaturated,
            _ => return None,
        })
    }
}

/// How the colour of a stage meets what is drawn already: source times the first factor plus what
/// is there times the second.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Blend {
    pub source: Factor,
    pub destination: Factor,
}

impl Blend {
    const fn new(source: Factor, destination: Factor) -> Self {
        Self {
            source,
            destination,
        }
    }

    /// Reads the words after `blendFunc`.
    pub(crate) fn parse(words: &[&str]) -> Option<Self> {
        match words {
            ["add" | "gl_add", ..] => Some(Self::new(Factor::One, Factor::One)),
            ["filter", ..] => Some(Self::new(Factor::DestinationColor, Factor::Zero)),
            ["blend", ..] => Some(Self::new(Factor::SourceAlpha, Factor::OneMinusSourceAlpha)),
            [source, destination, ..] => Some(Self::new(
                Factor::parse(source)?,
                Factor::parse(destination)?,
            )),
            _ => None,
        }
    }

    /// Whether it only multiplies what is there with the colour.
    fn is_filter(self) -> bool {
        matches!(
            (self.source, self.destination),
            (Factor::DestinationColor, Factor::Zero) | (Factor::Zero, Factor::SourceColor)
        )
    }

    /// Whether it covers what is there completely.
    fn replaces(self) -> bool {
        self == Self::new(Factor::One, Factor::Zero)
    }
}

/// Which pixels are drawn at all, by their opacity, `alphaFunc` in the scripts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlphaTest {
    AboveZero,
    BelowHalf,
    AtLeastHalf,
}

impl AlphaTest {
    pub(crate) fn parse(word: &str) -> Option<Self> {
        match word {
            "gt0" => Some(Self::AboveZero),
            "lt128" => Some(Self::BelowHalf),
            "ge128" => Some(Self::AtLeastHalf),
            _ => None,
        }
    }
}

/// What lights the colour of a stage.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Light {
    /// Nothing, it shines by itself.
    #[default]
    None,
    /// The lightmap of the surface, or the colours of its corners if it has none.
    Surface,
    /// The colours of the corners of the surface.
    Corners,
}

/// Where the texture coordinates of a stage come from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Coordinates {
    /// Those of the material.
    #[default]
    Texture,
    /// Those of the lightmap.
    Lightmap,
    /// The direction from the eye, mirrored at the surface, for shiny surfaces.
    Environment,
    /// Where the direction from the eye meets the dome of the clouds, for the layers of a sky.
    Clouds,
}

/// The endings of the six pictures of a sky box, in the order the game counts its sides.
pub const SKY_SIDES: [&str; 6] = ["rt", "bk", "lf", "ft", "up", "dn"];

/// The far away surroundings of a map, `skyParms` in the scripts.
#[derive(Debug, Clone, PartialEq)]
pub struct Sky<F> {
    /// The pictures of the sides of the box, in the order of [`SKY_SIDES`]; none if there is no box.
    pub sides: [Option<F>; 6],
    /// How high the dome of the clouds is, in game units.
    pub cloud_height: f32,
}

/// Which sides of the surfaces are drawn.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Cull {
    /// Only the front sides.
    #[default]
    Back,
    /// Only the back sides.
    Front,
    /// Both sides.
    None,
}

/// One layer of a material, drawn over the ones before it.
#[derive(Debug, Clone, PartialEq)]
pub struct Stage<F> {
    /// Its pictures, shown in turn if there are several; none for plain white.
    pub frames: Vec<F>,
    /// Whether its pictures stop at their edges instead of repeating, `clampMap`.
    pub clamped: bool,
    /// `None` for one that covers what is there.
    pub blend: Option<Blend>,
    pub alpha_test: Option<AlphaTest>,
    pub depth_write: bool,
    /// Draws only where the stages before it were drawn, `depthFunc equal`.
    pub depth_equal: bool,
    pub light: Light,
    /// Whether the opacity is multiplied with that of the corners.
    pub corner_opacity: bool,
    pub coordinates: Coordinates,
    pub animation: Animation,
}

impl<F> Default for Stage<F> {
    fn default() -> Self {
        Self {
            frames: Vec::new(),
            clamped: false,
            blend: None,
            alpha_test: None,
            depth_write: true,
            depth_equal: false,
            light: Light::None,
            corner_opacity: false,
            coordinates: Coordinates::Texture,
            animation: Animation::default(),
        }
    }
}

impl<F> Stage<F> {
    fn is_lightmap(&self) -> bool {
        self.frames.is_empty() && self.light == Light::Surface
    }

    /// The same stage with other pictures.
    pub(crate) fn with_frames<G>(self, frames: Vec<G>) -> Stage<G> {
        Stage {
            frames,
            clamped: self.clamped,
            blend: self.blend,
            alpha_test: self.alpha_test,
            depth_write: self.depth_write,
            depth_equal: self.depth_equal,
            light: self.light,
            corner_opacity: self.corner_opacity,
            coordinates: self.coordinates,
            animation: self.animation,
        }
    }
}

/// Where a material comes in the order of drawing, the `sort` of the scripts.
pub mod sort {
    pub const SKY: u8 = 2;
    pub const OPAQUE: u8 = 3;
    pub const DECAL: u8 = 4;
    pub const SEE_THROUGH: u8 = 5;
    pub const UNDERWATER: u8 = 8;
    pub const BLEND: u8 = 9;

    /// Reads the word after `sort`.
    pub(crate) fn parse(word: &str) -> Option<u8> {
        match word {
            "portal" => Some(1),
            "sky" => Some(SKY),
            "opaque" => Some(OPAQUE),
            "decal" => Some(DECAL),
            "seethrough" => Some(SEE_THROUGH),
            "banner" => Some(6),
            "underwater" => Some(UNDERWATER),
            "additive" => Some(BLEND),
            "nearest" => Some(16),
            number => number
                .parse::<f32>()
                .ok()
                .filter(|number| number.is_finite())
                .map(|number| number.clamp(0.0, 16.0) as u8),
        }
    }
}

/// How the map draws a material.
#[derive(Debug, Clone, PartialEq)]
pub struct Look<F> {
    pub stages: Vec<Stage<F>>,
    pub cull: Cull,
    /// See [`sort`]; up to [`sort::OPAQUE`] it hides what is behind it.
    pub sort: u8,
    /// Drawn a little in front of where it is, for marks on walls (`polygonOffset`).
    pub pulled_forward: bool,
    /// Made up for a material without a shader script.
    pub implicit: bool,
    /// For the sky, the box drawn before the stages, which are its clouds.
    pub sky: Option<Sky<F>>,
    /// How the corners move, at most [`MOST_DEFORMS`](super::MOST_DEFORMS).
    pub deforms: Vec<Deform>,
}

impl<F> Look<F> {
    /// What the game draws for a material without a shader script: its picture in its light.
    pub(crate) fn implicit(picture: F) -> Self {
        Self {
            stages: Vec::from([Stage {
                frames: Vec::from([picture]),
                light: Light::Surface,
                ..Stage::default()
            }]),
            cull: Cull::Back,
            sort: sort::OPAQUE,
            pulled_forward: false,
            implicit: true,
            sky: None,
            deforms: Vec::new(),
        }
    }

    /// A liquid without a shader script, which lets one see through it.
    pub(crate) fn liquid(picture: F) -> Self {
        let animation = Animation {
            constant_opacity: Some(0.55),
            ..Animation::default()
        };
        Self {
            stages: Vec::from([Stage {
                frames: Vec::from([picture]),
                blend: Some(Blend::new(Factor::SourceAlpha, Factor::OneMinusSourceAlpha)),
                depth_write: false,
                animation,
                ..Stage::default()
            }]),
            cull: Cull::None,
            sort: sort::UNDERWATER,
            pulled_forward: false,
            implicit: true,
            sky: None,
            deforms: Vec::new(),
        }
    }

    /// Whether it hides what is behind it and comes before what is seen through.
    pub fn is_solid(&self) -> bool {
        self.sort <= sort::OPAQUE
    }

    /// The sort the game gives a script that names none.
    pub(crate) fn default_sort(stages: &[Stage<F>], pulled_forward: bool) -> u8 {
        match stages.first() {
            _ if pulled_forward => sort::DECAL,
            Some(first) if first.blend.is_some_and(|blend| !blend.replaces()) => {
                if first.depth_write {
                    sort::SEE_THROUGH
                } else {
                    sort::BLEND
                }
            }
            _ => sort::OPAQUE,
        }
    }
}

/// Joins a lightmap stage and a picture stage that multiplies with it into one picture stage in
/// the light of the surface, as the game does with two textures at once.
pub(crate) fn join_light<F>(mut stages: Vec<Stage<F>>) -> Vec<Stage<F>> {
    let joinable = match stages.as_slice() {
        [first, second, ..] => {
            let (lightmap, picture) = if first.is_lightmap() {
                (first, second)
            } else {
                (second, first)
            };
            second.blend.is_some_and(Blend::is_filter)
                && lightmap.is_lightmap()
                && !picture.is_lightmap()
                && picture.light == Light::None
        }
        _ => false,
    };
    if !joinable {
        return stages;
    }
    let second = stages.remove(1);
    let first = stages.remove(0);
    let joined = if first.is_lightmap() {
        Stage {
            blend: first.blend,
            depth_write: first.depth_write,
            depth_equal: first.depth_equal,
            alpha_test: second.alpha_test.or(first.alpha_test),
            light: Light::Surface,
            ..second
        }
    } else {
        Stage {
            light: Light::Surface,
            ..first
        }
    };
    stages.insert(0, joined);
    stages
}

#[cfg(test)]
mod material_tests {
    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use super::*;

    impl<F> Stage<F> {
        fn lightmap() -> Self {
            Self {
                light: Light::Surface,
                coordinates: Coordinates::Lightmap,
                ..Self::default()
            }
        }
    }

    fn picture(name: &'static str, blend: Option<Blend>) -> Stage<&'static str> {
        Stage {
            frames: Vec::from([name]),
            depth_write: blend.is_none_or(Blend::replaces),
            blend,
            ..Stage::default()
        }
    }

    const FILTER: Blend = Blend::new(Factor::DestinationColor, Factor::Zero);
    const ADD: Blend = Blend::new(Factor::One, Factor::One);

    #[rstest]
    #[case("add", ADD)]
    #[case("filter", FILTER)]
    #[case("gl_zero gl_src_color", Blend::new(Factor::Zero, Factor::SourceColor))]
    #[case("gl_src_alpha gl_one", Blend::new(Factor::SourceAlpha, Factor::One))]
    fn blending_is_read(#[case] words: &str, #[case] expected: Blend) {
        let words: Vec<&str> = words.split_whitespace().collect();

        assert_eq!(Blend::parse(&words), Some(expected));
    }

    #[test]
    fn a_lightmap_and_its_picture_become_one_stage() {
        let stages = Vec::from([
            Stage::lightmap(),
            picture("wall", Some(FILTER)),
            picture("glow", Some(ADD)),
        ]);

        let joined = join_light(stages);

        assert_eq!(joined.len(), 2);
        assert_eq!(
            (
                joined[0].frames.as_slice(),
                joined[0].light,
                joined[0].blend,
                joined[0].depth_write
            ),
            (&["wall"][..], Light::Surface, None, true)
        );
        assert_eq!(joined[1].frames, ["glow"]);
    }

    #[test]
    fn a_grate_keeps_its_test_when_the_lightmap_comes_second() {
        let grate = Stage {
            alpha_test: Some(AlphaTest::AtLeastHalf),
            ..picture("grate", None)
        };
        let light = Stage {
            blend: Some(FILTER),
            depth_equal: true,
            depth_write: false,
            ..Stage::lightmap()
        };

        let joined = join_light(Vec::from([grate, light]));

        assert_eq!(joined.len(), 1);
        assert_eq!(
            (joined[0].alpha_test, joined[0].light, joined[0].depth_equal),
            (Some(AlphaTest::AtLeastHalf), Light::Surface, false)
        );
    }

    #[test]
    fn stages_that_do_not_multiply_stay_apart() {
        let stages = Vec::from([Stage::lightmap(), picture("glow", Some(ADD))]);

        assert_eq!(join_light(stages).len(), 2);
    }

    #[rstest]
    #[case(None, false, sort::OPAQUE)]
    #[case(Some(ADD), false, sort::BLEND)]
    #[case(None, true, sort::DECAL)]
    fn scripts_without_a_sort_get_the_one_of_the_game(
        #[case] blend: Option<Blend>,
        #[case] pulled_forward: bool,
        #[case] expected: u8,
    ) {
        let stages = [picture("a", blend)];

        assert_eq!(Look::default_sort(&stages, pulled_forward), expected);
    }

    #[test]
    fn see_through_stages_that_keep_their_depth_are_sorted_before_the_others() {
        let stages = [Stage {
            depth_write: true,
            ..picture(
                "grate",
                Some(Blend::new(Factor::SourceAlpha, Factor::OneMinusSourceAlpha)),
            )
        }];

        assert_eq!(Look::default_sort(&stages, false), sort::SEE_THROUGH);
    }

    #[rstest]
    #[case("banner", Some(6))]
    #[case("6", Some(6))]
    #[case("99", Some(16))]
    #[case("soon", None)]
    fn sorts_are_read_by_name_or_number(#[case] word: &str, #[case] expected: Option<u8>) {
        assert_eq!(sort::parse(word), expected);
    }
}

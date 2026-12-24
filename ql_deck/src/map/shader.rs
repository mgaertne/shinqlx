//! The shader scripts of the game: the stages of each material, and the one picture that stands
//! for it where only one is shown.

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use crate::map::animation::{TexMod, Wave};
use crate::map::deform::{Deform, MOST_DEFORMS};
use crate::map::material::{
    self, AlphaTest, Blend, Coordinates, Cull, Factor, Light, Look, SKY_SIDES, Sky, Stage,
};
use crate::map::textures::Paint;

/// The most pictures an `animMap` can show in turn.
const MOST_FRAMES: usize = 8;

/// How the colour of a stage mostly meets what is behind it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Replace,
    Add,
    Alpha,
    /// What is behind times the colour.
    Filter,
    /// What is behind times one minus the colour.
    InvertedFilter,
    Other,
}

impl Kind {
    /// Sorts by what stays of the colour behind, which tells how the surface looks most.
    fn of(blend: Option<Blend>) -> Self {
        let Some(blend) = blend else {
            return Self::Replace;
        };
        match (blend.source, blend.destination) {
            (_, Factor::One) => Self::Add,
            (_, Factor::OneMinusSourceAlpha) => Self::Alpha,
            (Factor::One, Factor::Zero) => Self::Replace,
            (Factor::DestinationColor, Factor::Zero) | (Factor::Zero, Factor::SourceColor) => {
                Self::Filter
            }
            (Factor::Zero, Factor::OneMinusSourceColor) => Self::InvertedFilter,
            _ => Self::Other,
        }
    }
}

/// A stage while it is read.
#[derive(Debug, Default)]
struct Reading {
    stage: Stage<String>,
    /// Whether the script asks for `depthWrite`, which blending turns off otherwise.
    keeps_depth: bool,
    /// Whether it shows the lightmap, whatever `rgbGen` it names.
    lightmap: bool,
    /// Whether it takes the colours of the corners as they are, which keeps their opacity too.
    corner_colors: bool,
    /// Whether it names an `alphaGen`.
    opacity_named: bool,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Script {
    stages: Vec<Stage<String>>,
    editor_image: Option<String>,
    polygon_offset: bool,
    cull: Cull,
    sort: Option<u8>,
    /// Fog and the like, which the map does not show as surfaces.
    hidden: bool,
    /// The name the pictures of the sky box start with, if there is a box, and the height of the
    /// clouds.
    sky: Option<(Option<String>, f32)>,
    deforms: Vec<Deform>,
}

/// How high the game puts the clouds of a sky that names no height.
const CLOUD_HEIGHT: f32 = 512.0;

/// The picture that stands for a material.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Choice {
    /// The names of pictures, the preferred one first.
    pub(crate) images: Vec<String>,
    pub(crate) paint: Paint,
}

impl Choice {
    /// A material without a shader, which shows the picture of its name.
    pub(crate) fn plain(material: &str) -> Self {
        Self {
            images: Vec::from([material.into()]),
            paint: Paint::Opaque,
        }
    }
}

/// Reads `( r g b )`, with or without spaces at the brackets.
fn color(words: &[&str]) -> Option<[f64; 3]> {
    let mut numbers = words
        .iter()
        .map(|word| word.trim_matches(['(', ')']))
        .filter(|word| !word.is_empty())
        .map(|word| word.parse::<f64>().ok().filter(|value| value.is_finite()));
    let mut next = || numbers.next().flatten().map(|value| value.clamp(0.0, 1.0));
    Some([next()?, next()?, next()?])
}

fn is_picture(image: &str) -> bool {
    !image.starts_with(['$', '*'])
}

impl Reading {
    fn word(&mut self, words: &[&str]) {
        let stage = &mut self.stage;
        match words {
            ["map" | "clampmap", "$lightmap", ..] => {
                stage.frames.clear();
                stage.coordinates = Coordinates::Lightmap;
                self.lightmap = true;
            }
            [map @ ("map" | "clampmap"), image, ..] => {
                stage.frames = Vec::from_iter(is_picture(image).then(|| (*image).into()));
                stage.clamped = *map == "clampmap";
                self.lightmap = false;
            }
            ["animmap", rate, images @ ..] => {
                stage.frames = images
                    .iter()
                    .filter(|image| is_picture(image))
                    .take(MOST_FRAMES)
                    .map(|&image| image.into())
                    .collect();
                stage.animation.frames_per_second = rate
                    .parse()
                    .ok()
                    .filter(|rate: &f64| rate.is_finite() && *rate > 0.0)
                    .unwrap_or_default();
            }
            ["blendfunc", rest @ ..] => stage.blend = Blend::parse(rest),
            ["alphafunc", test, ..] => stage.alpha_test = AlphaTest::parse(test),
            ["depthwrite", ..] => self.keeps_depth = true,
            ["depthfunc", "equal", ..] => stage.depth_equal = true,
            ["tcgen" | "texgen", "environment", ..] => {
                stage.coordinates = Coordinates::Environment;
            }
            ["tcgen" | "texgen", "lightmap", ..] => stage.coordinates = Coordinates::Lightmap,
            ["tcgen" | "texgen", "base" | "texture", ..] => {
                stage.coordinates = Coordinates::Texture;
            }
            ["tcmod", rest @ ..] => stage.animation.texture_changes.extend(TexMod::parse(rest)),
            ["rgbgen", how, rest @ ..] => {
                self.corner_colors = matches!(*how, "vertex" | "exactvertex");
                stage.light = Light::None;
                match *how {
                    "wave" => stage.animation.brightness = Wave::parse(rest),
                    "const" => stage.animation.color = color(rest),
                    "vertex" | "exactvertex" | "oneminusvertex" | "lightingdiffuse" => {
                        stage.light = Light::Corners;
                    }
                    _ => {}
                }
            }
            ["alphagen", how, rest @ ..] => {
                self.opacity_named = true;
                match *how {
                    "wave" => stage.animation.opacity = Wave::parse(rest),
                    "const" => {
                        stage.animation.constant_opacity =
                            rest.first().and_then(|value| value.parse().ok());
                    }
                    "vertex" | "oneminusvertex" => stage.corner_opacity = true,
                    _ => {}
                }
            }
            _ => {}
        }
    }

    fn finish(self) -> Stage<String> {
        let blends = Kind::of(self.stage.blend) != Kind::Replace;
        let light = if self.lightmap {
            Light::Surface
        } else {
            self.stage.light
        };
        Stage {
            depth_write: self.keeps_depth || !blends,
            light,
            // Like the game, where `rgbGen vertex` copies the opacity of the corners as well.
            corner_opacity: self.stage.corner_opacity
                || (self.corner_colors && !self.opacity_named),
            ..self.stage
        }
    }
}

impl Script {
    /// The one picture that stands for the material.
    pub(crate) fn choice(&self, material: &str) -> Choice {
        let paint = match self.stages.first() {
            Some(first) if first.alpha_test.is_some() => Paint::Cutout,
            Some(first) => match Kind::of(first.blend) {
                Kind::Add => Paint::Additive,
                Kind::Alpha => Paint::Blended,
                Kind::Filter => Paint::Filter,
                Kind::InvertedFilter => Paint::InvertedFilter,
                Kind::Replace | Kind::Other => Paint::Opaque,
            },
            None => Paint::Opaque,
        };
        let pictured = || {
            self.stages
                .iter()
                .filter_map(|stage| Some((stage, stage.frames.first()?)))
        };
        let named = pictured().find(|(_, image)| stem(image) == material);
        let plain = pictured().find(|(stage, _)| {
            stage.coordinates != Coordinates::Environment
                && (Kind::of(stage.blend) != Kind::Add || paint == Paint::Additive)
        });
        let chosen = named.or(plain).or_else(|| pictured().next());
        let mut images: Vec<String> = chosen
            .map(|(_, image)| image.clone())
            .into_iter()
            .chain(self.editor_image.clone())
            .collect();
        images.push(material.into());
        Choice { images, paint }
    }

    /// How the map draws the material, with the names of its pictures.
    pub(crate) fn look(&self) -> Look<String> {
        let mut stages = if self.hidden {
            Vec::new()
        } else {
            material::join_light(self.stages.clone())
        };
        let sky = self.sky.as_ref().map(|(sides, cloud_height)| {
            // The game puts the layers of a sky on the dome of its clouds, whatever they name.
            for stage in &mut stages {
                stage.coordinates = Coordinates::Clouds;
            }
            Sky {
                sides: SKY_SIDES.map(|side| sides.as_ref().map(|sides| format!("{sides}_{side}"))),
                cloud_height: *cloud_height,
            }
        });
        Look {
            sort: self.sort.unwrap_or_else(|| match sky {
                Some(_) => material::sort::SKY,
                None => Look::default_sort(&self.stages, self.polygon_offset),
            }),
            stages,
            cull: self.cull,
            pulled_forward: self.polygon_offset,
            implicit: false,
            sky,
            deforms: self.deforms.clone(),
        }
    }

    fn word(&mut self, words: &[&str]) {
        match words {
            ["qer_editorimage", image, ..] => self.editor_image = Some((*image).into()),
            ["polygonoffset", ..] => self.polygon_offset = true,
            ["cull", "none" | "disable" | "twosided", ..] => self.cull = Cull::None,
            ["cull", "back" | "backside" | "backsided", ..] => self.cull = Cull::Front,
            ["sort", value, ..] => self.sort = material::sort::parse(value),
            ["fogparms", ..] => self.hidden = true,
            ["deformvertexes", deform @ ..] => {
                if let Some(deform) =
                    Deform::parse(deform).filter(|_| self.deforms.len() < MOST_DEFORMS)
                {
                    self.deforms.push(deform);
                }
            }
            ["skyparms", sides, rest @ ..] => {
                let sides = (*sides != "-" && is_picture(sides)).then(|| (*sides).into());
                let cloud_height = rest
                    .first()
                    .and_then(|height| height.parse::<f32>().ok())
                    .filter(|height| height.is_finite() && *height > 0.0)
                    .unwrap_or(CLOUD_HEIGHT);
                self.sky = Some((sides, cloud_height));
            }
            _ => {}
        }
    }
}

/// A name without the ending of a picture file.
pub(crate) fn stem(name: &str) -> &str {
    match name.rsplit_once('.') {
        Some((stem, "tga" | "jpg" | "jpeg" | "png")) => stem,
        _ => name,
    }
}

/// Adds the shaders of a script; a shader that is known already stays as it is.
pub(crate) fn read(script: &[u8], into: &mut BTreeMap<String, Script>) {
    let text = String::from_utf8_lossy(script).to_ascii_lowercase();
    let mut depth = 0_usize;
    let mut name = String::new();
    let mut shader = Script::default();
    let mut reading = Reading::default();
    for line in text.lines() {
        let line = line.split("//").next().unwrap_or_default();
        let spaced = line.replace('{', " { ").replace('}', " } ");
        let words: Vec<&str> = spaced.split_whitespace().collect();
        for statement in words
            .split_inclusive(|&word| word == "{" || word == "}")
            .flat_map(|part| match part.split_last() {
                Some((&brace @ ("{" | "}"), before)) => [before.to_vec(), Vec::from([brace])],
                _ => [part.to_vec(), Vec::new()],
            })
            .filter(|statement| !statement.is_empty())
        {
            match statement.as_slice() {
                ["{"] => {
                    depth += 1;
                    if depth == 2 {
                        reading = Reading::default();
                    }
                }
                ["}"] => {
                    match depth {
                        1 => {
                            let read = core::mem::take(&mut shader);
                            into.entry(name.clone()).or_insert(read);
                        }
                        2 => shader.stages.push(core::mem::take(&mut reading).finish()),
                        _ => {}
                    }
                    depth = depth.saturating_sub(1);
                }
                [first, ..] if depth == 0 => name = (*first).to_string(),
                words if depth == 1 => shader.word(words),
                words if depth == 2 => reading.word(words),
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod shader_tests {
    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use super::*;

    const SCRIPT: &str = r"
// invented
textures/test/lit
{
    qer_editorimage textures/test/editor.tga
    {
        map $lightmap
    }
    {
        map textures/test/base.tga
        blendFunc GL_DST_COLOR GL_ZERO
    }
}
textures/test/grate { cull none
    { map textures/test/grate.tga
      alphaFunc GE128 }
}
textures/test/flame
{
    {
        animMap 8 textures/test/flame1 textures/test/flame2
        blendFunc add
    }
}
textures/test/shiny
{
    {
        map textures/test/sky
        tcGen environment
    }
    {
        map textures/test/metal
        blendFunc blend
    }
}
textures/test/fog
{
    fogparms ( 0 0 0 ) 512
}
";

    fn shaders(scripts: &[&str]) -> BTreeMap<String, Script> {
        let mut shaders = BTreeMap::new();
        for script in scripts {
            read(script.as_bytes(), &mut shaders);
        }
        shaders
    }

    #[rstest]
    #[case::lightmap_first("textures/test/lit", "textures/test/base.tga", Paint::Opaque)]
    #[case::cut_out("textures/test/grate", "textures/test/grate.tga", Paint::Cutout)]
    #[case::glowing("textures/test/flame", "textures/test/flame1", Paint::Additive)]
    #[case::reflection_skipped("textures/test/shiny", "textures/test/metal", Paint::Opaque)]
    fn the_picture_of_a_shader_is_found(
        #[case] material: &str,
        #[case] image: &str,
        #[case] paint: Paint,
    ) {
        let choice = shaders(&[SCRIPT])[material].choice(material);

        assert_eq!((choice.images[0].as_str(), choice.paint), (image, paint));
    }

    #[rstest]
    #[case("add", Kind::Add)]
    #[case("gl_one gl_one", Kind::Add)]
    #[case("gl_src_alpha gl_one", Kind::Add)]
    #[case("blend", Kind::Alpha)]
    #[case("gl_src_alpha gl_one_minus_src_alpha", Kind::Alpha)]
    #[case("gl_one gl_one_minus_src_alpha", Kind::Alpha)]
    #[case("gl_one gl_zero", Kind::Replace)]
    #[case("gl_dst_color gl_zero", Kind::Filter)]
    #[case("filter", Kind::Filter)]
    #[case("gl_zero gl_one_minus_src_color", Kind::InvertedFilter)]
    #[case("gl_dst_color gl_src_alpha", Kind::Other)]
    fn blending_is_sorted_by_what_stays_behind(#[case] words: &str, #[case] expected: Kind) {
        let words: Vec<&str> = words.split_whitespace().collect();

        assert_eq!(Kind::of(Blend::parse(&words)), expected);
    }

    #[test]
    fn marks_on_walls_are_pulled_forward_and_darken() {
        let script = "textures/test/mark\n{\npolygonOffset\n{\nmap textures/test/mark.tga\n\
                      rgbGen const (.45 .5 .5 )\nblendFunc GL_ZERO GL_ONE_MINUS_SRC_COLOR\n}\n}\n\
                      textures/test/stain\n{\n{\nmap textures/test/stain.tga\nblendFunc filter\n}\n}";
        let shaders = shaders(&[script]);

        let mark = &shaders["textures/test/mark"];
        let stain = &shaders["textures/test/stain"];
        let look = mark.look();

        assert_eq!(
            mark.choice("textures/test/mark").paint,
            Paint::InvertedFilter
        );
        assert_eq!(
            (
                look.pulled_forward,
                look.sort,
                look.stages[0].animation.color
            ),
            (true, material::sort::DECAL, Some([0.45, 0.5, 0.5]))
        );
        assert_eq!(stain.choice("textures/test/stain").paint, Paint::Filter);
    }

    #[test]
    fn a_lightmapped_shader_is_one_stage_in_its_light() {
        let script = "textures/test/lava\n{\n{\nmap $lightmap\n}\n{\nmap textures/test/lava.tga\n\
                      blendfunc filter\ntcMod turb 0 .25 0 .1\ntcMod scroll 0.1 0\n}\n{\n\
                      clampmap textures/test/glow.tga\nblendFunc GL_SRC_ALPHA GL_ONE\n\
                      rgbGen vertex\nalphaGen const 0.5\n}\n}";

        let look = shaders(&[script])["textures/test/lava"].look();

        assert_eq!(look.stages.len(), 2);
        let [lava, glow] = [&look.stages[0], &look.stages[1]];
        assert_eq!(
            (
                lava.frames.as_slice(),
                lava.light,
                lava.blend,
                lava.depth_write
            ),
            (
                &["textures/test/lava.tga".to_string()][..],
                Light::Surface,
                None,
                true
            )
        );
        assert_eq!(lava.animation.texture_changes.len(), 2);
        assert_eq!(
            (
                glow.clamped,
                glow.light,
                glow.depth_write,
                glow.animation.constant_opacity
            ),
            (true, Light::Corners, false, Some(0.5))
        );
        assert_eq!(look.sort, material::sort::OPAQUE);
    }

    #[rstest]
    #[case::vertex_keeps_the_opacity_of_the_corners("rgbGen vertex", true)]
    #[case::exact_vertex_too("rgbGen exactVertex", true)]
    #[case::named_opacity_wins("rgbGen vertex\nalphaGen const 1", false)]
    #[case::lighting_computes_its_own("rgbGen lightingDiffuse", false)]
    #[case::no_corners("rgbGen identity", false)]
    fn corner_colors_bring_their_opacity_like_in_the_game(
        #[case] words: &str,
        #[case] expected: bool,
    ) {
        let script =
            alloc::format!("a\n{{\n{{\nmap b.tga\nblendFunc GL_SRC_ALPHA GL_ONE\n{words}\n}}\n}}");

        let look = shaders(&[&script])["a"].look();

        assert_eq!(look.stages[0].corner_opacity, expected);
    }

    #[test]
    fn several_pictures_are_shown_in_turn() {
        let look = shaders(&[SCRIPT])["textures/test/flame"].look();

        assert_eq!(
            look.stages[0].frames,
            ["textures/test/flame1", "textures/test/flame2"]
        );
        assert_eq!(look.stages[0].animation.frames_per_second, 8.0);
        assert_eq!(look.sort, material::sort::BLEND);
    }

    #[test]
    fn script_settings_are_read() {
        let shaders = shaders(&[SCRIPT]);

        let grate = shaders["textures/test/grate"].look();
        let shiny = shaders["textures/test/shiny"].look();

        assert_eq!(
            (grate.cull, grate.stages[0].alpha_test),
            (Cull::None, Some(AlphaTest::AtLeastHalf))
        );
        assert_eq!(shiny.stages[0].coordinates, Coordinates::Environment);
        assert!(shaders["textures/test/fog"].look().stages.is_empty());
    }

    #[test]
    fn at_most_three_deforms_are_kept_and_normals_are_passed_over() {
        let script = "textures/test/flag\n{\ndeformVertexes normal 0.5 2\n\
                      deformVertexes autosprite2\ndeformVertexes bulge 1 2 3\n\
                      deformVertexes move 0 0 4 sin 0 1 0 1\ndeformVertexes autosprite\n}";

        let deforms = shaders(&[script])["textures/test/flag"].look().deforms;

        assert_eq!(deforms.len(), MOST_DEFORMS);
        assert_eq!(
            (deforms[0], deforms[1]),
            (
                Deform::LongSprite,
                Deform::Bulge {
                    width: 1.0,
                    height: 2.0,
                    speed: 3.0
                }
            )
        );
    }

    #[rstest]
    #[case::box_and_clouds("skyparms env/test/space 256 -", Some("env/test/space_ft"), 256.0, 1)]
    #[case::clouds_only("skyparms - - -", None, 512.0, 1)]
    #[case::box_only("skyparms env/test/space - -", Some("env/test/space_ft"), 512.0, 0)]
    fn a_sky_has_its_box_and_its_clouds(
        #[case] parms: &str,
        #[case] front: Option<&str>,
        #[case] cloud_height: f32,
        #[case] layers: usize,
    ) {
        let clouds = "{\nmap textures/test/clouds\nblendFunc add\ntcGen environment\n}\n";
        let script = format!(
            "textures/test/sky\n{{\nsurfaceparm sky\n{parms}\n{}}}",
            clouds.repeat(layers)
        );

        let look = shaders(&[&script])["textures/test/sky"].look();
        let sky = look.sky.expect("the script names skyParms");

        assert_eq!(
            (sky.sides[3].as_deref(), sky.cloud_height, look.sort),
            (front, cloud_height, material::sort::SKY)
        );
        assert_eq!(look.stages.len(), layers);
        assert!(
            look.stages
                .iter()
                .all(|stage| stage.coordinates == Coordinates::Clouds)
        );
    }

    #[test]
    fn the_first_definition_stays_and_broken_scripts_are_passed_over() {
        let shaders = shaders(&[
            "a\n{\n{\nmap first\n}\n}",
            "a\n{\n{\nmap second\n}\n}\n}\n}\nb\n{\n",
        ]);

        assert_eq!(shaders.len(), 1);
        assert_eq!(shaders["a"].choice("a").images, ["first", "a"]);
    }
}

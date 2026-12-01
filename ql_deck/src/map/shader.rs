//! The shader scripts of the game, as far as they tell which picture a material shows and how.

use alloc::{
    collections::BTreeMap,
    string::{String, ToString},
    vec::Vec,
};

use crate::map::textures::Paint;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Blend {
    #[default]
    Replace,
    Add,
    Alpha,
    Other,
}

#[derive(Debug, Clone, Default)]
struct Stage {
    image: Option<String>,
    blend: Blend,
    cut_out: bool,
    /// Reflections of the surroundings, which do not look like the surface.
    mirrored: bool,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Script {
    stages: Vec<Stage>,
    editor_image: Option<String>,
}

/// A picture a material can show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Choice {
    /// The names of pictures, the preferred one first.
    pub(crate) images: Vec<String>,
    pub(crate) paint: Paint,
}

fn blend(words: &[&str]) -> Blend {
    match words {
        ["add" | "gl_add", ..] | ["gl_one", "gl_one", ..] => Blend::Add,
        ["blend", ..] | ["gl_src_alpha", "gl_one_minus_src_alpha", ..] => Blend::Alpha,
        ["gl_one", "gl_zero", ..] => Blend::Replace,
        _ => Blend::Other,
    }
}

impl Stage {
    fn word(&mut self, words: &[&str]) {
        match words {
            ["map" | "clampmap", image, ..] | ["animmap", _, image, ..]
                if !image.starts_with(['$', '*']) =>
            {
                self.image = Some((*image).into());
            }
            ["blendfunc", rest @ ..] => self.blend = blend(rest),
            ["alphafunc", ..] => self.cut_out = true,
            ["tcgen", "environment", ..] => self.mirrored = true,
            _ => {}
        }
    }
}

impl Script {
    pub(crate) fn choice(&self, material: &str) -> Choice {
        let paint = match self.stages.first() {
            Some(first) if first.cut_out => Paint::Cutout,
            Some(first) if first.blend == Blend::Add => Paint::Additive,
            Some(first) if first.blend == Blend::Alpha => Paint::Blended,
            _ => Paint::Opaque,
        };
        let pictured = || {
            self.stages
                .iter()
                .filter_map(|stage| Some((stage, stage.image.as_ref()?)))
        };
        let named = pictured().find(|(_, image)| stem(image) == material);
        let plain = pictured().find(|(stage, _)| {
            !stage.mirrored && (stage.blend != Blend::Add || paint == Paint::Additive)
        });
        let mut images: Vec<String> = named
            .or(plain)
            .or_else(|| pictured().next())
            .map(|(_, image)| image.clone())
            .into_iter()
            .chain(self.editor_image.clone())
            .collect();
        images.push(material.into());
        Choice { images, paint }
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
                        shader.stages.push(Stage::default());
                    }
                }
                ["}"] => {
                    if depth == 1 {
                        let read = core::mem::take(&mut shader);
                        into.entry(name.clone()).or_insert(read);
                    }
                    depth = depth.saturating_sub(1);
                }
                [first, ..] if depth == 0 => name = (*first).to_string(),
                ["qer_editorimage", image, ..] if depth == 1 => {
                    shader.editor_image = Some((*image).into());
                }
                words if depth == 2 => {
                    if let Some(stage) = shader.stages.last_mut() {
                        stage.word(words);
                    }
                }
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
";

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
        let mut shaders = BTreeMap::new();
        read(SCRIPT.as_bytes(), &mut shaders);

        let choice = shaders[material].choice(material);

        assert_eq!((choice.images[0].as_str(), choice.paint), (image, paint));
    }

    #[test]
    fn the_first_definition_stays_and_broken_scripts_are_passed_over() {
        let mut shaders = BTreeMap::new();
        read(b"a\n{\n{\nmap first\n}\n}", &mut shaders);
        read(b"a\n{\n{\nmap second\n}\n}\n}\n}\nb\n{\n", &mut shaders);

        assert_eq!(shaders.len(), 1);
        assert_eq!(shaders["a"].choice("a").images, ["first", "a"]);
    }
}

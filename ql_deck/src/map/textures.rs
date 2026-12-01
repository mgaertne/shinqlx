//! The pictures of the materials of a map.

use alloc::{
    collections::{BTreeMap, BTreeSet},
    format,
    string::String,
    vec::Vec,
};
use std::io::Cursor;

use image::{ImageFormat, ImageReader, Limits};

use crate::map::{
    shader::{self, Choice, Script},
    source::MapError,
};

/// The widest and highest picture that is taken, far more than the game has.
const LARGEST_SIDE: u32 = 4096;

/// A place that holds the files that make a map look like in the game. Names are paths like
/// `textures/base_wall/metal.jpg`, in lower case with `/` between their parts.
pub trait AssetSource: Send + Sync {
    /// The content of all shader scripts, the one that counts most first.
    fn shader_scripts(&self) -> Result<Vec<Vec<u8>>, MapError>;

    /// Those of the files that exist here.
    fn files(&self, names: &[String]) -> Result<BTreeMap<String, Vec<u8>>, MapError>;
}

/// How the picture of a material covers a surface.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Paint {
    /// It hides what is behind.
    #[default]
    Opaque,
    /// It hides what is behind except where it is transparent, like a grate.
    Cutout,
    /// Its light is added to what is behind, like a flame.
    Additive,
    /// What is behind shines through.
    Blended,
}

/// The picture of a material.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Texture {
    /// How it covers a surface.
    pub paint: Paint,
    /// The width in pixels.
    pub width: u32,
    /// The height in pixels.
    pub height: u32,
    /// Four bytes for red, green, blue and opacity of every pixel, row by row.
    pub pixels: Vec<u8>,
}

/// Whether a name that comes from a file can be asked of an [`AssetSource`]: it cannot leave the
/// directory it is looked up in.
pub fn is_asset_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..")
        && !name.contains(['\\', ':', '\0', '\n'])
}

/// The files that can hold a picture, in the order the game tries them.
fn candidates(image: &str) -> impl Iterator<Item = String> + '_ {
    let stem = shader::stem(image);
    let named = (stem != image).then(|| image.into());
    named
        .into_iter()
        .chain(["tga", "jpg", "png"].map(|ending| format!("{stem}.{ending}")))
        .filter(|name| is_asset_name(name))
}

fn decode(name: &str, content: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let format = ImageFormat::from_path(name).ok()?;
    let mut reader = ImageReader::with_format(Cursor::new(content), format);
    let mut limits = Limits::default();
    limits.max_image_width = Some(LARGEST_SIDE);
    limits.max_image_height = Some(LARGEST_SIDE);
    reader.limits(limits);
    let picture = reader.decode().ok()?.into_rgba8();
    Some((picture.width(), picture.height(), picture.into_raw()))
}

/// The picture of each of the materials, `None` for those without one that can be read.
pub fn textures(
    materials: &[String],
    source: &dyn AssetSource,
) -> Result<Vec<Option<Texture>>, MapError> {
    let mut shaders = BTreeMap::<String, Script>::new();
    for script in source.shader_scripts()? {
        shader::read(&script, &mut shaders);
    }
    let choices: Vec<Choice> = materials
        .iter()
        .map(|material| {
            shaders.get(material).map_or_else(
                || Choice {
                    images: Vec::from([material.clone()]),
                    paint: Paint::Opaque,
                },
                |script| script.choice(material),
            )
        })
        .collect();
    let wanted: BTreeSet<String> = choices
        .iter()
        .flat_map(|choice| &choice.images)
        .flat_map(|image| candidates(image))
        .collect();
    let files = source.files(&Vec::from_iter(wanted))?;
    Ok(choices
        .into_iter()
        .map(|choice| {
            let (width, height, pixels) = choice
                .images
                .iter()
                .flat_map(|image| candidates(image))
                .find_map(|name| decode(&name, files.get(&name)?))?;
            Some(Texture {
                paint: choice.paint,
                width,
                height,
                pixels,
            })
        })
        .collect())
}

#[cfg(test)]
mod textures_tests {
    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use super::*;

    struct Invented;

    fn picture(color: [u8; 4]) -> Vec<u8> {
        let mut file = Cursor::new(Vec::new());
        image::RgbaImage::from_pixel(2, 2, image::Rgba(color))
            .write_to(&mut file, ImageFormat::Png)
            .expect("encoded");
        file.into_inner()
    }

    impl AssetSource for Invented {
        fn shader_scripts(&self) -> Result<Vec<Vec<u8>>, MapError> {
            let script =
                "textures/test/flame\n{\n{\nmap textures/test/fire.tga\nblendfunc add\n}\n}";
            Ok(Vec::from([script.into()]))
        }

        fn files(&self, names: &[String]) -> Result<BTreeMap<String, Vec<u8>>, MapError> {
            let held = [
                ("textures/test/wall.png", picture([1, 2, 3, 255])),
                // The script names a `.tga`, the file is a `.png`.
                ("textures/test/fire.png", picture([9, 9, 9, 255])),
                ("textures/test/broken.jpg", Vec::from(*b"no picture")),
            ];
            Ok(held
                .into_iter()
                .filter(|(name, _)| names.iter().any(|wanted| wanted == name))
                .map(|(name, content)| (name.into(), content))
                .collect())
        }
    }

    #[test]
    fn materials_get_their_pictures() {
        let materials =
            ["wall", "flame", "broken", "missing"].map(|name| format!("textures/test/{name}"));

        let found = textures(&materials, &Invented).expect("read");

        let seen: Vec<_> = found
            .iter()
            .map(|texture| {
                texture
                    .as_ref()
                    .map(|texture| (texture.paint, texture.width, texture.pixels[0]))
            })
            .collect();
        assert_eq!(
            seen,
            [
                Some((Paint::Opaque, 2, 1)),
                Some((Paint::Additive, 2, 9)),
                None,
                None
            ]
        );
    }

    #[rstest]
    #[case("../secret")]
    #[case("/etc/passwd")]
    #[case("textures//a")]
    #[case("c:/a")]
    fn names_that_leave_their_directory_are_never_asked_for(#[case] image: &str) {
        assert_eq!(candidates(image).next(), None);
    }
}

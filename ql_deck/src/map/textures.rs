//! The pictures of the materials of a map.

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use std::io::Cursor;

use image::{ImageFormat, ImageReader, Limits};

use crate::map::material::{Look, Sky};
use crate::map::shader::{self, Choice, Script};
use crate::map::source::MapError;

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
    /// It darkens what is behind by its colour, like a stain.
    Filter,
    /// It darkens what is behind where it is bright, like a mark drawn white on black.
    InvertedFilter,
}

/// One picture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    /// The width in pixels.
    pub width: u32,
    /// The height in pixels.
    pub height: u32,
    /// Four bytes for red, green, blue and opacity of every pixel, row by row.
    pub pixels: Vec<u8>,
}

/// A material with its pictures.
#[derive(Debug, Clone, PartialEq)]
pub struct Texture {
    /// The pictures of the material, each once.
    pub pictures: Vec<Frame>,
    /// The one of [`Texture::pictures`] that stands for the material where only one is shown.
    pub shown: Option<usize>,
    /// How [`Texture::picture`] covers a surface.
    pub paint: Paint,
    /// How the map draws it; its stages name their pictures by their place in
    /// [`Texture::pictures`].
    pub look: Look<usize>,
}

impl Texture {
    /// The picture that stands for the material.
    pub fn picture(&self) -> Option<&Frame> {
        self.pictures.get(self.shown?)
    }
}

/// The pictures of one material while they are found.
struct Pool<'a> {
    files: &'a BTreeMap<String, Vec<u8>>,
    decoded: &'a mut BTreeMap<String, Option<Frame>>,
    pictures: Vec<Frame>,
    places: BTreeMap<String, usize>,
}

impl Pool<'_> {
    /// The place of a picture in the pool, `None` if it cannot be read.
    fn place(&mut self, image: &str) -> Option<usize> {
        if let Some(&place) = self.places.get(image) {
            return Some(place);
        }
        let files = self.files;
        let frame = self
            .decoded
            .entry(image.into())
            .or_insert_with(|| first_readable(&[image.into()], files))
            .clone()?;
        self.pictures.push(frame);
        let place = self.pictures.len() - 1;
        self.places.insert(image.into(), place);
        Some(place)
    }

    /// The stages with the pictures that can be read; a stage without any is left out.
    fn look(&mut self, look: Look<String>) -> Look<usize> {
        let Look {
            stages,
            cull,
            sort,
            pulled_forward,
            implicit,
            sky,
            deforms,
        } = look;
        let sky = sky.map(|sky| Sky {
            sides: sky.sides.map(|side| self.place(side.as_deref()?)),
            cloud_height: sky.cloud_height,
        });
        let stages = stages
            .into_iter()
            .filter_map(|stage| {
                let named = !stage.frames.is_empty();
                let frames: Vec<usize> = stage
                    .frames
                    .iter()
                    .filter_map(|image| self.place(image))
                    .collect();
                (!named || !frames.is_empty()).then(|| stage.with_frames(frames))
            })
            .collect();
        Look {
            stages,
            cull,
            sort,
            pulled_forward,
            implicit,
            sky,
            deforms,
        }
    }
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

fn decode(name: &str, content: &[u8]) -> Option<Frame> {
    let format = ImageFormat::from_path(name).ok()?;
    let mut reader = ImageReader::with_format(Cursor::new(content), format);
    let mut limits = Limits::default();
    limits.max_image_width = Some(LARGEST_SIDE);
    limits.max_image_height = Some(LARGEST_SIDE);
    reader.limits(limits);
    let picture = reader.decode().ok()?.into_rgba8();
    Some(Frame {
        width: picture.width(),
        height: picture.height(),
        pixels: picture.into_raw(),
    })
}

/// The first picture of `images` that can be read.
fn first_readable(images: &[String], files: &BTreeMap<String, Vec<u8>>) -> Option<Frame> {
    images
        .iter()
        .flat_map(|image| candidates(image))
        .find_map(|name| decode(&name, files.get(&name)?))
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
    let found: Vec<(Choice, Option<Look<String>>)> = materials
        .iter()
        .map(|material| {
            shaders.get(material).map_or_else(
                || (Choice::plain(material), None),
                |script| (script.choice(material), Some(script.look())),
            )
        })
        .collect();
    let wanted: BTreeSet<String> = found
        .iter()
        .flat_map(|(choice, look)| {
            let staged = look
                .iter()
                .flat_map(|look| &look.stages)
                .flat_map(|stage| &stage.frames);
            let sky = look
                .iter()
                .flat_map(|look| &look.sky)
                .flat_map(|sky| sky.sides.iter().flatten());
            choice.images.iter().chain(staged).chain(sky)
        })
        .flat_map(|image| candidates(image))
        .collect();
    let files = source.files(&Vec::from_iter(wanted))?;
    let mut decoded = BTreeMap::new();
    Ok(found
        .into_iter()
        .map(|(choice, look)| {
            let mut pool = Pool {
                files: &files,
                decoded: &mut decoded,
                pictures: Vec::new(),
                places: BTreeMap::new(),
            };
            let shown = choice.images.iter().find_map(|image| pool.place(image));
            let scripted = look.map(|look| {
                let had_stages = !look.stages.is_empty();
                (pool.look(look), had_stages)
            });
            let look = match scripted {
                // Like the game, which shows nothing for a script without stages, like fog.
                Some((look, false)) => look,
                Some((look, true)) if !look.stages.is_empty() || look.sky.is_some() => look,
                Some((_, true)) | None => Look::implicit(shown?),
            };
            Some(Texture {
                pictures: pool.pictures,
                shown,
                paint: choice.paint,
                look,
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
                let texture = texture.as_ref()?;
                let picture = texture.picture()?;
                Some((texture.paint, picture.width, picture.pixels[0]))
            })
            .collect();
        let looks: Vec<_> = found
            .iter()
            .flatten()
            .map(|texture| (texture.look.implicit, texture.look.stages[0].frames.clone()))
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
        assert_eq!(looks, [(true, Vec::from([0])), (false, Vec::from([0]))]);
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

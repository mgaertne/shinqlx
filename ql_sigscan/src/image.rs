use std::fs;
use std::path::Path;

use anyhow::{Context, Result};
use object::{Object, ObjectSegment, SegmentFlags, elf};

/// A contiguous executable range of the engine with its virtual address.
#[derive(Debug, Clone, Eq, PartialEq)]
pub(crate) struct Region {
    pub(crate) base: u64,
    pub(crate) bytes: Vec<u8>,
}

pub(crate) fn parse<'data>(data: &'data [u8], path: &Path) -> Result<object::File<'data>> {
    object::File::parse(data)
        .with_context(|| format!("{} is not a supported ELF file", path.display()))
}

/// The file-backed bytes of the readable segments, optionally only executable or only non-executable ones.
pub(crate) fn segment_regions(
    file: &object::File<'_>,
    executable: Option<bool>,
) -> object::Result<Vec<Region>> {
    file.segments()
        .filter(|segment| {
            matches!(
                segment.flags(),
                SegmentFlags::Elf { p_flags, .. }
                    if p_flags.0 & elf::PF_R.0 != 0
                        && executable.is_none_or(|executable| (p_flags.0 & elf::PF_X.0 != 0) == executable)
            )
        })
        .map(|segment| {
            Ok(Region {
                base: segment.address(),
                bytes: segment.data()?.to_vec(),
            })
        })
        .collect()
}

/// The executable segments of an ELF file, addressed by virtual address.
#[derive(Debug, Clone, Eq, PartialEq)]
pub(crate) struct Image {
    pub(crate) bitness: u32,
    pub(crate) regions: Vec<Region>,
}

impl Image {
    pub(crate) fn load(path: &Path) -> Result<Self> {
        let data = fs::read(path).with_context(|| format!("cannot read {}", path.display()))?;
        let file = parse(&data, path)?;
        Self::from_file(&file)
    }

    pub(crate) fn from_file(file: &object::File<'_>) -> Result<Self> {
        Ok(Self {
            bitness: if file.is_64() { 64 } else { 32 },
            regions: segment_regions(file, Some(true))
                .context("cannot read the executable segments")?,
        })
    }

    /// The bytes from `address` to the end of the region containing it.
    pub(crate) fn bytes_at(&self, address: u64) -> Option<&[u8]> {
        bytes_in(&self.regions, address)
    }
}

/// The bytes from `address` to the end of the first of the `regions` containing it.
pub(crate) fn bytes_in(regions: &[Region], address: u64) -> Option<&[u8]> {
    regions.iter().find_map(|region| {
        let offset = address.checked_sub(region.base)?;
        region
            .bytes
            .get(usize::try_from(offset).ok()?..)
            .filter(|bytes| !bytes.is_empty())
    })
}

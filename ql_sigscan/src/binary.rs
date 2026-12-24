use alloc::collections::BTreeMap;
use core::ops::Range;
use std::fs;
use std::path::Path;

use anyhow::{Context, Result};
use gimli::{BaseAddresses, CieOrFde, EhFrame, LittleEndian, UnwindSection};
use object::{Object, ObjectSection, ObjectSymbol, RelocationFlags, RelocationTarget, elf};

use crate::image::{self, Image, Region};

/// An engine or game binary: code, data, the function ranges of the unwind tables, the exported
/// symbols and the relative relocations of its pointer tables.
#[derive(Debug, Clone, Eq, PartialEq)]
pub(crate) struct Binary {
    pub(crate) image: Image,
    pub(crate) data: Vec<Region>,
    pub(crate) functions: Vec<Range<u64>>,
    pub(crate) exports: BTreeMap<String, u64>,
    pub(crate) relative_relocations: BTreeMap<u64, u64>,
}

impl Binary {
    pub(crate) fn load(path: &Path) -> Result<Self> {
        let bytes = fs::read(path).with_context(|| format!("cannot read {}", path.display()))?;
        let file = image::parse(&bytes, path)?;
        Ok(Self {
            image: Image::from_file(&file)?,
            data: image::segment_regions(&file, None).context("cannot read the data segments")?,
            functions: functions_of(&file)?,
            exports: exports_of(&file),
            relative_relocations: relative_relocations_of(&file),
        })
    }

    #[cfg(test)]
    pub(crate) fn new(image: Image, data: Vec<Region>, functions: Vec<Range<u64>>) -> Self {
        Self {
            image,
            data,
            functions,
            exports: BTreeMap::new(),
            relative_relocations: BTreeMap::new(),
        }
    }

    /// The function range containing `address`, if the unwind tables know it.
    pub(crate) fn function_at(&self, address: u64) -> Option<&Range<u64>> {
        let index = self
            .functions
            .partition_point(|function| function.start <= address)
            .checked_sub(1)?;
        Some(&self.functions[index]).filter(|function| function.contains(&address))
    }

    /// The pointer stored at `address`: the target of a relative relocation, else the file bytes.
    pub(crate) fn pointer_at(&self, address: u64) -> Option<u64> {
        if let Some(target) = self.relative_relocations.get(&address) {
            return Some(*target);
        }
        let width = usize::try_from(self.image.bitness / 8).ok()?;
        let bytes = image::bytes_in(&self.data, address)?.get(..width)?;
        let mut value = [0u8; 8];
        value[..width].copy_from_slice(bytes);
        Some(u64::from_le_bytes(value)).filter(|pointer| *pointer != 0)
    }
}

fn exports_of(file: &object::File<'_>) -> BTreeMap<String, u64> {
    file.dynamic_symbols()
        .filter(|symbol| symbol.is_definition())
        .filter_map(|symbol| Some((symbol.name().ok()?.to_owned(), symbol.address())))
        .collect()
}

fn relative_relocations_of(file: &object::File<'_>) -> BTreeMap<u64, u64> {
    file.dynamic_relocations()
        .into_iter()
        .flatten()
        .filter(|(_, relocation)| {
            matches!(
                relocation.flags(),
                RelocationFlags::Elf { r_type } if r_type == elf::R_X86_64_RELATIVE
            ) && matches!(relocation.target(), RelocationTarget::Absolute)
        })
        .map(|(offset, relocation)| (offset, relocation.addend().cast_unsigned()))
        .collect()
}

fn functions_of(file: &object::File<'_>) -> Result<Vec<Range<u64>>> {
    let Some(section) = file.section_by_name(".eh_frame") else {
        return Ok(Vec::new());
    };
    let data = section.data().context("cannot read .eh_frame")?;
    let eh_frame = EhFrame::new(data, LittleEndian);
    let bases = BaseAddresses::default().set_eh_frame(section.address());
    let mut entries = eh_frame.entries(&bases);
    let mut functions = Vec::new();
    while let Some(entry) = entries.next().context("cannot parse .eh_frame")? {
        if let CieOrFde::Fde(partial) = entry {
            let fde = partial
                .parse(UnwindSection::cie_from_offset)
                .context("cannot parse an .eh_frame entry")?;
            functions.push(fde.initial_address()..fde.initial_address() + fde.len());
        }
    }
    functions.sort_by_key(|function| function.start);
    Ok(functions)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn binary(functions: Vec<Range<u64>>) -> Binary {
        Binary::new(
            Image {
                bitness: 64,
                regions: Vec::new(),
            },
            vec![Region {
                base: 0x2000,
                bytes: [0x34, 0x12, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0].to_vec(),
            }],
            functions,
        )
    }

    #[test]
    fn function_at_finds_the_containing_range() {
        let binary = binary(vec![0x10..0x20, 0x20..0x40]);

        assert_eq!(binary.function_at(0x10), Some(&(0x10..0x20)));
        assert_eq!(binary.function_at(0x2f), Some(&(0x20..0x40)));
    }

    #[test]
    fn function_at_is_none_in_gaps_and_outside() {
        let binary = binary(vec![0x10..0x20, 0x30..0x40]);

        assert_eq!(binary.function_at(0x25), None);
        assert_eq!(binary.function_at(0x05), None);
        assert_eq!(binary.function_at(0x40), None);
    }

    #[test]
    fn pointer_at_prefers_a_relocation_over_the_file_bytes() {
        let mut binary = binary(Vec::new());
        binary.relative_relocations.insert(0x2000, 0x9999);

        assert_eq!(binary.pointer_at(0x2000), Some(0x9999));
    }

    #[test]
    fn pointer_at_reads_unrelocated_pointers_and_skips_null() {
        let binary = binary(Vec::new());

        assert_eq!(binary.pointer_at(0x2000), Some(0x1234));
        assert_eq!(binary.pointer_at(0x2008), None);
        assert_eq!(binary.pointer_at(0x3000), None);
    }
}

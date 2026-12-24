use alloc::collections::BTreeMap;

use iced_x86::{Decoder, DecoderOptions, Instruction, OpKind};

use crate::binary::Binary;
use crate::image::Region;

/// Which occurrences of a text in the data count as the string.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Occurrence {
    /// Only a whole C string, which ends with the terminator right after the text.
    Whole,
    /// Any place where the text appears.
    Substring,
}

impl From<bool> for Occurrence {
    fn from(substring: bool) -> Self {
        if substring {
            Self::Substring
        } else {
            Self::Whole
        }
    }
}

/// The addresses of the C strings equal to `needle`, or of every `occurrence` of it.
pub(crate) fn find_strings(binary: &Binary, needle: &[u8], occurrence: Occurrence) -> Vec<u64> {
    if needle.is_empty() {
        return Vec::new();
    }
    binary
        .data
        .iter()
        .flat_map(|region| {
            region
                .bytes
                .windows(needle.len() + usize::from(occurrence == Occurrence::Whole))
                .enumerate()
                .filter(|(_, window)| {
                    window.starts_with(needle)
                        && (occurrence == Occurrence::Substring || window[needle.len()] == 0)
                })
                .map(|(offset, _)| region.base + offset as u64)
        })
        .collect()
}

/// The addresses of instructions that load one of the `targets`, as `rip`-relative or absolute
/// address, grouped by the function they are in.
pub(crate) fn code_references(binary: &Binary, targets: &[u64]) -> BTreeMap<Option<u64>, Vec<u64>> {
    let mut grouped: BTreeMap<Option<u64>, Vec<u64>> = BTreeMap::new();
    binary
        .image
        .regions
        .iter()
        .flat_map(|region| sweep(region, binary.image.bitness, targets))
        .for_each(|site| {
            let function = binary.function_at(site).map(|function| function.start);
            grouped.entry(function).or_default().push(site);
        });
    grouped
}

/// The addresses in the data segments that hold one of the `targets` as a pointer.
pub(crate) fn data_references(binary: &Binary, targets: &[u64]) -> Vec<u64> {
    let width = usize::try_from(binary.image.bitness / 8).unwrap_or(8);
    binary
        .data
        .iter()
        .flat_map(|region| {
            region
                .bytes
                .chunks_exact(width)
                .enumerate()
                .filter(|(_, chunk)| {
                    let mut value = [0u8; 8];
                    value[..width].copy_from_slice(chunk);
                    targets.contains(&u64::from_le_bytes(value))
                })
                .map(|(index, _)| region.base + (index * width) as u64)
        })
        .collect()
}

fn sweep<'a>(
    region: &'a Region,
    bitness: u32,
    targets: &'a [u64],
) -> impl Iterator<Item = u64> + 'a {
    let mut decoder = Decoder::with_ip(bitness, &region.bytes, region.base, DecoderOptions::NONE);
    core::iter::from_fn(move || {
        while decoder.can_decode() {
            let instruction = decoder.decode();
            if !instruction.is_invalid() && addresses(&instruction).any(|a| targets.contains(&a)) {
                return Some(instruction.ip());
            }
        }
        None
    })
}

fn addresses(instruction: &Instruction) -> impl Iterator<Item = u64> + '_ {
    let rip_relative = instruction
        .is_ip_rel_memory_operand()
        .then(|| instruction.ip_rel_memory_address());
    let operands =
        (0..instruction.op_count()).filter_map(|operand| match instruction.op_kind(operand) {
            OpKind::Immediate32 | OpKind::Immediate32to64 | OpKind::Immediate64 => {
                Some(instruction.immediate(operand))
            }
            OpKind::Memory
                if instruction.memory_base() == iced_x86::Register::None
                    && instruction.memory_index() == iced_x86::Register::None =>
            {
                Some(instruction.memory_displacement64())
            }
            _ => None,
        });
    rip_relative.into_iter().chain(operands)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::image::Image;

    const STRING: u64 = 0x50_0000;

    fn binary() -> Binary {
        // lea rdi, [rip+disp] -> STRING; ret; mov edi, STRING; ret; xor eax, eax; ret
        let code = b"\x48\x8d\x3d\xf9\xff\x0f\x00\xc3\xbf\x00\x00\x50\x00\xc3\x31\xc0\xc3".to_vec();
        let mut data = b"hello\0hello world\0".to_vec();
        data.resize(0x20, 0);
        data.extend_from_slice(&STRING.to_le_bytes());
        Binary::new(
            Image {
                bitness: 64,
                regions: vec![Region {
                    base: 0x40_0000,
                    bytes: code,
                }],
            },
            vec![Region {
                base: STRING,
                bytes: data,
            }],
            vec![0x40_0000..0x40_0008, 0x40_0008..0x40_000e],
        )
    }

    #[test]
    fn find_strings_requires_the_terminator_by_default() {
        assert_eq!(
            find_strings(&binary(), b"hello", Occurrence::Whole),
            vec![STRING]
        );
    }

    #[test]
    fn find_strings_with_substring_matches_every_occurrence() {
        assert_eq!(
            find_strings(&binary(), b"hello", Occurrence::Substring),
            vec![STRING, STRING + 6]
        );
    }

    #[test]
    fn find_strings_of_an_empty_needle_finds_nothing() {
        assert!(find_strings(&binary(), b"", Occurrence::Whole).is_empty());
    }

    #[test]
    fn code_references_are_grouped_by_function() {
        let references = code_references(&binary(), &[STRING]);

        assert_eq!(
            references,
            BTreeMap::from([
                (Some(0x40_0000), vec![0x40_0000]),
                (Some(0x40_0008), vec![0x40_0008]),
            ])
        );
    }

    #[test]
    fn references_outside_known_functions_are_grouped_under_none() {
        let mut binary = binary();
        binary.functions.clear();

        assert_eq!(
            code_references(&binary, &[STRING])
                .keys()
                .collect::<Vec<_>>(),
            vec![&None]
        );
    }

    #[test]
    fn data_references_find_aligned_pointers() {
        assert_eq!(data_references(&binary(), &[STRING]), vec![STRING + 0x20]);
    }
}

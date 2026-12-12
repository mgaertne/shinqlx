use core::ops::Range;

use derive_more::{Display, Error};
use iced_x86::{ConstantOffsets, Decoder, DecoderOptions, Instruction, Mnemonic};

use crate::{
    image::Image,
    signature::{EXACT, Signature, WILDCARD},
};

/// Length limits of a generated signature in bytes; it always ends at an instruction boundary.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub(crate) struct Options {
    pub(crate) min_len: usize,
    pub(crate) max_len: usize,
    pub(crate) min_exact: usize,
}

#[derive(Debug, Clone, Eq, PartialEq, Display, Error)]
pub(crate) enum GenerateError {
    #[display("address {_0:#x} is not in an executable segment")]
    Unmapped(#[error(not(source))] u64),
    #[display("no valid instruction at {_0:#x}")]
    InvalidInstruction(#[error(not(source))] u64),
    #[display(
        "no unique signature within {length} bytes, {} candidates remain: {}",
        candidates.len(),
        candidates.iter().take(5).map(|address| format!("{address:#x}")).collect::<Vec<_>>().join(", ")
    )]
    NotUnique { length: usize, candidates: Vec<u64> },
}

/// Grows a signature instruction by instruction from `address` until it matches exactly once.
///
/// Displacements, immediates and relative branch targets are wildcards, because they change
/// when the engine is relinked.
pub(crate) fn generate(
    image: &Image,
    address: u64,
    options: Options,
) -> Result<Signature, GenerateError> {
    let code = image
        .bytes_at(address)
        .ok_or(GenerateError::Unmapped(address))?;
    let mut decoder = Decoder::with_ip(image.bitness, code, address, DecoderOptions::NONE);
    let mut signature = Signature::default();
    let mut candidates: Vec<u64> = Vec::new();

    while decoder.can_decode() {
        let start = decoder.position();
        let instruction = decoder.decode();
        if instruction.is_invalid() {
            return Err(GenerateError::InvalidInstruction(instruction.ip()));
        }
        if !signature.pattern.is_empty()
            && signature.pattern.len() + instruction.len() > options.max_len
        {
            break;
        }
        let wildcards = wildcard_ranges(&decoder.get_constant_offsets(&instruction));
        append(
            &mut signature,
            &code[start..start + instruction.len()],
            &wildcards,
        );

        candidates = narrow(image, &signature, candidates);
        if candidates.len() == 1
            && signature.pattern.len() >= options.min_len
            && signature.exact_len() >= options.min_exact
        {
            return Ok(signature);
        }
        if ends_function(&instruction) {
            break;
        }
    }

    if candidates.len() == 1 {
        return Ok(signature);
    }
    Err(GenerateError::NotUnique {
        length: signature.pattern.len(),
        candidates,
    })
}

fn narrow(image: &Image, signature: &Signature, candidates: Vec<u64>) -> Vec<u64> {
    if candidates.is_empty() {
        return signature.find_all(image);
    }
    candidates
        .into_iter()
        .filter(|address| {
            image
                .bytes_at(*address)
                .is_some_and(|code| signature.matches(code))
        })
        .collect()
}

fn append(signature: &mut Signature, bytes: &[u8], wildcards: &[Range<usize>]) {
    for (index, byte) in bytes.iter().enumerate() {
        if wildcards.iter().any(|range| range.contains(&index)) {
            signature.pattern.push(0);
            signature.mask.push(WILDCARD);
        } else {
            signature.pattern.push(*byte);
            signature.mask.push(EXACT);
        }
    }
}

/// The kind of constant an instruction carries, which changes when the binary is linked again.
#[derive(Debug, Clone, Copy, Eq, PartialEq, Display)]
pub(crate) enum Field {
    #[display("displacement")]
    Displacement,
    #[display("immediate")]
    Immediate,
}

/// The displacement and the immediates of an instruction with their byte ranges inside of it.
pub(crate) fn constant_fields(offsets: &ConstantOffsets) -> Vec<(Field, Range<usize>)> {
    let mut fields = Vec::with_capacity(3);
    if offsets.has_displacement() {
        fields.push((
            Field::Displacement,
            span(offsets.displacement_offset(), offsets.displacement_size()),
        ));
    }
    if offsets.has_immediate() {
        fields.push((
            Field::Immediate,
            span(offsets.immediate_offset(), offsets.immediate_size()),
        ));
    }
    if offsets.has_immediate2() {
        fields.push((
            Field::Immediate,
            span(offsets.immediate_offset2(), offsets.immediate_size2()),
        ));
    }
    fields
}

fn wildcard_ranges(offsets: &ConstantOffsets) -> Vec<Range<usize>> {
    constant_fields(offsets)
        .into_iter()
        .map(|(_, range)| range)
        .collect()
}

fn span(offset: usize, size: usize) -> Range<usize> {
    offset..offset + size
}

fn ends_function(instruction: &Instruction) -> bool {
    matches!(instruction.mnemonic(), Mnemonic::Ret | Mnemonic::Jmp)
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;
    use crate::image::Region;

    const OPTIONS: Options = Options {
        min_len: 4,
        min_exact: 0,
        max_len: 32,
    };

    const WHOLE_FUNCTION: Options = Options {
        min_len: 99,
        min_exact: 0,
        max_len: 32,
    };

    fn image_of(bytes: &[u8]) -> Image {
        Image {
            bitness: 64,
            regions: vec![Region {
                base: 0x40_0000,
                bytes: bytes.to_vec(),
            }],
        }
    }

    #[test]
    fn rip_relative_displacement_and_call_target_are_wildcards() {
        // mov eax, [rip+0x1234]; call rel32; ret
        let code = b"\x8b\x05\x34\x12\x00\x00\xe8\x10\x00\x00\x00\xc3";
        let image = image_of(code);

        let signature = generate(&image, 0x40_0000, WHOLE_FUNCTION).expect("unique signature");

        assert_eq!(
            signature.pattern,
            b"\x8b\x05\x00\x00\x00\x00\xe8\x00\x00\x00\x00\xc3"
        );
        assert_eq!(signature.mask, b"XX----X----X");
    }

    #[test]
    fn immediates_and_stack_displacements_are_wildcards() {
        // sub rsp, 0x28; mov [rsp+0x10], rbx; mov eax, 5; ret
        let code = b"\x48\x83\xec\x28\x48\x89\x5c\x24\x10\xb8\x05\x00\x00\x00\xc3";
        let image = image_of(code);

        let signature = generate(&image, 0x40_0000, WHOLE_FUNCTION).expect("unique signature");

        assert_eq!(signature.mask, b"XXX-XXXX-X----X");
    }

    #[test]
    fn stops_at_the_first_unique_length_after_the_minimum() {
        let mut code = b"\x55\x48\x89\xe5\x31\xc0\x5d\xc3".to_vec();
        code.extend_from_slice(b"\x55\x48\x89\xe5\x31\xc9\x5d\xc3");
        let image = image_of(&code);

        let signature = generate(&image, 0x40_0000, OPTIONS).expect("unique signature");

        assert_eq!(signature.pattern, b"\x55\x48\x89\xe5\x31\xc0");
        assert_eq!(signature.find_all(&image), vec![0x40_0000]);
    }

    #[test]
    fn grows_until_enough_bytes_match_exactly() {
        let code = b"\xe8\x01\x00\x00\x00\x90\x90\x90\x90\x90\xc3";
        let image = image_of(code);
        let options = Options {
            min_len: 1,
            max_len: 32,
            min_exact: 5,
        };

        let signature = generate(&image, 0x40_0000, options).expect("unique signature");

        assert_eq!(signature.mask, b"X----XXXX");
    }

    #[test]
    fn identical_functions_are_reported_with_their_candidates() {
        let code = b"\x55\x48\x89\xe5\x5d\xc3\x55\x48\x89\xe5\x5d\xc3";
        let image = image_of(code);

        let error = generate(&image, 0x40_0000, OPTIONS).expect_err("two identical functions");

        assert_eq!(
            error,
            GenerateError::NotUnique {
                length: 6,
                candidates: vec![0x40_0000, 0x40_0006],
            }
        );
    }

    #[rstest]
    #[case(0x10)]
    #[case(0x40_0001)]
    fn addresses_outside_the_image_are_rejected(#[case] address: u64) {
        let image = image_of(b"\xc3");

        assert_eq!(
            generate(&image, address, OPTIONS),
            Err(GenerateError::Unmapped(address))
        );
    }
}

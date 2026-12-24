use derive_more::Display;
use iced_x86::{Decoder, DecoderOptions, Mnemonic};

use crate::generate::{Field, constant_fields};
use crate::image::Image;
use crate::signature::{EXACT, Signature};

/// A displacement or immediate that the signature keeps exact, but `generate` would wildcard.
///
/// Such bytes change when the binary is linked again, so a new engine version can break the
/// signature there. They are hints: a constant that never changes, like a flag, is stable.
#[derive(Debug, Clone, Copy, Eq, PartialEq, Display)]
#[display("exact {field} of {mnemonic:?} at +{offset:#x}, {len} bytes")]
pub(crate) struct Fragile {
    pub(crate) offset: usize,
    pub(crate) len: usize,
    pub(crate) field: Field,
    pub(crate) mnemonic: Mnemonic,
}

/// The exact displacements and immediates of the code at `address` within the signature's length.
///
/// The code is read instruction by instruction and stops at an invalid instruction.
pub(crate) fn fragile_bytes(image: &Image, signature: &Signature, address: u64) -> Vec<Fragile> {
    let Some(code) = image.bytes_at(address) else {
        return Vec::new();
    };
    let mut decoder = Decoder::with_ip(image.bitness, code, address, DecoderOptions::NONE);
    let mut fragile = Vec::new();
    while decoder.can_decode() && decoder.position() < signature.pattern.len() {
        let start = decoder.position();
        let instruction = decoder.decode();
        if instruction.is_invalid() {
            break;
        }
        for (field, range) in constant_fields(&decoder.get_constant_offsets(&instruction)) {
            let (first, end) = (start + range.start, start + range.end);
            let is_exact = (first..end).any(|index| signature.mask.get(index) == Some(&EXACT));
            if is_exact {
                fragile.push(Fragile {
                    offset: first,
                    len: end - first,
                    field,
                    mnemonic: instruction.mnemonic(),
                });
            }
        }
    }
    fragile
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::image::Region;

    fn image_of(bytes: &[u8]) -> Image {
        Image {
            bitness: 64,
            regions: vec![Region {
                base: 0x1000,
                bytes: bytes.to_vec(),
            }],
        }
    }

    fn signature(pattern: &[u8], mask: &[u8]) -> Signature {
        Signature {
            pattern: pattern.to_vec(),
            mask: mask.to_vec(),
        }
    }

    #[test]
    fn an_exact_immediate_is_fragile() {
        // sub rsp, 0x898; ret
        let code = b"\x48\x81\xec\x98\x08\x00\x00\xc3";
        let signature = signature(code, b"XXXXXXXX");

        assert_eq!(
            fragile_bytes(&image_of(code), &signature, 0x1000),
            vec![Fragile {
                offset: 3,
                len: 4,
                field: Field::Immediate,
                mnemonic: Mnemonic::Sub
            }]
        );
    }

    #[test]
    fn an_exact_displacement_is_fragile() {
        // mov eax, [rip+0x1234]; ret
        let code = b"\x8b\x05\x34\x12\x00\x00\xc3";
        let signature = signature(code, b"XXXXXXX");

        let fragile = fragile_bytes(&image_of(code), &signature, 0x1000);

        assert_eq!(fragile.len(), 1);
        assert_eq!(fragile[0].field, Field::Displacement);
        assert_eq!(fragile[0].offset, 2);
    }

    #[test]
    fn wildcarded_constants_are_not_fragile() {
        let code = b"\x48\x81\xec\x98\x08\x00\x00\xc3";
        let signature = signature(code, b"XXX----X");

        assert!(fragile_bytes(&image_of(code), &signature, 0x1000).is_empty());
    }

    #[test]
    fn a_single_exact_byte_of_a_constant_is_enough() {
        let code = b"\x48\x81\xec\x98\x08\x00\x00\xc3";
        let signature = signature(code, b"XXXX---X");

        assert_eq!(fragile_bytes(&image_of(code), &signature, 0x1000).len(), 1);
    }

    #[test]
    fn code_behind_the_signature_is_not_looked_at() {
        // nop; sub rsp, 0x898
        let code = b"\x90\x48\x81\xec\x98\x08\x00\x00";
        let signature = signature(b"\x90", b"X");

        assert!(fragile_bytes(&image_of(code), &signature, 0x1000).is_empty());
    }

    #[test]
    fn an_unmapped_address_has_no_fragile_bytes() {
        let signature = signature(b"\x90", b"X");

        assert!(fragile_bytes(&image_of(b"\x90"), &signature, 0x10).is_empty());
    }
}

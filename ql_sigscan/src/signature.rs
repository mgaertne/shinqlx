use crate::image::Image;

pub(crate) const EXACT: u8 = b'X';
pub(crate) const WILDCARD: u8 = b'-';

/// A byte pattern with a mask of the same length: `X` must match, `-` matches any byte.
#[derive(Debug, Clone, Default, Eq, PartialEq)]
pub(crate) struct Signature {
    pub(crate) pattern: Vec<u8>,
    pub(crate) mask: Vec<u8>,
}

impl Signature {
    pub(crate) fn matches(&self, code: &[u8]) -> bool {
        code.len() >= self.pattern.len()
            && self
                .pattern
                .iter()
                .zip(&self.mask)
                .zip(code)
                .all(|((expected, mask), actual)| *mask != EXACT || expected == actual)
    }

    /// The number of bytes that must match exactly.
    pub(crate) fn exact_len(&self) -> usize {
        self.mask.iter().filter(|mask| **mask == EXACT).count()
    }

    /// The addresses of all matches in the executable regions of the image.
    pub(crate) fn find_all(&self, image: &Image) -> Vec<u64> {
        if self.pattern.is_empty() {
            return Vec::new();
        }
        image
            .regions
            .iter()
            .flat_map(|region| {
                (0..region.bytes.len())
                    .filter(|offset| self.matches(&region.bytes[*offset..]))
                    .map(|offset| region.base + offset as u64)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    fn signature(pattern: &[u8], mask: &[u8]) -> Signature {
        Signature {
            pattern: pattern.to_vec(),
            mask: mask.to_vec(),
        }
    }

    #[rstest]
    #[case(b"\x8b\x05\x00\x00\xc3", b"XX--X", b"\x8b\x05\x12\x34\xc3", true)]
    #[case(b"\x8b\x05\x00\x00\xc3", b"XX--X", b"\x8b\x06\x12\x34\xc3", false)]
    #[case(b"\x8b\x05\x00\x00\xc3", b"XX--X", b"\x8b\x05\x12", false)]
    #[case(b"\x8b\x05\x00\x00\xc3", b"XX--X", b"\x8b\x05\x12\x34\xc3\x90", true)]
    fn matches_respects_the_mask(
        #[case] pattern: &[u8],
        #[case] mask: &[u8],
        #[case] code: &[u8],
        #[case] expected: bool,
    ) {
        assert_eq!(signature(pattern, mask).matches(code), expected);
    }

    #[test]
    fn find_all_reports_every_virtual_address() {
        let image = Image {
            bitness: 64,
            regions: vec![crate::image::Region {
                base: 0x1000,
                bytes: b"\x90\xc3\x90\xc3".to_vec(),
            }],
        };

        assert_eq!(
            signature(b"\x90\xc3", b"XX").find_all(&image),
            vec![0x1000, 0x1002]
        );
    }

    #[test]
    fn find_all_of_an_empty_pattern_finds_nothing() {
        let image = Image {
            bitness: 64,
            regions: vec![crate::image::Region {
                base: 0,
                bytes: vec![0x90],
            }],
        };

        assert!(Signature::default().find_all(&image).is_empty());
    }
}

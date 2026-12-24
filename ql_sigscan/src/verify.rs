use derive_more::Display;

use crate::entry::Entry;
use crate::image::Image;

/// The result of looking a signature up in an engine binary.
#[derive(Debug, Clone, Eq, PartialEq, Display)]
pub(crate) enum Outcome {
    #[display("OK        {name} {found:#x}")]
    Unique { name: String, found: u64 },
    #[display("MOVED     {name} {found:#x} (expected {expected:#x})")]
    Moved {
        name: String,
        found: u64,
        expected: u64,
    },
    #[display("MISSING   {name}")]
    Missing { name: String },
    #[display(
        "AMBIGUOUS {name} {} matches: {}",
        matches.len(),
        matches.iter().take(5).map(|address| format!("{address:#x}")).collect::<Vec<_>>().join(", ")
    )]
    Ambiguous { name: String, matches: Vec<u64> },
}

impl Outcome {
    /// The address of the one function found, if there is exactly one.
    pub(crate) fn address(&self) -> Option<u64> {
        match self {
            Self::Unique { found, .. } | Self::Moved { found, .. } => Some(*found),
            Self::Missing { .. } | Self::Ambiguous { .. } => None,
        }
    }

    /// Whether the signature found exactly one function at the expected place.
    ///
    /// A moved function still counts as ok, as the signature did its job on the new binary.
    pub(crate) fn is_ok(&self) -> bool {
        matches!(self, Self::Unique { .. } | Self::Moved { .. })
    }
}

pub(crate) fn verify(image: &Image, entry: &Entry) -> Outcome {
    let name = entry.name.clone();
    let matches = entry.signature.find_all(image);
    match matches.as_slice() {
        [] => Outcome::Missing { name },
        [found] => match entry.address {
            Some(expected) if expected != *found => Outcome::Moved {
                name,
                found: *found,
                expected,
            },
            _ => Outcome::Unique {
                name,
                found: *found,
            },
        },
        _ => Outcome::Ambiguous { name, matches },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::image::Region;
    use crate::signature::Signature;

    fn image() -> Image {
        Image {
            bitness: 64,
            regions: vec![Region {
                base: 0x1000,
                bytes: b"\x90\xc3\x55\xc3\x55\xc3".to_vec(),
            }],
        }
    }

    fn entry(pattern: &[u8], address: Option<u64>) -> Entry {
        Entry {
            name: "F".to_owned(),
            signature: Signature {
                pattern: pattern.to_vec(),
                mask: vec![b'X'; pattern.len()],
            },
            address,
        }
    }

    #[test]
    fn a_single_match_at_the_expected_address_is_unique() {
        assert_eq!(
            verify(&image(), &entry(b"\x90\xc3", Some(0x1000))),
            Outcome::Unique {
                name: "F".to_owned(),
                found: 0x1000
            }
        );
    }

    #[test]
    fn a_single_match_elsewhere_is_reported_as_moved_but_ok() {
        let outcome = verify(&image(), &entry(b"\x90\xc3", Some(0x2000)));

        assert!(matches!(
            outcome,
            Outcome::Moved {
                found: 0x1000,
                expected: 0x2000,
                ..
            }
        ));
        assert!(outcome.is_ok());
    }

    #[test]
    fn no_match_is_missing() {
        let outcome = verify(&image(), &entry(b"\xcc", None));

        assert_eq!(
            outcome,
            Outcome::Missing {
                name: "F".to_owned()
            }
        );
        assert!(!outcome.is_ok());
    }

    #[test]
    fn several_matches_are_ambiguous() {
        let outcome = verify(&image(), &entry(b"\x55\xc3", None));

        assert_eq!(
            outcome,
            Outcome::Ambiguous {
                name: "F".to_owned(),
                matches: vec![0x1002, 0x1004]
            }
        );
        assert!(!outcome.is_ok());
    }
}

use core::str::FromStr;

use anyhow::{Context, Result, bail};

use crate::signature::Signature;

/// A named signature as written by `generate` and read by `verify`.
///
/// The text form is `Name b"\x41\x54" b"XX" @0x401000`; the address is optional.
#[derive(Debug, Clone, Eq, PartialEq)]
pub(crate) struct Entry {
    pub(crate) name: String,
    pub(crate) signature: Signature,
    pub(crate) address: Option<u64>,
}

impl core::fmt::Display for Entry {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(formatter, "{} b\"", self.name)?;
        self.signature
            .pattern
            .iter()
            .try_for_each(|byte| write!(formatter, "\\x{byte:02x}"))?;
        write!(formatter, "\" b\"")?;
        self.signature
            .mask
            .iter()
            .try_for_each(|byte| write!(formatter, "{}", char::from(*byte)))?;
        write!(formatter, "\"")?;
        if let Some(address) = self.address {
            write!(formatter, " @{address:#x}")?;
        }
        Ok(())
    }
}

impl FromStr for Entry {
    type Err = anyhow::Error;

    fn from_str(line: &str) -> Result<Self> {
        let mut parts = line.split_whitespace();
        let name = parts.next().context("missing name")?.to_owned();
        let pattern = parse_pattern(parts.next().context("missing pattern")?)?;
        let mask = parse_mask(parts.next().context("missing mask")?)?;
        if pattern.len() != mask.len() {
            bail!(
                "pattern has {} bytes, but the mask {}",
                pattern.len(),
                mask.len()
            );
        }
        let address = parts.next().map(parse_marked_address).transpose()?;
        if let Some(rest) = parts.next() {
            bail!("unexpected {rest:?}");
        }
        Ok(Self {
            name,
            signature: Signature { pattern, mask },
            address,
        })
    }
}

/// Parses the entries of a signature file; empty lines and lines starting with `#` are skipped.
pub(crate) fn parse_entries(text: &str) -> Result<Vec<Entry>> {
    text.lines()
        .enumerate()
        .filter(|(_, line)| !line.trim().is_empty() && !line.trim_start().starts_with('#'))
        .map(|(index, line)| {
            line.parse::<Entry>()
                .with_context(|| format!("line {}", index + 1))
        })
        .collect()
}

pub(crate) fn parse_address(text: &str) -> Result<u64> {
    let hex = text
        .strip_prefix("0x")
        .or_else(|| text.strip_prefix("0X"))
        .with_context(|| format!("address {text:?} needs a 0x prefix"))?;
    u64::from_str_radix(hex, 16).with_context(|| format!("invalid address {text:?}"))
}

fn parse_marked_address(text: &str) -> Result<u64> {
    parse_address(
        text.strip_prefix('@')
            .with_context(|| format!("address {text:?} needs an @ prefix"))?,
    )
}

fn literal(text: &str) -> Result<&str> {
    text.strip_prefix("b\"")
        .and_then(|rest| rest.strip_suffix('"'))
        .with_context(|| format!("{text:?} is not a b\"...\" literal"))
}

fn parse_pattern(text: &str) -> Result<Vec<u8>> {
    let body = literal(text)?;
    if !body.len().is_multiple_of(4) {
        bail!("pattern {text:?} is not a sequence of \\xNN escapes");
    }
    body.as_bytes()
        .chunks(4)
        .map(|escape| {
            let digits = escape
                .strip_prefix(b"\\x")
                .and_then(|digits| core::str::from_utf8(digits).ok())
                .with_context(|| format!("invalid escape in {text:?}"))?;
            u8::from_str_radix(digits, 16).with_context(|| format!("invalid escape in {text:?}"))
        })
        .collect()
}

fn parse_mask(text: &str) -> Result<Vec<u8>> {
    let body = literal(text)?;
    if body
        .bytes()
        .any(|byte| byte != crate::signature::EXACT && byte != crate::signature::WILDCARD)
    {
        bail!("mask {text:?} may only contain X and -");
    }
    Ok(body.as_bytes().to_vec())
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    fn entry() -> Entry {
        Entry {
            name: "Cmd_Argc".to_owned(),
            signature: Signature {
                pattern: b"\x8b\x05\x00\x00\x00\x00\xc3".to_vec(),
                mask: b"XX----X".to_vec(),
            },
            address: Some(0x40_1000),
        }
    }

    #[test]
    fn display_and_parse_round_trip() {
        let text = entry().to_string();

        assert_eq!(
            text,
            r#"Cmd_Argc b"\x8b\x05\x00\x00\x00\x00\xc3" b"XX----X" @0x401000"#
        );
        assert_eq!(text.parse::<Entry>().expect("round trip"), entry());
    }

    #[test]
    fn address_is_optional() {
        let parsed: Entry = r#"A b"\x90" b"X""#.parse().expect("entry without address");

        assert_eq!(parsed.address, None);
    }

    #[rstest]
    #[case(r#"A b"\x90" b"XX""#)]
    #[case(r#"A b"\x9" b"X""#)]
    #[case(r#"A b"\x90" b"Y""#)]
    #[case(r#"A "\x90" b"X""#)]
    #[case(r#"A b"\x90""#)]
    #[case(r#"A b"\x90" b"X" 0x10"#)]
    #[case(r#"A b"\x90" b"X" @0x10 extra"#)]
    fn malformed_lines_are_rejected(#[case] line: &str) {
        assert!(line.parse::<Entry>().is_err());
    }

    #[test]
    fn comments_and_blank_lines_are_skipped() {
        let entries = parse_entries("# header\n\nA b\"\\x90\" b\"X\"\n").expect("valid file");

        assert_eq!(entries.len(), 1);
    }

    #[test]
    fn errors_name_the_line() {
        let error = parse_entries("A b\"\\x90\" b\"X\"\nbroken\n").expect_err("invalid line 2");

        assert!(format!("{error:#}").contains("line 2"));
    }
}

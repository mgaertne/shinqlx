use derive_more::{Display, Error};
use iced_x86::{Decoder, DecoderOptions, Mnemonic};

use crate::binary::Binary;

pub(crate) const ENTRY_EXPORT: &str = "dllEntry";

#[derive(Debug, Clone, Copy, Eq, PartialEq, Display, Error)]
pub(crate) enum TableError {
    #[display("the binary does not export {ENTRY_EXPORT}, pass --entry")]
    NoEntry,
    #[display("no code at {_0:#x}")]
    Unmapped(#[error(not(source))] u64),
    #[display("the code at {_0:#x} does not start with a rip-relative lea")]
    NoLoad(#[error(not(source))] u64),
}

/// The call table a game module hands to the engine in its entry function.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub(crate) struct Table {
    pub(crate) address: u64,
    /// The offset of the `lea` displacement in the entry function.
    pub(crate) displacement_offset: usize,
}

/// A slot of the call table with the function it points to.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub(crate) struct Slot {
    pub(crate) offset: u64,
    pub(crate) target: u64,
}

pub(crate) fn entry_of(binary: &Binary) -> Result<u64, TableError> {
    binary
        .exports
        .get(ENTRY_EXPORT)
        .copied()
        .ok_or(TableError::NoEntry)
}

/// Reads the table address from the `lea rax, [rip+table]` at the start of the entry function.
pub(crate) fn locate(binary: &Binary, entry: u64) -> Result<Table, TableError> {
    let code = binary
        .image
        .bytes_at(entry)
        .ok_or(TableError::Unmapped(entry))?;
    let mut decoder = Decoder::with_ip(binary.image.bitness, code, entry, DecoderOptions::NONE);
    let instruction = decoder.decode();
    if instruction.mnemonic() != Mnemonic::Lea || !instruction.is_ip_rel_memory_operand() {
        return Err(TableError::NoLoad(entry));
    }
    Ok(Table {
        address: instruction.ip_rel_memory_address(),
        displacement_offset: decoder
            .get_constant_offsets(&instruction)
            .displacement_offset(),
    })
}

/// The slots from the start of the table up to the first without a pointer, at most `limit`.
pub(crate) fn slots(binary: &Binary, table: Table, limit: usize) -> Vec<Slot> {
    let width = u64::from(binary.image.bitness / 8);
    (0..limit as u64)
        .map_while(|index| {
            let offset = index * width;
            binary
                .pointer_at(table.address + offset)
                .map(|target| Slot { offset, target })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::image::{Image, Region};

    const ENTRY: u64 = 0x1000;
    const TABLE: u64 = 0x2000;

    fn binary(code: &[u8]) -> Binary {
        let mut binary = Binary::new(
            Image {
                bitness: 64,
                regions: vec![Region {
                    base: ENTRY,
                    bytes: code.to_vec(),
                }],
            },
            vec![Region {
                base: TABLE,
                bytes: vec![0; 0x40],
            }],
            Vec::new(),
        );
        binary.exports.insert(ENTRY_EXPORT.to_owned(), ENTRY);
        binary
    }

    fn dll_entry() -> Vec<u8> {
        // lea rax, [rip+0xff9]; mov [rdi], rax; ret
        b"\x48\x8d\x05\xf9\x0f\x00\x00\x48\x89\x07\xc3".to_vec()
    }

    #[test]
    fn entry_of_uses_the_export() {
        assert_eq!(entry_of(&binary(&dll_entry())), Ok(ENTRY));
    }

    #[test]
    fn entry_of_fails_without_the_export() {
        let mut binary = binary(&dll_entry());
        binary.exports.clear();

        assert_eq!(entry_of(&binary), Err(TableError::NoEntry));
    }

    #[test]
    fn locate_reads_the_lea_target_and_displacement_offset() {
        assert_eq!(
            locate(&binary(&dll_entry()), ENTRY),
            Ok(Table {
                address: TABLE,
                displacement_offset: 3
            })
        );
    }

    #[test]
    fn locate_rejects_other_first_instructions() {
        assert_eq!(
            locate(&binary(b"\x90\xc3"), ENTRY),
            Err(TableError::NoLoad(ENTRY))
        );
        assert_eq!(
            locate(&binary(b"\x90\xc3"), 0x10),
            Err(TableError::Unmapped(0x10))
        );
    }

    #[test]
    fn slots_follow_relocations_up_to_the_first_gap() {
        let mut binary = binary(&dll_entry());
        binary.relative_relocations.insert(TABLE, 0x1100);
        binary.relative_relocations.insert(TABLE + 8, 0x1200);
        binary.relative_relocations.insert(TABLE + 24, 0x1300);
        let table = Table {
            address: TABLE,
            displacement_offset: 3,
        };

        assert_eq!(
            slots(&binary, table, 16),
            vec![
                Slot {
                    offset: 0,
                    target: 0x1100
                },
                Slot {
                    offset: 8,
                    target: 0x1200
                },
            ]
        );
    }

    #[test]
    fn slots_respect_the_limit() {
        let mut binary = binary(&dll_entry());
        (0..4).for_each(|index| {
            binary
                .relative_relocations
                .insert(TABLE + index * 8, 0x1100 + index);
        });
        let table = Table {
            address: TABLE,
            displacement_offset: 3,
        };

        assert_eq!(slots(&binary, table, 3).len(), 3);
    }
}

use alloc::collections::BTreeMap;
use std::collections::HashMap;

use derive_more::{Display, Error};
use iced_x86::{Decoder, DecoderOptions, Instruction, Mnemonic, OpKind, Register};

use crate::binary::Binary;

const ENTRY_SCAN_LIMIT: usize = 32;

#[derive(Debug, Clone, Copy, Eq, PartialEq, Display, Error)]
pub(crate) enum ImportError {
    #[display("no code at {_0:#x}")]
    Unmapped(#[error(not(source))] u64),
    #[display("the entry function at {_0:#x} does not store its second argument in a global")]
    NoGlobal(#[error(not(source))] u64),
}

/// The calls through one slot of the import table, by function; `None` is outside known functions.
pub(crate) type SlotUses = BTreeMap<Option<u64>, Vec<u64>>;

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
enum Tracked {
    Table,
    Slot(u64),
}

/// The global in which the entry function stores the import table of the engine, its second
/// argument.
pub(crate) fn import_global(binary: &Binary, entry: u64) -> Result<u64, ImportError> {
    let code = binary
        .image
        .bytes_at(entry)
        .ok_or(ImportError::Unmapped(entry))?;
    let mut decoder = Decoder::with_ip(binary.image.bitness, code, entry, DecoderOptions::NONE);
    core::iter::from_fn(|| decoder.can_decode().then(|| decoder.decode()))
        .take(ENTRY_SCAN_LIMIT)
        .take_while(|instruction| {
            !instruction.is_invalid() && instruction.mnemonic() != Mnemonic::Ret
        })
        .find(is_store_of_second_argument)
        .map(|instruction| instruction.ip_rel_memory_address())
        .ok_or(ImportError::NoGlobal(entry))
}

fn is_store_of_second_argument(instruction: &Instruction) -> bool {
    instruction.mnemonic() == Mnemonic::Mov
        && instruction.op0_kind() == OpKind::Memory
        && instruction.is_ip_rel_memory_operand()
        && instruction.op1_kind() == OpKind::Register
        && instruction.op1_register().full_register() == Register::RSI
}

/// The calls through slots of the import table `global`, by slot displacement and function.
///
/// It follows `mov reg, [rip+global]`, then `call [reg+slot]` or `mov reg2, [reg+slot]` with
/// `call reg2`, inside one function.
pub(crate) fn slot_uses(binary: &Binary, global: u64) -> BTreeMap<u64, SlotUses> {
    let mut uses: BTreeMap<u64, SlotUses> = BTreeMap::new();
    for region in &binary.image.regions {
        let mut decoder = Decoder::with_ip(
            binary.image.bitness,
            &region.bytes,
            region.base,
            DecoderOptions::NONE,
        );
        let mut tracked: HashMap<Register, Tracked> = HashMap::new();
        let mut current = None;
        while decoder.can_decode() {
            let instruction = decoder.decode();
            if instruction.is_invalid() {
                continue;
            }
            let function = binary
                .function_at(instruction.ip())
                .map(|function| function.start);
            if function != current {
                tracked.clear();
                current = function;
            }
            if let Some(slot) = called_slot(&instruction, &tracked) {
                uses.entry(slot)
                    .or_default()
                    .entry(function)
                    .or_default()
                    .push(instruction.ip());
            }
            track(&mut tracked, &instruction, global);
        }
    }
    uses
}

fn called_slot(instruction: &Instruction, tracked: &HashMap<Register, Tracked>) -> Option<u64> {
    if instruction.mnemonic() != Mnemonic::Call {
        return None;
    }
    match instruction.op0_kind() {
        OpKind::Memory if instruction.memory_index() == Register::None => {
            let base = instruction.memory_base().full_register();
            matches!(tracked.get(&base), Some(Tracked::Table))
                .then(|| instruction.memory_displacement64())
        }
        OpKind::Register => match tracked.get(&instruction.op0_register().full_register()) {
            Some(Tracked::Slot(slot)) => Some(*slot),
            _ => None,
        },
        _ => None,
    }
}

fn track(tracked: &mut HashMap<Register, Tracked>, instruction: &Instruction, global: u64) {
    if instruction.op_count() == 0
        || instruction.op0_kind() != OpKind::Register
        || matches!(
            instruction.mnemonic(),
            Mnemonic::Cmp | Mnemonic::Test | Mnemonic::Push | Mnemonic::Call | Mnemonic::Jmp
        )
    {
        return;
    }
    let destination = instruction.op0_register().full_register();
    let value = (instruction.mnemonic() == Mnemonic::Mov)
        .then(|| loaded_value(tracked, instruction, global))
        .flatten();
    match value {
        Some(value) => tracked.insert(destination, value),
        None => tracked.remove(&destination),
    };
}

fn loaded_value(
    tracked: &HashMap<Register, Tracked>,
    instruction: &Instruction,
    global: u64,
) -> Option<Tracked> {
    match instruction.op1_kind() {
        OpKind::Memory if instruction.is_ip_rel_memory_operand() => {
            (instruction.ip_rel_memory_address() == global).then_some(Tracked::Table)
        }
        OpKind::Memory if instruction.memory_index() == Register::None => {
            let base = instruction.memory_base().full_register();
            matches!(tracked.get(&base), Some(Tracked::Table))
                .then(|| Tracked::Slot(instruction.memory_displacement64()))
        }
        OpKind::Register => tracked
            .get(&instruction.op1_register().full_register())
            .copied(),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::image::{Image, Region};

    const BASE: u64 = 0x1000;
    const GLOBAL: u64 = 0x3000;

    fn rip_relative(next_ip: u64, target: u64) -> [u8; 4] {
        u32::try_from(target.wrapping_sub(next_ip) & 0xffff_ffff)
            .expect("fits into 32 bits")
            .to_le_bytes()
    }

    fn binary() -> Binary {
        // 0x1000: mov [rip+GLOBAL], rsi; ret
        let entry = [
            &b"\x48\x89\x35"[..],
            &rip_relative(BASE + 7, GLOBAL),
            b"\xc3",
        ]
        .concat();
        let mut code = entry;
        // 0x1100: mov r13, [rip+GLOBAL]; call [r13+0x5d0]; ret
        code.resize(0x100, 0xcc);
        code.extend_from_slice(b"\x4c\x8b\x2d");
        code.extend_from_slice(&rip_relative(BASE + 0x107, GLOBAL));
        code.extend_from_slice(b"\x41\xff\x95\xd0\x05\x00\x00\xc3");
        // 0x1200: mov rbx, [rip+GLOBAL]; mov rax, [rbx+0x5c8]; call rax; ret
        code.resize(0x200, 0xcc);
        code.extend_from_slice(b"\x48\x8b\x1d");
        code.extend_from_slice(&rip_relative(BASE + 0x207, GLOBAL));
        code.extend_from_slice(b"\x48\x8b\x83\xc8\x05\x00\x00\xff\xd0\xc3");
        // 0x1300: mov r13, [rip+GLOBAL]; xor r13d, r13d; call [r13+0x5d0]; ret
        code.resize(0x300, 0xcc);
        code.extend_from_slice(b"\x4c\x8b\x2d");
        code.extend_from_slice(&rip_relative(BASE + 0x307, GLOBAL));
        code.extend_from_slice(b"\x45\x31\xed\x41\xff\x95\xd0\x05\x00\x00\xc3");
        Binary::new(
            Image {
                bitness: 64,
                regions: vec![Region {
                    base: BASE,
                    bytes: code,
                }],
            },
            Vec::new(),
            vec![
                BASE..BASE + 0x10,
                BASE + 0x100..BASE + 0x110,
                BASE + 0x200..BASE + 0x210,
                BASE + 0x300..BASE + 0x310,
            ],
        )
    }

    #[test]
    fn import_global_is_the_store_of_the_second_argument() {
        assert_eq!(import_global(&binary(), BASE), Ok(GLOBAL));
    }

    #[test]
    fn import_global_fails_without_such_a_store() {
        assert_eq!(
            import_global(&binary(), BASE + 0x100),
            Err(ImportError::NoGlobal(BASE + 0x100))
        );
        assert_eq!(
            import_global(&binary(), 0x10),
            Err(ImportError::Unmapped(0x10))
        );
    }

    #[test]
    fn slot_uses_follow_direct_and_indirect_calls() {
        let uses = slot_uses(&binary(), GLOBAL);

        assert_eq!(
            uses,
            BTreeMap::from([
                (
                    0x5c8,
                    SlotUses::from([(Some(BASE + 0x200), vec![BASE + 0x20e])])
                ),
                (
                    0x5d0,
                    SlotUses::from([(Some(BASE + 0x100), vec![BASE + 0x107])])
                ),
            ])
        );
    }
}

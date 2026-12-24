//! Generates and verifies byte pattern signatures for functions of the Quake Live engine.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, Result, bail};
use clap::{Args, Parser, Subcommand};

extern crate alloc;

mod binary;
mod call_table;
mod entry;
mod generate;
mod image;
mod import_slots;
mod signature;
mod strict;
mod verify;
mod xref;

use crate::binary::Binary;
use crate::entry::Entry;
use crate::generate::Options;
use crate::image::Image;

#[derive(Debug, Parser)]
#[command(version, about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Generates a unique signature for each function address.
    Generate {
        /// The engine binary, e.g. qzeroded.x64.
        elf: PathBuf,
        /// Functions as NAME=0xADDRESS.
        #[arg(value_parser = parse_target)]
        functions: Vec<(String, u64)>,
        /// A file with `NAME 0xADDRESS` or `#define NAME 0xADDRESS` lines.
        #[arg(long)]
        list: Option<PathBuf>,
        #[command(flatten)]
        lengths: Lengths,
    },
    /// Checks that each signature of a file matches the engine exactly once.
    Verify {
        /// The engine binary, e.g. qzeroded.x64.
        elf: PathBuf,
        /// A file with the output lines of `generate`.
        signatures: PathBuf,
        /// Also list the exact displacements and immediates that `generate` would wildcard, and fail on them.
        #[arg(long)]
        strict: bool,
    },
    /// Lists the functions that reference a string, to find hook targets.
    XrefString {
        /// The engine binary, e.g. qzeroded.x64.
        elf: PathBuf,
        /// The string to look for, as it appears in the engine.
        text: String,
        /// Also match the text inside longer strings.
        #[arg(long)]
        substring: bool,
        /// Generate a signature for each function found.
        #[arg(long)]
        sign: bool,
        #[command(flatten)]
        lengths: Lengths,
    },
    /// Lists the functions in the call table that a game module hands to the engine.
    CallTable {
        /// The game module, e.g. qagamex64.so.
        elf: PathBuf,
        /// The entry function, if the module does not export dllEntry.
        #[arg(long, value_parser = entry::parse_address)]
        entry: Option<u64>,
        /// The most slots to list.
        #[arg(long, default_value_t = 64)]
        slots: usize,
        /// Generate a signature for each function in the table.
        #[arg(long)]
        sign: bool,
        #[command(flatten)]
        lengths: Lengths,
    },
    /// Lists the slots of the engine import table that a game module calls, and from where.
    ImportSlots {
        /// The game module, e.g. qagamex64.so.
        elf: PathBuf,
        /// The entry function, if the module does not export dllEntry.
        #[arg(long, value_parser = entry::parse_address)]
        entry: Option<u64>,
        /// The global holding the import table, instead of finding it in the entry function.
        #[arg(long, value_parser = entry::parse_address)]
        global: Option<u64>,
        /// Show the calling functions of this slot offset; may be repeated.
        #[arg(long = "slot", value_parser = entry::parse_address)]
        slot_filter: Vec<u64>,
    },
}

#[derive(Debug, Clone, Copy, Args)]
struct Lengths {
    /// Shortest signature in bytes.
    #[arg(long, default_value_t = 16)]
    min_len: usize,
    /// Longest signature in bytes.
    #[arg(long, default_value_t = 64)]
    max_len: usize,
    /// Fewest bytes of the signature that must match exactly.
    #[arg(long, default_value_t = 12)]
    min_exact: usize,
}

impl From<Lengths> for Options {
    fn from(lengths: Lengths) -> Self {
        Self {
            min_len: lengths.min_len,
            max_len: lengths.max_len,
            min_exact: lengths.min_exact,
        }
    }
}

fn parse_target(text: &str) -> Result<(String, u64)> {
    let (name, address) = text
        .split_once('=')
        .with_context(|| format!("{text:?} is not NAME=0xADDRESS"))?;
    Ok((name.to_owned(), entry::parse_address(address)?))
}

fn parse_list(text: &str) -> Result<Vec<(String, u64)>> {
    text.lines()
        .map(|line| line.trim().trim_start_matches("#define").trim())
        .filter(|line| !line.is_empty() && !line.starts_with('#') && !line.starts_with("//"))
        .map(|line| {
            let (name, address) = line
                .split_once(char::is_whitespace)
                .with_context(|| format!("{line:?} is not NAME 0xADDRESS"))?;
            Ok((name.to_owned(), entry::parse_address(address.trim())?))
        })
        .collect()
}

fn run_generate(
    elf: &Path,
    mut functions: Vec<(String, u64)>,
    list: Option<&Path>,
    options: Options,
) -> Result<ExitCode> {
    if let Some(list) = list {
        let text =
            fs::read_to_string(list).with_context(|| format!("cannot read {}", list.display()))?;
        functions.extend(parse_list(&text)?);
    }
    if functions.is_empty() {
        bail!("no functions given");
    }
    if options.min_len > options.max_len {
        bail!("--min-len must not exceed --max-len");
    }

    let image = Image::load(elf)?;
    let mut failed = false;
    for (name, address) in functions {
        match generate::generate(&image, address, options) {
            Ok(signature) => println!(
                "{}",
                Entry {
                    name,
                    signature,
                    address: Some(address)
                }
            ),
            Err(error) => {
                eprintln!("{name} @ {address:#x}: {error}");
                failed = true;
            }
        }
    }
    Ok(ExitCode::from(u8::from(failed)))
}

fn run_verify(elf: &Path, signatures: &Path, strict: bool) -> Result<ExitCode> {
    let text = fs::read_to_string(signatures)
        .with_context(|| format!("cannot read {}", signatures.display()))?;
    let entries = entry::parse_entries(&text)?;
    let image = Image::load(elf)?;
    let mut failed = false;
    for entry in &entries {
        let outcome = verify::verify(&image, entry);
        failed |= !outcome.is_ok();
        println!("{outcome}");
        if let (true, Some(address)) = (strict, outcome.address()) {
            let fragile = strict::fragile_bytes(&image, &entry.signature, address);
            failed |= !fragile.is_empty();
            fragile.iter().for_each(|fragile| println!("    {fragile}"));
        }
    }
    Ok(ExitCode::from(u8::from(failed)))
}

fn run_xref_string(
    elf: &Path,
    text: &str,
    substring: bool,
    sign: Option<Options>,
) -> Result<ExitCode> {
    let binary = Binary::load(elf)?;
    let strings = xref::find_strings(&binary, text.as_bytes(), substring.into());
    if strings.is_empty() {
        eprintln!("{text:?} not found in the data segments");
        return Ok(ExitCode::FAILURE);
    }
    for address in &strings {
        println!("string {address:#x}");
    }

    let references = xref::code_references(&binary, &strings);
    for (function, sites) in &references {
        let sites = sites
            .iter()
            .map(|site| format!("{site:#x}"))
            .collect::<Vec<_>>()
            .join(", ");
        match function.and_then(|start| binary.function_at(start)) {
            Some(range) => println!(
                "function {:#x} size {:#x} referenced at {sites}",
                range.start,
                range.end - range.start
            ),
            None => println!("no known function, referenced at {sites}"),
        }
        if let (Some(options), Some(start)) = (sign, function) {
            print_signature(&binary, format!("sub_{start:x}"), *start, options);
        }
    }
    for address in xref::data_references(&binary, &strings) {
        println!("pointer to the string stored at {address:#x}");
    }
    Ok(ExitCode::from(u8::from(references.is_empty())))
}

fn print_signature(binary: &Binary, name: String, address: u64, options: Options) {
    match generate::generate(&binary.image, address, options) {
        Ok(signature) => println!(
            "{}",
            Entry {
                name,
                signature,
                address: Some(address)
            }
        ),
        Err(error) => eprintln!("{name} @ {address:#x}: {error}"),
    }
}

fn describe_function(binary: &Binary, address: u64) -> String {
    binary.function_at(address).map_or_else(
        || "no known function".to_owned(),
        |function| {
            format!(
                "function {:#x} size {:#x}",
                function.start,
                function.end - function.start
            )
        },
    )
}

fn entry_or_export(binary: &Binary, entry: Option<u64>) -> Result<u64> {
    entry.map_or_else(|| Ok(call_table::entry_of(binary)?), Ok)
}

fn run_call_table(
    elf: &Path,
    entry: Option<u64>,
    limit: usize,
    sign: Option<Options>,
) -> Result<ExitCode> {
    let binary = Binary::load(elf)?;
    let entry = entry_or_export(&binary, entry)?;
    let table = call_table::locate(&binary, entry)?;
    println!(
        "entry {entry:#x}, table {:#x} (lea displacement at +{})",
        table.address, table.displacement_offset
    );
    let slots = call_table::slots(&binary, table, limit);
    for slot in &slots {
        println!(
            "+{:#04x} -> {:#x} {}",
            slot.offset,
            slot.target,
            describe_function(&binary, slot.target)
        );
        if let Some(options) = sign {
            print_signature(
                &binary,
                format!("slot_{:x}", slot.offset),
                slot.target,
                options,
            );
        }
    }
    Ok(ExitCode::from(u8::from(slots.is_empty())))
}

fn run_import_slots(
    elf: &Path,
    entry: Option<u64>,
    global: Option<u64>,
    filter: &[u64],
) -> Result<ExitCode> {
    let binary = Binary::load(elf)?;
    let global = match global {
        Some(global) => global,
        None => import_slots::import_global(&binary, entry_or_export(&binary, entry)?)?,
    };
    println!("import table global {global:#x}");
    let uses = import_slots::slot_uses(&binary, global);
    let width = u64::from(binary.image.bitness / 8);
    for (slot, functions) in &uses {
        let calls = functions.values().map(Vec::len).sum::<usize>();
        println!(
            "slot {slot:#x} (index {}): {calls} calls in {} functions",
            slot / width,
            functions.len()
        );
        if filter.contains(slot) {
            for (function, sites) in functions {
                let sites = sites
                    .iter()
                    .map(|site| format!("{site:#x}"))
                    .collect::<Vec<_>>()
                    .join(", ");
                let name = function.map_or_else(
                    || "no known function".to_owned(),
                    |start| describe_function(&binary, start),
                );
                println!("    {name} at {sites}");
            }
        }
    }
    Ok(ExitCode::from(u8::from(uses.is_empty())))
}

fn main() -> Result<ExitCode> {
    match Cli::parse().command {
        Command::Generate {
            elf,
            functions,
            list,
            lengths,
        } => run_generate(&elf, functions, list.as_deref(), lengths.into()),
        Command::Verify {
            elf,
            signatures,
            strict,
        } => run_verify(&elf, &signatures, strict),
        Command::XrefString {
            elf,
            text,
            substring,
            sign,
            lengths,
        } => run_xref_string(&elf, &text, substring, sign.then_some(lengths.into())),
        Command::CallTable {
            elf,
            entry,
            slots,
            sign,
            lengths,
        } => run_call_table(&elf, entry, slots, sign.then_some(lengths.into())),
        Command::ImportSlots {
            elf,
            entry,
            global,
            slot_filter,
        } => run_import_slots(&elf, entry, global, &slot_filter),
    }
}

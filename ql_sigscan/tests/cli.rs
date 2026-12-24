//! Runs the command line tool against its own binary, which is an ELF file with unwind information.
#![cfg(target_os = "linux")]

use std::fs;
use std::path::PathBuf;
use std::process::Command;

const TOOL: &str = env!("CARGO_BIN_EXE_ql_sigscan");
const KNOWN_STRING: &str = "no functions given";

struct Run {
    code: i32,
    stdout: String,
    stderr: String,
}

fn run(args: &[&str]) -> Run {
    let output = Command::new(TOOL)
        .args(args)
        .output()
        .expect("the tool can be started");
    Run {
        code: output.status.code().expect("the tool ends by itself"),
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    }
}

fn scratch(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name)
}

fn a_function_referencing_the_known_string() -> String {
    let run = run(&["xref-string", TOOL, KNOWN_STRING, "--substring"]);
    assert_eq!(run.code, 0, "{}", run.stderr);
    run.stdout
        .lines()
        .find_map(|line| line.strip_prefix("function "))
        .and_then(|rest| rest.split_whitespace().next())
        .expect("the string is referenced from a known function")
        .to_owned()
}

#[test]
fn xref_string_finds_the_function_that_uses_a_string() {
    let run = run(&["xref-string", TOOL, KNOWN_STRING, "--substring"]);

    assert_eq!(run.code, 0, "{}", run.stderr);
    assert!(run.stdout.contains("string 0x"));
    assert!(run.stdout.contains("function 0x"));
}

#[test]
fn xref_string_signs_the_functions_it_found() {
    let run = run(&["xref-string", TOOL, KNOWN_STRING, "--substring", "--sign"]);

    assert_eq!(run.code, 0, "{}", run.stderr);
    assert!(run.stdout.contains("sub_"));
}

#[test]
fn xref_string_fails_for_an_unknown_string() {
    let run = run(&["xref-string", TOOL, "no such text anywhere in here 9f3a"]);

    assert_ne!(run.code, 0);
    assert!(run.stderr.contains("not found"));
}

#[test]
fn a_generated_signature_verifies() {
    let address = a_function_referencing_the_known_string();
    let target = format!("found={address}");

    let generated = run(&["generate", TOOL, &target]);

    assert_eq!(generated.code, 0, "{}", generated.stderr);
    assert!(generated.stdout.starts_with("found b\""));
    let signatures = scratch("generated.sig");
    fs::write(&signatures, &generated.stdout).expect("the scratch directory is writable");
    let verified = run(&["verify", TOOL, signatures.to_str().expect("utf-8 path")]);
    assert_eq!(verified.code, 0, "{}", verified.stdout);
    assert!(verified.stdout.starts_with("OK"));
}

#[test]
fn verify_strict_runs_on_a_found_signature() {
    let address = a_function_referencing_the_known_string();
    let generated = run(&["generate", TOOL, &format!("found={address}")]);
    let signatures = scratch("strict.sig");
    fs::write(&signatures, &generated.stdout).expect("the scratch directory is writable");

    let verified = run(&[
        "verify",
        TOOL,
        signatures.to_str().expect("utf-8 path"),
        "--strict",
    ]);

    assert!(verified.stdout.contains("OK"), "{}", verified.stdout);
}

#[test]
fn verify_reports_a_signature_that_is_nowhere() {
    let signatures = scratch("missing.sig");
    fs::write(
        &signatures,
        "gone b\"\\xde\\xad\\xbe\\xef\\xde\\xad\\xbe\\xef\\xde\\xad\\xbe\\xef\\xde\\xad\\xbe\\xef\" b\"XXXXXXXXXXXXXXXX\"\n",
    )
    .expect("the scratch directory is writable");

    let verified = run(&["verify", TOOL, signatures.to_str().expect("utf-8 path")]);

    assert_eq!(verified.code, 1);
    assert!(verified.stdout.contains("MISSING"));
}

#[test]
fn generate_reads_the_functions_of_a_list() {
    let address = a_function_referencing_the_known_string();
    let list = scratch("functions.txt");
    fs::write(&list, format!("# a comment\n\n#define listed {address}\n"))
        .expect("the scratch directory is writable");

    let run = run(&[
        "generate",
        TOOL,
        "--list",
        list.to_str().expect("utf-8 path"),
    ]);

    assert_eq!(run.code, 0, "{}", run.stderr);
    assert!(run.stdout.starts_with("listed b\""));
}

#[test]
fn generate_reports_an_unmapped_address() {
    let run = run(&["generate", TOOL, "nowhere=0x10"]);

    assert_eq!(run.code, 1);
    assert!(run.stderr.contains("nowhere"));
}

#[test]
fn generate_needs_functions() {
    let run = run(&["generate", TOOL]);

    assert_ne!(run.code, 0);
    assert!(run.stderr.contains("no functions given"));
}

#[test]
fn generate_rejects_inverted_lengths() {
    let run = run(&[
        "generate",
        TOOL,
        "a=0x1000",
        "--min-len",
        "40",
        "--max-len",
        "20",
    ]);

    assert_ne!(run.code, 0);
    assert!(run.stderr.contains("--min-len"));
}

#[test]
fn generate_rejects_a_target_without_an_address() {
    let run = run(&["generate", TOOL, "nameonly"]);

    assert_ne!(run.code, 0);
}

#[test]
fn generate_rejects_a_list_line_without_an_address() {
    let list = scratch("broken.txt");
    fs::write(&list, "lonely\n").expect("the scratch directory is writable");

    let run = run(&[
        "generate",
        TOOL,
        "--list",
        list.to_str().expect("utf-8 path"),
    ]);

    assert_ne!(run.code, 0);
    assert!(run.stderr.contains("NAME 0xADDRESS"));
}

#[test]
fn a_file_that_does_not_exist_is_reported() {
    let run = run(&["generate", "/nonexistent/engine.x64", "a=0x1000"]);

    assert_ne!(run.code, 0);
    assert!(run.stderr.contains("cannot read"));
}

#[test]
fn a_file_that_is_no_elf_is_reported() {
    let text = scratch("plain.txt");
    fs::write(&text, "not an elf").expect("the scratch directory is writable");

    let run = run(&["generate", text.to_str().expect("utf-8 path"), "a=0x1000"]);

    assert_ne!(run.code, 0);
    assert!(run.stderr.contains("not a supported ELF"));
}

#[test]
fn call_table_needs_an_entry_function() {
    let run = run(&["call-table", TOOL]);

    assert_ne!(run.code, 0);
}

#[test]
fn call_table_reports_an_entry_that_is_no_table_loader() {
    let address = a_function_referencing_the_known_string();

    let run = run(&["call-table", TOOL, "--entry", &address]);

    assert_ne!(run.code, 0);
}

#[test]
fn import_slots_without_a_known_table_finds_no_uses() {
    let run = run(&["import-slots", TOOL, "--global", "0x10", "--slot", "0x8"]);

    assert_eq!(run.code, 1);
    assert!(run.stdout.contains("import table global 0x10"));
}

#[test]
fn import_slots_needs_an_entry_function() {
    let run = run(&["import-slots", TOOL]);

    assert_ne!(run.code, 0);
}

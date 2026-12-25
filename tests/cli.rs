//! The command-line program, with a file and with the built-in Bible.
#![cfg(all(feature = "cli", feature = "bsb"))]

use std::process::Command;

/// Runs the program in the package folder: whether it succeeded, and what it printed.
fn run(args: &[&str]) -> (bool, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_scriptorium"))
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args(args)
        .output()
        .unwrap();
    let mut text = String::from_utf8(out.stdout).unwrap();
    text += &String::from_utf8(out.stderr).unwrap();
    (out.status.success(), text)
}

const FILE: &str = "tests/fixtures/john.usx";

#[test]
fn no_file_is_the_built_in_bible() {
    let (ok, verse) = run(&["ref", "John 11:35"]);
    assert!(ok);
    assert_eq!(verse, "JHN 11:35  Jesus wept.\n");
    assert_eq!(run(&["ref", "--bible", "bsb", "John 11:35"]).1, verse);
    assert_eq!(run(&["ref", "John 11:35", "--bible", "bsb"]).1, verse);

    let (_, info) = run(&["info"]);
    assert!(info.starts_with("Built into Scriptorium\nFormat: usfm\nName: Berean Standard Bible\n"));
    assert_eq!(run(&["info", "--bible", "bsb"]).1, info);
    assert!(run(&["info", "--json"]).1.contains("\"built_in\": true"));

    let (_, dump) = run(&["dump", "--format", "text"]);
    assert_eq!(dump.lines().count(), 31_086);
    assert!(dump.contains("\nJHN 11:35\tJesus wept.\n"));
    assert!(run(&["formats"]).1.contains("Berean Standard Bible"));
}

#[test]
fn a_file_is_read_as_before() {
    let (ok, info) = run(&["info", FILE]);
    assert!(ok);
    assert!(info.starts_with("Format: usx\n"));
    assert!(!run(&["info", FILE, "--json"]).1.contains("built_in"));
    assert!(run(&["ref", FILE, "John 3:16"])
        .1
        .starts_with("JHN 3:16  For God"));
    assert!(run(&["ref", FILE, "John 3:16", "--format", "usx"]).0);
    assert!(run(&["dump", FILE, "--input-format", "usx"]).0);
}

#[test]
fn mistakes_are_errors() {
    // A file and a built-in Bible; a format with no file; a file with no reference.
    assert!(!run(&["info", FILE, "--bible", "bsb"]).0);
    assert!(!run(&["info", "--format", "usx"]).0);
    assert!(!run(&["dump", "--input-format", "usx"]).0);
    let (ok, message) = run(&["ref", FILE]);
    assert!(!ok);
    assert!(message.contains("give a reference"));
    assert!(!run(&["ref"]).0);
}

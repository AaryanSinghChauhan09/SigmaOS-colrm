// SPDX-License-Identifier: GPL-3.0-or-later
//! CLI tests for sigmaos-colrm — spawn the real binary with piped
//! stdin and compare observable behaviour.

use std::io::Write;
use std::process::{Command, Stdio};

fn colrm(args: &[&str], input: &[u8]) -> (i32, Vec<u8>, Vec<u8>) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_sigmaos-colrm"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn colrm");
    child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(input)
        .expect("write stdin");
    let out = child.wait_with_output().expect("wait");
    (out.status.code().unwrap_or(-1), out.stdout, out.stderr)
}

#[test]
fn removes_columns() {
    let (rc, out, _) = colrm(&["3", "5"], b"abcdefghij\n");
    assert_eq!(rc, 0);
    assert_eq!(out, b"abfghij\n");
}

#[test]
fn no_args_copies_input() {
    let (rc, out, _) = colrm(&[], b"hello\nworld\n");
    assert_eq!(rc, 0);
    assert_eq!(out, b"hello\nworld\n");
}

#[test]
fn first_only_removes_to_eol() {
    let (rc, out, _) = colrm(&["3"], b"ab\tcd\tef\n12345678\tx\n");
    assert_eq!(rc, 0);
    assert_eq!(out, b"ab\n12\n");
}

#[test]
fn last_before_first_pads() {
    let (rc, out, _) = colrm(&["5", "3"], b"abcdefghij\n");
    assert_eq!(rc, 0);
    assert_eq!(out, b"abcd  fghij\n");
}

#[test]
fn handles_wide_chars() {
    // CJK char occupies 2 columns.
    let (rc, out, _) = colrm(&["2"], "ab\n".as_bytes());
    assert_eq!(rc, 0);
    assert_eq!(out, "a\n".as_bytes());
}

#[test]
fn invalid_utf8_is_read_error() {
    let (rc, _, err) = colrm(&["2"], b"ab\xffcd\n");
    assert_eq!(rc, 1);
    let msg = String::from_utf8_lossy(&err);
    assert!(msg.contains("fgetwc() failed"), "{msg}");
}

#[test]
fn bad_first_arg_is_errx() {
    let (rc, _, err) = colrm(&["5x"], b"");
    assert_eq!(rc, 1);
    let msg = String::from_utf8_lossy(&err);
    assert!(msg.contains("first argument: '5x'"), "{msg}");
    assert!(!msg.contains("range"), "{msg}");
}

#[test]
fn overflow_arg_is_err() {
    let (rc, _, err) = colrm(&["99999999999999999999"], b"");
    assert_eq!(rc, 1);
    let msg = String::from_utf8_lossy(&err);
    assert!(msg.contains("Numerical result out of range"), "{msg}");
}

#[test]
fn boundary_dashdash_breaks_first_arg() {
    let (rc, _, err) = colrm(&["--", "5"], b"");
    assert_eq!(rc, 1);
    let msg = String::from_utf8_lossy(&err);
    assert!(msg.contains("first argument: '--'"), "{msg}");
}

#[test]
fn permuted_option_after_operand_still_parses() {
    // getopt permutes: "5 -V" → version output, exit 0.
    let (rc, out, _) = colrm(&["5", "-V"], b"abcdefghij\n");
    assert_eq!(rc, 0);
    assert!(String::from_utf8_lossy(&out).contains("util-linux 2.41.3"));
}

#[test]
fn unrecognized_long_option() {
    let (rc, _, err) = colrm(&["--bogus"], b"");
    assert_eq!(rc, 1);
    let msg = String::from_utf8_lossy(&err);
    assert!(msg.contains("unrecognized option '--bogus'"), "{msg}");
    assert!(msg.contains("Try '"), "{msg}");
}

#[test]
fn ambiguous_empty_long_name() {
    let (rc, _, err) = colrm(&["--=x"], b"");
    assert_eq!(rc, 1);
    let msg = String::from_utf8_lossy(&err);
    assert!(msg.contains("is ambiguous"), "{msg}");
    assert!(msg.contains("'--version' '--help'"), "{msg}");
}

#[test]
fn version_and_help_exit_zero() {
    let (rc, out, _) = colrm(&["--version"], b"");
    assert_eq!(rc, 0);
    assert!(String::from_utf8_lossy(&out).starts_with("colrm from util-linux"));
    let (rc, out, _) = colrm(&["-h"], b"");
    assert_eq!(rc, 0);
    assert!(String::from_utf8_lossy(&out).contains("Usage:"));
}

#[test]
fn extra_operands_ignored() {
    let (rc, out, _) = colrm(&["1", "2", "3"], b"abcde\n");
    assert_eq!(rc, 0);
    assert_eq!(out, b"cde\n");
}

// SPDX-License-Identifier: GPL-3.0-or-later
//! Unit tests for the SigmaOS-colrm engine.

use sigmaos_colrm::parse_ulong;

#[test]
fn parses_plain_decimal() {
    assert_eq!(parse_ulong("0"), Ok(0));
    assert_eq!(parse_ulong("42"), Ok(42));
    assert_eq!(parse_ulong("010"), Ok(10)); // base 10, not octal
}

#[test]
fn parses_whitespace_and_sign() {
    assert_eq!(parse_ulong(" 5"), Ok(5));
    assert_eq!(parse_ulong("\t7"), Ok(7));
    assert_eq!(parse_ulong("+9"), Ok(9));
    assert_eq!(parse_ulong(" -0"), Ok(0)); // "-0" → +0
    assert_eq!(parse_ulong("+00"), Ok(0));
}

#[test]
fn rejects_empty_and_junk_as_einval() {
    for s in [
        "", "  ", "x", "5x", "0x10", "3.5", "+", "++5", "+-5", "-", "5 ",
    ] {
        assert_eq!(parse_ulong(s), Err(libc::EINVAL), "input {s:?}");
    }
}

#[test]
fn rejects_negative_as_erange() {
    assert_eq!(parse_ulong(" -5"), Err(libc::ERANGE));
    assert_eq!(parse_ulong("-1"), Err(libc::ERANGE));
}

#[test]
fn rejects_overflow_as_erange() {
    assert_eq!(parse_ulong("18446744073709551616"), Err(libc::ERANGE));
    assert_eq!(parse_ulong("99999999999999999999"), Err(libc::ERANGE));
    // ERANGE wins over trailing junk (strtoumax errno checked first)
    assert_eq!(parse_ulong("99999999999999999999x"), Err(libc::ERANGE));
    // ...but a value inside u64 with junk is EINVAL
    assert_eq!(parse_ulong("9999999999999999999x"), Err(libc::EINVAL));
}

#[test]
fn accepts_u64_max() {
    assert_eq!(parse_ulong("18446744073709551615"), Ok(u64::MAX));
}

#[test]
fn errno_str_is_bare_strerror() {
    assert_eq!(sigmaos_colrm::errno_str(libc::EINVAL), "Invalid argument");
    assert_eq!(
        sigmaos_colrm::errno_str(libc::ERANGE),
        "Numerical result out of range"
    );
}

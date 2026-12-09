// SPDX-License-Identifier: GPL-3.0-or-later
//! colrm — thin CLI entry point.
//!
//! The library lives in `src/lib.rs`; this binary wires argv parsing,
//! locale detection and stdin/stdout.

#![forbid(unsafe_code)]

use sigmaos_colrm::run;
use std::env;
use std::io::{self, Read, Write};

const USAGE: &str = "\nUsage:\n colrm [startcol [endcol]]\n\nFilter out the specified columns.\n\nOptions:\n -h, --help     display this help\n -V, --version  display version\ncolrm reads from standard input and writes to standard output\n\n\nFor more details see colrm(1).\n";

const VERSION: &str = "colrm from util-linux 2.39.3\n";

/// Detect a UTF-8 locale the way libc `setlocale` would: `locale charmap`
/// performs the same setlocale resolution (including archive aliases such
/// as `en_IN` -> `en_IN.utf8`); the env-name check is the fallback.
fn is_utf8_locale() -> bool {
    if let Ok(out) = std::process::Command::new("locale").arg("charmap").output() {
        if out.status.success() {
            let s = String::from_utf8_lossy(&out.stdout).to_ascii_lowercase();
            return s.contains("utf-8") || s.contains("utf8");
        }
    }
    for var in ["LC_ALL", "LC_CTYPE", "LANG"] {
        if let Ok(v) = env::var(var) {
            if !v.is_empty() {
                let l = v.to_ascii_lowercase();
                return l.contains("utf-8") || l.contains("utf8");
            }
        }
    }
    false
}

/// `strtoul_or_err` with base 10: leading whitespace and an optional sign
/// are allowed, trailing junk and out-of-range values are fatal.
fn parse_col(arg: &str, name: &str) -> u64 {
    let s = arg.trim_start();
    let (neg, digits) = match s.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, s.strip_prefix('+').unwrap_or(s)),
    };
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        eprintln!("colrm: {} argument: '{}'", name, arg);
        std::process::exit(1);
    }
    // strtoul accumulates modulo 2^64 and sets ERANGE on overflow; GNU
    // strtoul_or_err rejects overflow, so check before wrapping.
    let mut v: u128 = 0;
    for b in digits.bytes() {
        v = v * 10 + (b - b'0') as u128;
        if v > u64::MAX as u128 {
            eprintln!(
                "colrm: {} argument: '{}': Numerical result out of range",
                name, arg
            );
            std::process::exit(1);
        }
    }
    if neg {
        v = (1u128 << 64).wrapping_sub(v);
        if v > u64::MAX as u128 {
            eprintln!(
                "colrm: {} argument: '{}': Numerical result out of range",
                name, arg
            );
            std::process::exit(1);
        }
    }
    v as u64
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let mut ops: Vec<String> = Vec::new();
    let mut i = 0;
    let mut options_done = false;
    while i < args.len() {
        let a = &args[i];
        if options_done {
            ops.push(a.clone());
        } else if a == "--" {
            // getopt stops option scanning at "--"; its permutation then
            // leaves "--" at argv[1], which colrm feeds to strtoul.
            ops.insert(0, a.clone());
            options_done = true;
        } else if a.starts_with("--") {
            match a.as_str() {
                "--help" => {
                    print!("{}", USAGE);
                    return;
                }
                "--version" => {
                    print!("{}", VERSION);
                    return;
                }
                _ => {
                    eprintln!(
                        "colrm: unrecognized option '{}'\nTry 'colrm --help' for more information.",
                        a
                    );
                    std::process::exit(1);
                }
            }
        } else if a.starts_with('-') && a.len() > 1 {
            // clustered short options: h and V both exit immediately, so
            // only the first character of a cluster is ever examined
            match a[1..].chars().next() {
                Some('h') => {
                    print!("{}", USAGE);
                    return;
                }
                Some('V') => {
                    print!("{}", VERSION);
                    return;
                }
                Some(c) => {
                    eprintln!(
                        "colrm: invalid option -- '{}'\nTry 'colrm --help' for more information.",
                        c
                    );
                    std::process::exit(1);
                }
                None => {}
            }
        } else {
            ops.push(a.clone());
        }
        i += 1;
    }

    let first = if !ops.is_empty() {
        parse_col(&ops[0], "first")
    } else {
        0
    };
    let last = if ops.len() > 1 {
        parse_col(&ops[1], "second")
    } else {
        0
    };

    let mut data = Vec::new();
    if let Err(e) = io::stdin().read_to_end(&mut data) {
        eprintln!("colrm: {}", e);
        std::process::exit(1);
    }
    let out = run(&data, first, last, is_utf8_locale());
    let _ = io::stdout().write_all(&out);
}

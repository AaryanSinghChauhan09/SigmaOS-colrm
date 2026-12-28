// SPDX-License-Identifier: GPL-3.0-or-later
//! colrm — filter out the specified columns from standard input.
//! Port of util-linux `text-utils/colrm.c` (v2.41.3).

#![forbid(unsafe_code)]

use sigmaos_colrm as colrm;
use std::env;
use std::os::unix::ffi::OsStrExt;
use std::process::exit;
use std::sync::OnceLock;

static ARGV0: OnceLock<String> = OnceLock::new();
static PROG: OnceLock<String> = OnceLock::new();

fn argv0_raw() -> &'static str {
    ARGV0.get().map(String::as_str).unwrap_or("colrm")
}
fn prog() -> &'static str {
    PROG.get().map(String::as_str).unwrap_or("colrm")
}

const USAGE: &str = "\
\nUsage:
 colrm [startcol [endcol]]

Filter out the specified columns from standard input.

Options:
 -h, --help     display this help
 -V, --version  display version

For more details see colrm(1).
";

const VERSION: &str = "colrm from util-linux 2.41.3\n";

fn usage() -> ! {
    print!("{USAGE}");
    let _ = std::io::Write::flush(&mut std::io::stdout());
    exit(0);
}

fn version() -> ! {
    print!("{VERSION}");
    let _ = std::io::Write::flush(&mut std::io::stdout());
    exit(0);
}

/// `errtryhelp`: diagnostic then `Try '<prog> --help'` line, exit 1.
fn errtryhelp(msg: &str) -> ! {
    eprintln!("{}: {}", argv0_raw(), msg);
    eprintln!("Try '{} --help' for more information.", prog());
    exit(1);
}

/// `errx`: `<prog>: <msg>` with no errno suffix, exit 1.
fn errx(msg: &str) -> ! {
    eprintln!("{}: {}", prog(), msg);
    exit(1);
}

/// `err`: `<prog>: <msg>: <strerror(errno)>`, exit 1.
fn err_errno(msg: &str, errno: i32) -> ! {
    eprintln!("{}: {}: {}", prog(), msg, colrm::errno_str(errno));
    exit(1);
}

/// Classify an argument element the way `getopt_long` does.
///
/// Returns `Some(Element::Boundary)` for `--`, `Some(Element::Option)`
/// for anything starting with `-` (length > 1), `None` for operands
/// (including the lone `-`).
enum Element {
    Boundary,
    Option(Vec<u8>),
}

fn classify(arg: &[u8]) -> Option<Element> {
    if arg == b"--" {
        return Some(Element::Boundary);
    }
    if arg.len() > 1 && arg[0] == b'-' {
        return Some(Element::Option(arg.to_vec()));
    }
    None
}

/// Handle the single option element `getopt_long` would return next.
/// Every outcome exits, matching the C `switch` (h/V print and exit;
/// default calls `errtryhelp`).
fn handle_option(elem: &[u8]) -> ! {
    if elem.len() > 1 && elem[1] == b'-' {
        // Long option: name is elem[2..] up to '=', value after.
        let body = &elem[2..];
        let eq = body.iter().position(|&b| b == b'=');
        let (name, has_arg) = match eq {
            Some(p) => (&body[..p], true),
            None => (body, false),
        };
        // longopts order: version, help.  Prefix match on the typed
        // name; an exact match always wins.
        let cands: Vec<&'static str> = ["version", "help"]
            .iter()
            .copied()
            .filter(|l| l.as_bytes().starts_with(name))
            .collect();
        let chosen = if cands.len() == 1 {
            Some(cands[0])
        } else if cands.len() > 1 {
            // Exact match beats ambiguity.
            cands.iter().copied().find(|l| l.as_bytes() == name)
        } else {
            None
        };
        let elem_str = String::from_utf8_lossy(elem);
        match chosen {
            None if cands.len() > 1 => {
                let list: String = cands.iter().map(|c| format!(" '--{c}'")).collect();
                errtryhelp(&format!(
                    "option '{elem_str}' is ambiguous; possibilities:{list}"
                ));
            }
            None => {
                errtryhelp(&format!("unrecognized option '{elem_str}'"));
            }
            Some(l) if has_arg => {
                errtryhelp(&format!("option '--{l}' doesn't allow an argument"));
            }
            Some("version") => version(),
            Some(_) => usage(),
        }
    } else {
        // Short cluster: only the first character is ever examined —
        // every outcome exits before getopt is called again.
        match elem[1] {
            b'V' => version(),
            b'h' => usage(),
            c => {
                // getopt prints the raw argv[0] then the invalid char.
                let msg = format!("{}: invalid option -- '", argv0_raw());
                // The option character is a single byte; non-ASCII
                // bytes are emitted raw like glibc's %c.
                let mut bytes = msg.into_bytes();
                bytes.push(c);
                bytes.extend_from_slice(b"'\nTry '");
                bytes.extend_from_slice(prog().as_bytes());
                bytes.extend_from_slice(b" --help' for more information.\n");
                use std::io::Write;
                let _ = std::io::stderr().write_all(&bytes);
                exit(1);
            }
        }
    }
}

/// `strtoul_or_err(arg, "first|second argument")`.
fn parse_arg(arg: &[u8], which: &str) -> u64 {
    let s = String::from_utf8_lossy(arg);
    match colrm::parse_ulong(&s) {
        Ok(v) => v,
        Err(e) if e == libc::EINVAL => {
            errx(&format!("{which} argument: '{s}'"));
        }
        Err(e) => {
            err_errno(&format!("{which} argument: '{s}'"), e);
        }
    }
}

fn main() {
    colrm::init_locale();
    colrm::reset_sigpipe();

    let raw0 = env::args_os()
        .next()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "colrm".to_string());
    let _ = ARGV0.set(raw0);
    let base = std::path::Path::new(argv0_raw())
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "colrm".to_string());
    let _ = PROG.set(base);

    let args: Vec<Vec<u8>> = env::args_os()
        .skip(1)
        .map(|a| a.as_bytes().to_vec())
        .collect();

    // glibc getopt_long ordering: permuting unless POSIXLY_CORRECT is
    // set.  In permute mode every element is scanned for the first
    // option/boundary; in POSIX mode the scan stops at the first
    // non-option.
    let posix = env::var_os("POSIXLY_CORRECT").is_some();

    // `first_boundary`: a "--" was the first special element seen, so
    // after permutation argv[1] is literally "--".
    let mut boundary = false;
    let mut opt_elem: Option<Vec<u8>> = None;
    for a in &args {
        match classify(a) {
            Some(Element::Boundary) => {
                boundary = true;
                break;
            }
            Some(Element::Option(e)) => {
                opt_elem = Some(e);
                break;
            }
            None => {
                if posix {
                    break; // first non-option ends option processing
                }
            }
        }
    }

    if let Some(e) = opt_elem {
        handle_option(&e);
    }

    // Post-getopt operand selection.  `argc > 1` / `argc > 2` in the C
    // code refer to the original argc, i.e. operand slots argv[1] and
    // argv[2] of the (possibly permuted) argv.
    let (first_arg, second_arg): (Option<&[u8]>, Option<&[u8]>) = if boundary {
        // Permuted argv is [prog, "--", ...non-options...].
        (Some(b"--".as_slice()), None)
    } else {
        // No option element and no boundary → argv unchanged.
        (
            args.first().map(Vec::as_slice),
            args.get(1).map(Vec::as_slice),
        )
    };

    // argc > 1 gates `first`; argc > 2 gates `last`.  In boundary mode
    // argc is always > 1 ("--" itself is an element).
    let mut first = 0u64;
    let mut last = 0u64;
    if boundary || !args.is_empty() {
        if let Some(a) = first_arg {
            first = parse_arg(a, "first");
        }
    }
    if boundary || args.len() > 1 {
        if let Some(a) = second_arg {
            last = parse_arg(a, "second");
        }
    }

    // `while (process_input(first, last)) ;`
    loop {
        match colrm::process_input(first, last) {
            Ok(true) => continue,
            Ok(false) => break,
            Err(e) => err_errno("fgetwc() failed", e),
        }
    }
    if !colrm::flush_stdout() {
        errx("write error");
    }
}

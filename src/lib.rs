// SPDX-License-Identifier: GPL-3.0-or-later
//! SigmaOS-colrm engine — a faithful port of util-linux 2.41.3
//! `text-utils/colrm.c`.
//!
//! Column filtering uses the same libc wide-character primitives the C
//! implementation uses (`setlocale`, `fgetwc`, `putwc`, `wcwidth`), so
//! locale-dependent column widths and multibyte handling match
//! byte-for-byte. `unsafe` is required for the libc stdio FFI — there is
//! no safe-std equivalent for wide-char stdio.

#![warn(missing_docs)]

/// `wint_t` — `unsigned int` on Linux/glibc.
#[allow(non_camel_case_types)]
type wint_t = u32;

// Wide-character stdio is not exposed by the `libc` crate; these are
// the exact symbols the C implementation links against.  `stdin` /
// `stdout` are the real glibc globals so buffering behaviour
// (including the `close_stdout` write-error path) is identical.
extern "C" {
    static stdin: *mut libc::FILE;
    static stdout: *mut libc::FILE;
    #[link_name = "fgetwc"]
    fn sys_fgetwc(stream: *mut libc::FILE) -> wint_t;
    #[link_name = "putwc"]
    fn sys_putwc(wc: wint_t, stream: *mut libc::FILE) -> wint_t;
    #[link_name = "wcwidth"]
    fn sys_wcwidth(wc: wint_t) -> libc::c_int;
}

/// `WEOF` as returned by `fgetwc`/`putwc`.
pub const WEOF: u32 = u32::MAX;

/// Apply the locale from the environment (`setlocale(LC_ALL, "")`).
pub fn init_locale() {
    // SAFETY: setlocale is a plain libc call; the empty string selects
    // the environment locale, matching the C startup sequence.
    unsafe {
        libc::setlocale(libc::LC_ALL, c"".as_ptr());
    }
}

/// Restore the default `SIGPIPE` disposition (Rust ignores it at
/// startup; the reference implementation dies on SIGPIPE).
pub fn reset_sigpipe() {
    // SAFETY: signal(2) disposition reset; no handler state involved.
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_DFL);
    }
}

/// Read one wide character from stdin.
///
/// Returns `Ok(Some(wc))` for a character, `Ok(None)` on EOF, and
/// `Err(errno)` when `fgetwc` fails (e.g. `EILSEQ` on invalid input).
pub fn fgetwc_stdin() -> Result<Option<u32>, i32> {
    // SAFETY: stdin is a valid FILE* for the process lifetime.
    let c = unsafe { sys_fgetwc(stdin) };
    if c == WEOF as wint_t {
        // SAFETY: ferror on stdin is a plain query.
        if unsafe { libc::ferror(stdin) } != 0 {
            // SAFETY: __errno_location is the thread-local errno accessor.
            let e = unsafe { *libc::__errno_location() };
            return Err(e);
        }
        return Ok(None);
    }
    Ok(Some(c as u32))
}

/// Write one wide character to stdout (errors ignored, as upstream).
pub fn putwc_stdout(c: u32) {
    // SAFETY: stdout is a valid FILE*; the return value is
    // intentionally discarded exactly like the C `putwc` calls.
    unsafe {
        sys_putwc(c as wint_t, stdout);
    }
}

/// `strerror(3)` text for an errno value.
pub fn errno_str(e: i32) -> String {
    // SAFETY: strerror returns a pointer to a static/thread-local
    // buffer; the contents are copied out immediately.
    unsafe {
        let p = libc::strerror(e);
        if p.is_null() {
            String::new()
        } else {
            std::ffi::CStr::from_ptr(p).to_string_lossy().into_owned()
        }
    }
}

/// `wcwidth(3)` for a wide character.
pub fn wcwidth(c: u32) -> i32 {
    // SAFETY: wcwidth is a pure query function.
    unsafe { sys_wcwidth(c as wint_t) }
}

/// Flush stdout and report the upstream `close_stdout` failure.
///
/// Returns `false` when a write/flush error is pending — the caller
/// prints `<prog>: write error` and exits 1 (matching `close_stdout`).
pub fn flush_stdout() -> bool {
    // SAFETY: fflush/ferror on stdout are plain stdio calls.
    unsafe {
        libc::fflush(stdout);
        if libc::ferror(stdout) != 0 {
            return false;
        }
    }
    true
}

/// Display width of `c` for column accounting, mirroring the C code:
/// everything except tab/backspace/newline uses `wcwidth` clamped at 0.
pub fn char_width(c: u32) -> i32 {
    let w = wcwidth(c);
    if w < 0 {
        0
    } else {
        w
    }
}

/// Width bookkeeping for one character, shared by phases 1 and 2.
///
/// Mirrors the C `int w` arithmetic: the unsigned-long intermediate is
/// truncated to 32 bits and sign-extended, exactly like the C
/// assignment to `int`.
fn advance(ct: u64, c: u32) -> (u64, i64) {
    let w: i64 = if c == b'\t' as u32 {
        // ((ct + 8) & ~7) - ct  in unsigned long, then to int
        let v = (ct.wrapping_add(8) & !7u64).wrapping_sub(ct);
        (v as u32) as i32 as i64
    } else if c == 0x08 {
        // '\b': w = (ct ? ct - 1 : 0) - ct  (−1 or 0)
        if ct > 0 {
            -1
        } else {
            0
        }
    } else {
        char_width(c) as i64
    };
    (ct.wrapping_add(w as u64), w)
}

/// One pass of upstream `process_input(first, last)`.
///
/// Returns `Ok(true)` when a line boundary was crossed inside the
/// removal/padding phase (caller must invoke again for the next line),
/// `Ok(false)` on EOF, and `Err(errno)` on a stdin read error.
pub fn process_input(first: u64, last: u64) -> Result<bool, i32> {
    let mut ct: u64 = 0;

    // Phase 1: print characters while before the removal region.
    let break_w: i64 = loop {
        let c = match fgetwc_stdin()? {
            Some(c) => c,
            None => return Ok(false),
        };
        let (nct, w) = advance(ct, c);
        ct = nct;
        if c == b'\n' as u32 {
            putwc_stdout(c);
            ct = 0;
            continue;
        }
        if first == 0 || ct < first {
            putwc_stdout(c);
            continue;
        }
        break w;
    };

    // Pad out to the `first` column before the removal region.
    for _ in ct.wrapping_sub(break_w as u64).wrapping_add(1)..first {
        putwc_stdout(b' ' as u32);
    }

    // Phase 2: consume the removal region.
    while last == 0 || ct < last {
        let c = match fgetwc_stdin()? {
            Some(c) => c,
            None => return Ok(false),
        };
        if c == b'\n' as u32 {
            putwc_stdout(c);
            return Ok(true);
        }
        ct = advance(ct, c).0;
    }

    // Phase 3: print the rest of the line, padding once if needed.
    let mut padding = false;
    loop {
        let c = match fgetwc_stdin()? {
            Some(c) => c,
            None => return Ok(false),
        };
        if c == b'\n' as u32 {
            putwc_stdout(c);
            return Ok(true);
        }
        if !padding && last < ct {
            for _ in last..ct {
                putwc_stdout(b' ' as u32);
            }
            padding = true;
        }
        putwc_stdout(c);
    }
}

/// C-locale `isspace` (includes `\v`, which Rust's
/// `is_ascii_whitespace` omits).
fn is_space_c(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r')
}

/// Result of a `strtoimax`/`strtoumax`-style scan.
struct Scan {
    /// Magnitude accumulated during the digit run (saturated well past
    /// `u64::MAX` so overflow stays detectable).
    mag: u128,
    /// Position just past the last consumed digit; `usize::MAX` marks
    /// "no conversion performed" (endptr == str).
    end: usize,
    /// Whether the magnitude contains a nonzero digit.
    nonzero: bool,
    /// Whether a `-` sign was present.
    neg: bool,
    /// Whether the magnitude exceeded `u64::MAX`.
    overflow: bool,
}

/// Shared scan: skip C-locale whitespace, optional sign, decimal digits.
fn scan_num(s: &str) -> Scan {
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() && is_space_c(bytes[i]) {
        i += 1;
    }
    let mut neg = false;
    if i < bytes.len() && (bytes[i] == b'+' || bytes[i] == b'-') {
        neg = bytes[i] == b'-';
        i += 1;
    }
    let mut mag: u128 = 0;
    let mut nonzero = false;
    let mut digits = false;
    let mut overflow = false;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        digits = true;
        let d = (bytes[i] - b'0') as u128;
        if d != 0 {
            nonzero = true;
        }
        if mag <= u128::from(u64::MAX) {
            mag = mag.saturating_mul(10).saturating_add(d);
        }
        if mag > u128::from(u64::MAX) {
            overflow = true;
        }
        i += 1;
    }
    Scan {
        mag,
        end: if digits { i } else { usize::MAX },
        nonzero,
        neg,
        overflow,
    }
}

/// `ul_strtou64(str, &num, 10)` — the parse behind `strtoul_or_err`.
///
/// Faithful to `lib/strutils.c`: a `strtoimax` negativity pre-check
/// (`tmp < 0` → `ERANGE`, which catches `-` with any nonzero magnitude
/// including values below `INT64_MIN`), then `strtoumax` whose `ERANGE`
/// is reported *before* the end-pointer junk check.  `-0` parses to 0.
///
/// Returns `Ok(value)` or `Err(errno)` — `libc::EINVAL` for
/// empty/junk input (caller prints `errx`, no suffix) and
/// `libc::ERANGE` for negatives/overflow (caller prints `err`, with
/// strerror suffix).
pub fn parse_ulong(s: &str) -> Result<u64, i32> {
    if s.is_empty() {
        return Err(libc::EINVAL);
    }
    let scan = scan_num(s);

    // strtoimax pass: tmp < 0 iff '-' sign with nonzero magnitude
    // (clamped i64 results stay negative; "-0" yields +0).
    if scan.neg && scan.nonzero {
        return Err(libc::ERANGE);
    }

    // strtoumax pass: ERANGE precedes the end-pointer checks.
    if scan.overflow {
        return Err(libc::ERANGE);
    }
    if scan.end == usize::MAX || scan.end != s.len() {
        return Err(libc::EINVAL);
    }
    let v = if scan.neg {
        // Only reachable for "-0..." forms; strtoumax negates mod 2^64.
        (u128::from(u64::MAX) + 1).wrapping_sub(scan.mag)
    } else {
        scan.mag
    };
    Ok((v & u128::from(u64::MAX)) as u64)
}

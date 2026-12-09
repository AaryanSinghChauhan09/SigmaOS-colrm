// SPDX-License-Identifier: GPL-3.0-or-later
//! colrm — filter out the specified columns.
//!
//! Faithful port of util-linux `colrm(1)`: streams stdin and drops the
//! characters whose end-column falls inside `[first, last]` (1-based,
//! inclusive). Tabs advance to the next multiple-of-eight column, `\b`
//! steps back one column, and wide characters that straddle a boundary
//! are padded with spaces. With no `last`, removal runs to end of line.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

use unicode_width::UnicodeWidthChar;

/// Decode input bytes to wide chars. In UTF-8 mode an invalid sequence
/// truncates the stream (as `getwc` hitting `WEOF` would); in single-byte
/// mode each byte maps to its value and bytes >= 0x80 end the stream.
fn decode(data: &[u8], utf8: bool) -> Vec<u32> {
    if !utf8 {
        return data
            .iter()
            .take_while(|&&b| b < 0x80)
            .map(|&b| b as u32)
            .collect();
    }
    let mut out = Vec::with_capacity(data.len());
    let mut i = 0;
    while i < data.len() {
        let b = data[i];
        if b < 0x80 {
            out.push(b as u32);
            i += 1;
            continue;
        }
        let (len, mut cp) = if b >= 0xf0 {
            (4usize, (b & 0x07) as u32)
        } else if b >= 0xe0 {
            (3, (b & 0x0f) as u32)
        } else if b >= 0xc0 {
            (2, (b & 0x1f) as u32)
        } else {
            break;
        };
        if i + len > data.len() {
            break;
        }
        let mut ok = true;
        for k in 1..len {
            let cb = data[i + k];
            if cb & 0xc0 != 0x80 {
                ok = false;
                break;
            }
            cp = (cp << 6) | (cb & 0x3f) as u32;
        }
        if !ok || cp > 0x10ffff || (0xd800..0xe000).contains(&cp) {
            break;
        }
        out.push(cp);
        i += len;
    }
    out
}

/// `iswprint`/`wcwidth` for the active locale.
struct Col {
    utf8: bool,
}

impl Col {
    fn is_wprint(&self, c: u32) -> bool {
        if !self.utf8 {
            return (0x20..0x7f).contains(&c);
        }
        let Some(ch) = char::from_u32(c) else {
            return false;
        };
        !ch.is_control() && UnicodeWidthChar::width(ch).is_some()
    }

    fn wcwidth(&self, c: u32) -> u64 {
        if !self.is_wprint(c) {
            return u64::MAX; // C wcwidth -1
        }
        if !self.utf8 {
            return 1;
        }
        char::from_u32(c)
            .and_then(UnicodeWidthChar::width)
            .map(|w| w as u64)
            .unwrap_or(u64::MAX)
    }
}

/// Emit `c` like `putwc`: UTF-8 encoding in UTF-8 locales, the raw byte
/// value otherwise (the decoder guarantees c < 0x80 there).
fn put_char(out: &mut Vec<u8>, c: u32, utf8: bool) {
    if utf8 {
        if let Some(ch) = char::from_u32(c) {
            let mut buf = [0u8; 4];
            out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
        }
    } else if c <= 0xff {
        out.push(c as u8);
    }
}

/// Width `w` of the character that was just consumed, mirroring the C
/// `getwc` + `wcwidth` accounting in `process_input()`.
fn char_width(col: &Col, c: u32, ct: u64) -> u64 {
    match c {
        0x09 => (ct.wrapping_add(8) & !7).wrapping_sub(ct), // '\t'
        0x08 => {
            // C computes this in unsigned long: (ct ? ct - 1 : 0) - ct,
            // which wraps to u64::MAX (i.e. -1) when ct > 0.
            if ct > 0 {
                u64::MAX
            } else {
                0
            }
        }
        _ => {
            let w = col.wcwidth(c);
            if w == u64::MAX {
                0
            } else {
                w
            }
        }
    }
}

/// Run the colrm filter over `data`.
///
/// `first`/`last` are the 1-based inclusive column bounds; `last == 0`
/// removes through end of line. `first == 0` disables filtering.
pub fn run(data: &[u8], first: u64, last: u64, utf8: bool) -> Vec<u8> {
    let chars = decode(data, utf8);
    let col = Col { utf8 };
    let mut out = Vec::with_capacity(data.len());
    let mut idx = 0usize;
    let mut ct: u64 = 0;

    // Equivalent of the outer `while (process_input(first, last))` loop:
    // `ct` restarts at 0 after every emitted newline.
    'outer: loop {
        // --- first region: copy until a char ends at/after `first` ---
        let mut w: u64;
        loop {
            if idx >= chars.len() {
                return out;
            }
            let c = chars[idx];
            idx += 1;
            w = char_width(&col, c, ct);
            ct = ct.wrapping_add(w);
            if c == b'\n' as u32 {
                put_char(&mut out, c, utf8);
                ct = 0;
                continue 'outer;
            }
            if first == 0 || ct < first {
                put_char(&mut out, c, utf8);
                continue;
            }
            break;
        }

        // The breaking char straddled `first` (e.g. a tab): pad the cells
        // before `first` that it covered.
        let mut i = ct.wrapping_sub(w).wrapping_add(1);
        while i < first {
            out.push(b' ');
            i += 1;
        }

        // --- removal region: drop chars until ct reaches `last` ---
        while last == 0 || ct < last {
            if idx >= chars.len() {
                return out;
            }
            let c = chars[idx];
            idx += 1;
            if c == b'\n' as u32 {
                put_char(&mut out, c, utf8);
                ct = 0;
                continue 'outer;
            }
            ct = ct.wrapping_add(char_width(&col, c, ct));
        }

        // --- tail of line: copy verbatim, padding a straddled `last` ---
        let mut padded = false;
        loop {
            if idx >= chars.len() {
                return out;
            }
            let c = chars[idx];
            idx += 1;
            if c == b'\n' as u32 {
                put_char(&mut out, c, utf8);
                ct = 0;
                continue 'outer;
            }
            if !padded && last < ct {
                let mut i = last;
                while i < ct {
                    out.push(b' ');
                    i += 1;
                }
                padded = true;
            }
            put_char(&mut out, c, utf8);
        }
    }
}

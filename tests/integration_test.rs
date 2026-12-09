// SPDX-License-Identifier: GPL-3.0-or-later
//! Integration tests for colrm.

use sigmaos_colrm::run;

fn utf8() -> bool {
    std::env::var("LC_ALL")
        .or_else(|_| std::env::var("LANG"))
        .map(|v| v.to_ascii_lowercase().contains("utf"))
        .unwrap_or(true)
}

#[test]
fn removes_middle_columns() {
    // Arrange — remove 1-based cols 2..=4 (b, c, d)
    let input = b"abcdefghij\n";

    // Act
    let out = run(input, 2, 4, utf8());

    // Assert
    assert_eq!(out, b"aefghij\n");
}

#[test]
fn single_argument_removes_to_end_of_line() {
    // Arrange
    let input = b"abcdefghij\n";

    // Act
    let out = run(input, 2, 0, utf8());

    // Assert
    assert_eq!(out, b"a\n");
}

#[test]
fn zero_first_disables_filtering() {
    // Arrange
    let input = b"abcdefgh\n";

    // Act
    let out = run(input, 0, 1, utf8());

    // Assert
    assert_eq!(out, input);
}

#[test]
fn columns_beyond_line_length_are_untouched() {
    // Arrange
    let input = b"abc\n";

    // Act
    let out = run(input, 5, 0, utf8());

    // Assert
    assert_eq!(out, input);
}

#[test]
fn tab_straddling_boundary_pads_with_spaces() {
    // Arrange — 'a' col 0, tab spans cols 1-7, 'b' at col 8
    let input = b"a\tb\n";

    // Act — remove cols 3..end: tab cols 2..7 vanish, col 1 survives as space
    let out = run(input, 3, 0, utf8());

    // Assert
    assert_eq!(out, b"a \n");
}

#[test]
fn backspace_passes_through_in_output_region() {
    // Arrange
    let input = b"ab\x08c\n";

    // Act — remove only col 2 ('b')
    let out = run(input, 2, 2, utf8());

    // Assert — \b and c are emitted verbatim
    assert_eq!(out, b"a\x08c\n");
}

#[test]
fn multiple_lines_reset_columns() {
    // Arrange
    let input = b"one\ntwo\n";

    // Act — remove cols 1-2 on every line
    let out = run(input, 1, 2, utf8());

    // Assert
    assert_eq!(out, b"e\no\n");
}

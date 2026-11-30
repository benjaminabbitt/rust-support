//! Colour and symbols: the de-facto conventions.

use std::collections::HashMap;

use coded_diagnostic::Severity;

use super::Style;

fn detect(tty: bool, vars: &[(&str, &str)]) -> Style {
    let env: HashMap<String, String> = vars
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    Style::detect(tty, |name| env.get(name).cloned())
}

const BOTH: Style = Style {
    color: true,
    symbols: true,
};
const COLOR_ONLY: Style = Style {
    color: true,
    symbols: false,
};

#[test]
fn test_a_terminal_gets_colour_and_symbols() {
    assert_eq!(detect(true, &[]), BOTH);
}

#[test]
fn test_redirected_output_gets_neither() {
    assert_eq!(detect(false, &[]), Style::PLAIN);
}

#[test]
fn test_no_color_turns_both_off_on_a_terminal() {
    assert_eq!(detect(true, &[("NO_COLOR", "1")]), Style::PLAIN);
    assert_eq!(detect(true, &[("NO_COLOR", "anything")]), Style::PLAIN);
}

#[test]
fn test_an_empty_no_color_is_ignored() {
    assert_eq!(detect(true, &[("NO_COLOR", "")]), BOTH);
}

#[test]
fn test_clicolor_force_colours_redirected_output_without_symbols() {
    assert_eq!(detect(false, &[("CLICOLOR_FORCE", "1")]), COLOR_ONLY);
}

#[test]
fn test_force_color_colours_redirected_output_without_symbols() {
    assert_eq!(detect(false, &[("FORCE_COLOR", "1")]), COLOR_ONLY);
    assert_eq!(detect(false, &[("FORCE_COLOR", "true")]), COLOR_ONLY);
}

#[test]
fn test_a_forced_colour_set_to_zero_false_or_empty_forces_nothing() {
    for value in ["0", "false", ""] {
        assert_eq!(detect(false, &[("CLICOLOR_FORCE", value)]), Style::PLAIN);
        assert_eq!(detect(false, &[("FORCE_COLOR", value)]), Style::PLAIN);
    }
}

#[test]
fn test_no_color_beats_a_forced_colour() {
    let vars = [
        ("NO_COLOR", "1"),
        ("CLICOLOR_FORCE", "1"),
        ("FORCE_COLOR", "1"),
    ];
    assert_eq!(detect(false, &vars), Style::PLAIN);
    assert_eq!(detect(true, &vars), Style::PLAIN);
}

#[test]
fn test_a_forced_colour_on_a_terminal_keeps_its_symbols() {
    assert_eq!(detect(true, &[("CLICOLOR_FORCE", "1")]), BOTH);
}

#[test]
fn test_every_level_has_its_own_text_presentation_symbol() {
    let mut seen = Vec::new();
    for level in Severity::ALL {
        let symbol = Style::symbol(level);
        assert!(
            symbol.ends_with('\u{FE0E}'),
            "{level}: U+FE0E keeps text presentation: {symbol:?}"
        );
        assert!(!seen.contains(&symbol), "{level} repeats {symbol:?}");
        seen.push(symbol);
    }
}

#[test]
fn test_the_symbols_are_the_log_symbols_convention() {
    assert_eq!(Style::symbol(Severity::Error), "\u{2716}\u{FE0E}");
    assert_eq!(Style::symbol(Severity::Warning), "\u{26A0}\u{FE0E}");
    assert_eq!(Style::symbol(Severity::Note), "\u{2139}\u{FE0E}");
}

// An emoji-presentation glyph (U+1F41B and its kind) draws in colour whatever
// the terminal's palette says, and outside the first 64K code points.
#[test]
fn test_the_bug_symbol_is_a_text_glyph_not_an_emoji() {
    let symbol = Style::symbol(Severity::Bug);
    let glyph = symbol.chars().next().expect("a glyph");
    assert!(
        (glyph as u32) < 0x1_0000,
        "a glyph of the first 64K code points: {symbol:?}"
    );
    assert_eq!(glyph, '\u{2620}');
}

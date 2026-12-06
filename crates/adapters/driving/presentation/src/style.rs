//! How a line is dressed for a terminal: colour, and the level symbols.

use coded_diagnostic::Severity;

/// Colour and level symbols for the text form. Nothing here reads the
/// environment: [`detect`](Style::detect) is handed the variables.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Style {
    /// ANSI colour on the level word.
    pub color: bool,
    /// A symbol beside the level word. Shown only where colour is on.
    pub symbols: bool,
}

impl Style {
    /// No colour and no symbols: what a file or a pipe gets.
    pub const PLAIN: Style = Style {
        color: false,
        symbols: false,
    };

    /// The style for a stream that is (`tty`) or is not a terminal, from
    /// the environment `env` reads: `NO_COLOR` set to anything but empty
    /// turns colour off, and beats the rest; else `CLICOLOR_FORCE` or
    /// `FORCE_COLOR` set to anything but empty, `0` or `false` turns it on
    /// off a terminal; else colour is on exactly on a terminal. Symbols
    /// come with colour on a terminal only, never in redirected output.
    pub fn detect(tty: bool, env: impl Fn(&str) -> Option<String>) -> Style {
        let set = |name: &str| env(name).filter(|value| !value.is_empty());
        let forced = |name: &str| set(name).is_some_and(|value| value != "0" && value != "false");
        let color = if set("NO_COLOR").is_some() {
            false
        } else {
            forced("CLICOLOR_FORCE") || forced("FORCE_COLOR") || tty
        };
        Style {
            color,
            symbols: color && tty,
        }
    }

    /// The symbol of `level`, with U+FE0E after it to keep text
    /// presentation.
    pub fn symbol(level: Severity) -> &'static str {
        match level {
            Severity::Trace => "\u{00B7}\u{FE0E}",
            Severity::Debug => "\u{2192}\u{FE0E}",
            Severity::Info => "\u{2139}\u{FE0E}",
            Severity::Warn => "\u{26A0}\u{FE0E}",
            Severity::Fatal => "\u{2620}\u{FE0E}",
            _ => "\u{2716}\u{FE0E}",
        }
    }

    /// The ANSI parameters that colour `level`'s word: bold, in rustc's
    /// colours (red errors, yellow warnings, green info, cyan trace and debug) and
    /// magenta for a fatal defect.
    pub(crate) fn sgr(level: Severity) -> &'static str {
        match level {
            Severity::Trace | Severity::Debug => "1;36",
            Severity::Info => "1;32",
            Severity::Warn => "1;33",
            Severity::Fatal => "1;35",
            _ => "1;31",
        }
    }
}

#[cfg(test)]
#[path = "style.test.rs"]
mod tests;

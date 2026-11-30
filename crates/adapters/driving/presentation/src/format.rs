//! Which of the two formats an answer is written in.

use std::ffi::OsStr;
use std::str::FromStr;

use crate::UnknownFormat;

/// JSON for programs, UTF-8 text for people, and YAML (the `yaml` feature)
/// for programs that read it. TOML and markdown are left out until something
/// needs them; another variant here, and its arm in
/// [`render`](crate::render), would add one, which is why a match on a
/// `Format` outside this crate names the formats it handles and ends in a
/// wildcard.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub enum Format {
    Text,
    Json,
    /// One YAML document per value (an entry of a stream begins with `---`).
    #[cfg(feature = "yaml")]
    Yaml,
}

impl Format {
    /// The format asked for: `json` (a `--json` flag) wins, then `asked`
    /// (a `--format`), else text on a terminal and JSON off one.
    pub fn choose(json: bool, asked: Option<Format>, stdout_is_terminal: bool) -> Format {
        match (json, asked) {
            (true, _) => Format::Json,
            (false, Some(format)) => format,
            (false, None) if stdout_is_terminal => Format::Text,
            (false, None) => Format::Json,
        }
    }
}

impl Format {
    /// The names a `--format` takes in this build, in the order they are
    /// listed: `text`, `json` and, with the `yaml` feature, `yaml`.
    pub fn names() -> &'static [&'static str] {
        &[
            "text",
            "json",
            #[cfg(feature = "yaml")]
            "yaml",
        ]
    }

    /// The name a `--format` gives this format ([`names`](Format::names)'s
    /// spelling).
    pub const fn name(self) -> &'static str {
        match self {
            Format::Text => "text",
            Format::Json => "json",
            #[cfg(feature = "yaml")]
            Format::Yaml => "yaml",
        }
    }

    /// Whether a machine reads this format: every format but text. A
    /// structured format carries a diagnostic as one entry; text carries it
    /// as words.
    pub const fn structured(self) -> bool {
        !matches!(self, Format::Text)
    }

    /// The format the arguments ask for before they are parsed (an error
    /// raised before the parser has run still honours it): the value of the
    /// last `flag` (`--format value` or `--format=value`) that names a
    /// format, ignoring what follows a bare `--` and a value that is not
    /// one; else text on a terminal and JSON off one, as
    /// [`choose`](Format::choose) says.
    pub fn sniff<A: AsRef<OsStr>>(args: &[A], flag: &str, tty: bool) -> Format {
        let words: Vec<&str> = args
            .iter()
            .filter_map(|arg| arg.as_ref().to_str())
            .take_while(|word| *word != "--")
            .collect();
        let asked = (0..words.len())
            .rev()
            .find_map(|at| asked_value(&words, at, flag)?.parse().ok());
        Format::choose(false, asked, tty)
    }
}

/// The value the word at `at` of `words` gives `flag`: after an equals sign,
/// or the word that follows a bare `flag`.
fn asked_value<'w>(words: &[&'w str], at: usize, flag: &str) -> Option<&'w str> {
    let word = words[at];
    if word == flag {
        return words.get(at + 1).copied();
    }
    word.strip_prefix(flag)?.strip_prefix('=')
}

impl FromStr for Format {
    type Err = UnknownFormat;

    /// A name of [`names`](Format::names), as a `--format` value.
    fn from_str(value: &str) -> Result<Format, UnknownFormat> {
        match value {
            "text" => Ok(Format::Text),
            "json" => Ok(Format::Json),
            #[cfg(feature = "yaml")]
            "yaml" => Ok(Format::Yaml),
            _ => Err(UnknownFormat {
                value: value.to_string(),
            }),
        }
    }
}

#[cfg(test)]
#[path = "format.test.rs"]
mod tests;

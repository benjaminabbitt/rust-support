//! An entry of the error stream: a line, written whole.

use std::io::{self, Write};

use crate::line::Line;
use crate::{Format, Style};

/// Write `line` to `out` in `format` as one entry: under text its words, with
/// no colour; under JSON one compact line; under YAML one document that
/// begins with `---`. The entry is built in one buffer and written with one
/// `write_all`, then flushed, so two writers to one stream never interleave
/// inside an entry.
pub fn write_entry(out: &mut dyn Write, format: Format, line: &Line) -> io::Result<()> {
    write_entry_styled(out, format, line, Style::PLAIN)
}

/// [`write_entry`], the text form in `style`.
pub fn write_entry_styled(
    out: &mut dyn Write,
    format: Format,
    line: &Line,
    style: Style,
) -> io::Result<()> {
    let entry = match format {
        Format::Text => line.text(style),
        Format::Json => json_entry(line)?,
        #[cfg(feature = "yaml")]
        Format::Yaml => crate::yaml::entry(line)?,
    };
    out.write_all(entry.as_bytes())?;
    out.flush()
}

/// `line` as one compact JSON line, newline included.
fn json_entry(line: &Line) -> io::Result<String> {
    let mut entry = serde_json::to_string(line).map_err(io::Error::other)?;
    entry.push('\n');
    Ok(entry)
}

#[cfg(test)]
#[path = "entry.test.rs"]
mod tests;

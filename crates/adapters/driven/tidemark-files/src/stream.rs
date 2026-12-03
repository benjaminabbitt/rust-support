//! The two stream edges every form shares: a stream read to text once, and
//! text written to a stream. A failure of either is a typed error, never a
//! panic and never the stream's words matched.

use std::io::{Read, Write};

use crate::FilesError;

/// Everything `input` holds, as UTF-8 text. The stream is read to its end
/// once; a form that needs its whole text (a parser over a string) calls
/// this, and nothing reads the stream again.
///
/// # Errors
/// [`FilesError::Input`] when the stream fails, [`FilesError::NotUtf8`] when
/// what it holds is not text.
pub fn read_text(input: &mut dyn Read) -> Result<String, FilesError> {
    let mut bytes = Vec::new();
    input
        .read_to_end(&mut bytes)
        .map_err(|e| FilesError::Input {
            ext_err_txt: e.to_string(),
        })?;
    String::from_utf8(bytes).map_err(|e| FilesError::NotUtf8 {
        ext_err_txt: e.to_string(),
    })
}

/// `text` written to `output`, whole.
///
/// # Errors
/// [`FilesError::Output`] when the stream fails.
pub fn write_text(output: &mut dyn Write, text: &str) -> Result<(), FilesError> {
    output
        .write_all(text.as_bytes())
        .map_err(|e| FilesError::Output {
            ext_err_txt: e.to_string(),
        })
}

#[cfg(test)]
#[path = "stream.test.rs"]
mod tests;

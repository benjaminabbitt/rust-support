//! YAML, for the `yaml` feature.

use std::io;

use serde::Serialize;

/// `value` as one YAML document (no `---`), ending in a newline.
pub(crate) fn document<T: Serialize>(value: &T) -> io::Result<String> {
    let mut text = serde_saphyr::to_string(value).map_err(io::Error::other)?;
    if !text.ends_with('\n') {
        text.push('\n');
    }
    Ok(text)
}

/// `value` as one entry of a stream: `---`, then the document.
pub(crate) fn entry<T: Serialize>(value: &T) -> io::Result<String> {
    Ok(format!("---\n{}", document(value)?))
}

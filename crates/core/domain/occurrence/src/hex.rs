//! Lowercase hexadecimal, as RFC 9562 writes an id and Trace Context a
//! header.

use std::fmt;

/// Writes `bytes` as lowercase hexadecimal, two digits each.
pub(crate) fn write(f: &mut fmt::Formatter<'_>, bytes: &[u8]) -> fmt::Result {
    bytes.iter().try_for_each(|b| write!(f, "{b:02x}"))
}

/// The value of one hexadecimal digit; an upper-case letter only when
/// `upper` allows it.
fn digit(c: u8, upper: bool) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        b'A'..=b'F' if upper => Some(c - b'A' + 10),
        _ => None,
    }
}

/// The bytes of `text`, two hexadecimal digits each, or `None` when it is
/// not exactly `N` bytes of digits (upper-case ones only when `upper`).
pub(crate) fn read<const N: usize>(text: &[u8], upper: bool) -> Option<[u8; N]> {
    if text.len() != 2 * N {
        return None;
    }
    let mut out = [0u8; N];
    for (byte, pair) in out.iter_mut().zip(text.chunks_exact(2)) {
        *byte = digit(pair[0], upper)? << 4 | digit(pair[1], upper)?;
    }
    Some(out)
}

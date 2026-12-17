//! Python-style quoted strings in bridge and render validation errors.

use std::fmt::Write;

/// Append the original input with Python's quote selection and escaping.
/// Ordinary ASCII keys can be copied without rendering each character.
pub(crate) fn push_py_str_repr(out: &mut String, text: &str) {
    let quote = if text.contains('\'') && !text.contains('"') {
        '"'
    } else {
        '\''
    };
    out.push(quote);
    if text
        .bytes()
        .all(|b| (b' '..=b'~').contains(&b) && b != b'\\' && b != quote as u8)
    {
        out.push_str(text);
    } else {
        for ch in text.chars() {
            match ch {
                '\\' => out.push_str("\\\\"),
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                '\t' => out.push_str("\\t"),
                c if c == quote => {
                    out.push('\\');
                    out.push(c);
                }
                c if c.is_control() || c == '\u{a0}' => {
                    let _ = write!(out, "\\x{:02x}", c as u32);
                }
                c if c != ' ' && c.is_whitespace() => {
                    let _ = write!(out, "\\u{:04x}", c as u32);
                }
                _ => out.push(ch),
            }
        }
    }
    out.push(quote);
}

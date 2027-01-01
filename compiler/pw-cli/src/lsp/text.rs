//! Where a finding is, as an editor counts: lines, and UTF-16 units in one.
//! And a file's name, as an editor writes it.

use std::ops::Range;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

/// The place of the byte `offset` of `text`. A line ends at `\n`, `\r\n` or
/// `\r`, as the protocol has it. An offset inside a character or a line's end
/// is the place before it, and one past the text is the text's end: a span
/// that is wrong is a checker's defect, and no reason to stop.
fn position(text: &str, offset: usize) -> Value {
    let mut at = offset.min(text.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    let bytes = text.as_bytes();
    let (mut line, mut start) = (0, 0);
    for i in 0..at {
        let within = bytes[i] == b'\r' && bytes.get(i + 1) == Some(&b'\n');
        if within && i + 1 == at {
            at = i;
            break;
        }
        if bytes[i] == b'\n' || (bytes[i] == b'\r' && !within) {
            line += 1;
            start = i + 1;
        }
    }
    json!({ "line": line, "character": text[start..at].encode_utf16().count() })
}

pub fn range(text: &str, span: &Range<usize>) -> Value {
    json!({
        "start": position(text, span.start),
        "end": position(text, span.end.max(span.start)),
    })
}

/// The byte the place `at` is before; none for a line the text has not. Past a
/// line's end is its end, and inside a character is after it.
pub fn offset(text: &str, at: &Value) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut start = 0;
    for _ in 0..at["line"].as_u64()? {
        let ends = |b: &u8| matches!(b, b'\n' | b'\r');
        let end = start + bytes[start..].iter().position(ends)?;
        start = match bytes[end..] {
            [b'\r', b'\n', ..] => end + 2,
            _ => end + 1,
        };
    }
    let mut left = at["character"].as_u64()?;
    for (i, c) in text[start..].char_indices() {
        if left == 0 || matches!(c, '\n' | '\r') {
            return Some(start + i);
        }
        left = left.saturating_sub(c.len_utf16() as u64);
    }
    Some(text.len())
}

/// The file a URI names; none for what is no file, as a buffer never saved.
pub fn path_of(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    let rest = rest.strip_prefix("localhost").unwrap_or(rest);
    let mut bytes = Vec::new();
    let mut left = rest.bytes();
    while let Some(b) = left.next() {
        bytes.push(match b {
            b'%' => {
                let digits = [left.next()?, left.next()?];
                u8::from_str_radix(std::str::from_utf8(&digits).ok()?, 16).ok()?
            }
            b => b,
        });
    }
    let path = PathBuf::from(String::from_utf8(bytes).ok()?);
    path.is_absolute().then_some(path)
}

pub fn uri_of(path: &Path) -> String {
    let mut uri = "file://".to_string();
    for b in path.to_string_lossy().bytes() {
        match b {
            b'/' | b'-' | b'.' | b'_' | b'~' => uri.push(b as char),
            b if b.is_ascii_alphanumeric() => uri.push(b as char),
            b => uri.push_str(&format!("%{b:02X}")),
        }
    }
    uri
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str, offset: usize) -> (u64, u64) {
        let p = position(text, offset);
        (
            p["line"].as_u64().unwrap_or(u64::MAX),
            p["character"].as_u64().unwrap_or(u64::MAX),
        )
    }

    #[test]
    fn a_column_is_counted_in_utf_16_units() {
        // One byte and one unit; two bytes and one; four bytes and two.
        let text = "a\né🎈b";
        assert_eq!(at(text, 1), (0, 1));
        assert_eq!(at(text, 2), (1, 0));
        assert_eq!(at(text, 4), (1, 1));
        assert_eq!(at(text, 8), (1, 3));
        assert_eq!(at(text, 9), (1, 4));
        // Inside the balloon, and past the end.
        assert_eq!(at(text, 6), (1, 1));
        assert_eq!(at(text, 99), (1, 4));
    }

    #[test]
    fn a_line_ends_in_each_way_the_protocol_has() {
        let text = "a\r\nb\rc\nd";
        assert_eq!(at(text, 1), (0, 1));
        assert_eq!(at(text, 2), (0, 1), "between the two halves of an end");
        assert_eq!(at(text, 3), (1, 0));
        assert_eq!(at(text, 5), (2, 0));
        assert_eq!(at(text, 7), (3, 0));
    }

    #[test]
    fn a_place_is_the_byte_it_was_counted_from() {
        let text = "a\r\né🎈b\r\rc";
        for (i, c) in text.char_indices() {
            // Between the two halves of a line's end there is no place.
            if !(c == '\n' && text[..i].ends_with('\r')) {
                assert_eq!(offset(text, &position(text, i)), Some(i), "{i}");
            }
        }
        let at = |line: u64, character: u64| {
            offset(text, &json!({ "line": line, "character": character }))
        };
        assert_eq!(at(3, 1), Some(text.len()));
        assert_eq!(at(0, 9), Some(1), "past a line's end is its end");
        assert_eq!(at(1, 2), Some(9), "inside the balloon");
        assert_eq!(at(4, 0), None, "there is no such line");
        assert_eq!(offset(text, &Value::Null), None);
    }

    #[test]
    fn a_files_name_is_the_same_there_and_back() {
        let path = Path::new("/a b/é%/x.pw");
        let uri = uri_of(path);
        assert_eq!(uri, "file:///a%20b/%C3%A9%25/x.pw");
        assert_eq!(path_of(&uri).as_deref(), Some(path));
        for none in [
            "untitled:Untitled-1",
            "file:///a%2",
            "file:///%FF",
            "file://",
        ] {
            assert_eq!(path_of(none), None, "{none}");
        }
    }
}

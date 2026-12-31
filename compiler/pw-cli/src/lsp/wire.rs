//! What carries the protocol's messages: each a JSON text behind its length.

use std::io::{BufRead, Error, ErrorKind, Read, Result, Write};

/// The next message's bytes; none where the input ends between two. Without a
/// length that can be read there is no telling where the next one begins, so
/// that is an error, and the end of the connection.
pub fn read(input: &mut impl BufRead) -> Result<Option<Vec<u8>>> {
    let mut length = None;
    let mut begun = false;
    loop {
        let mut line = String::new();
        if input.read_line(&mut line)? == 0 {
            return match begun {
                true => Err(ErrorKind::UnexpectedEof.into()),
                false => Ok(None),
            };
        }
        begun = true;
        let line = line.trim_end();
        if line.is_empty() {
            break;
        }
        if let Some((name, value)) = line.split_once(':')
            && name.eq_ignore_ascii_case("Content-Length")
        {
            length = value.trim().parse::<u64>().ok();
        }
    }
    let length =
        length.ok_or_else(|| Error::new(ErrorKind::InvalidData, "a message with no length"))?;
    let mut body = Vec::new();
    input.take(length).read_to_end(&mut body)?;
    match body.len() as u64 == length {
        true => Ok(Some(body)),
        false => Err(ErrorKind::UnexpectedEof.into()),
    }
}

pub fn write(output: &mut impl Write, message: &serde_json::Value) -> Result<()> {
    let body = message.to_string();
    write!(output, "Content-Length: {}\r\n\r\n{body}", body.len())?;
    output.flush()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_are_told_apart_by_their_lengths() {
        // A length is of bytes, and a header's name is in any case.
        let sent = "Content-Length: 4\r\n\r\n\"é\"content-length:2\r\nContent-Type: x\r\n\r\n{}";
        let mut input = sent.as_bytes();
        assert_eq!(read(&mut input).ok(), Some(Some("\"é\"".into())));
        assert_eq!(read(&mut input).ok(), Some(Some("{}".into())));
        assert_eq!(read(&mut input).ok(), Some(None));
    }

    #[test]
    fn what_cannot_be_told_apart_is_an_error() {
        for sent in [
            "Content-Type: x\r\n\r\n{}",
            "Content-Length: many\r\n\r\n{}",
            "Content-Length: 3\r\n\r\n{}",
            "Content-Length: 2\r\n",
        ] {
            assert!(read(&mut sent.as_bytes()).is_err(), "{sent:?}");
        }
    }
}

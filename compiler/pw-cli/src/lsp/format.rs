//! A file as `pw fmt` writes it (ADR-0459).

use serde_json::{Value, json};

use super::text::range;

/// The one edit that makes `text` what `pw fmt` writes; none where it is that
/// already. `None` for a text that does not parse, which `pw fmt` refuses and
/// whose findings say why.
pub fn edits(text: &str) -> Result<Option<Vec<Value>>, String> {
    if !pw_syntax::parse_tree(text).ok() {
        return Ok(None);
    }
    rewritten(text, &pw_syntax::format_source(text)).map(Some)
}

/// `text` replaced by `out`, where the two say the same (ADR-0276).
fn rewritten(text: &str, out: &str) -> Result<Vec<Value>, String> {
    if out == text {
        return Ok(Vec::new());
    }
    pw_syntax::meaning_kept(text, out).map_err(|why| {
        format!(
            "formatting it would change what it says, at {why}: this is a bug in `pw fmt`, \
             and the file is left as written"
        )
    })?;
    Ok(vec![
        json!({ "range": range(text, &(0..text.len())), "newText": out }),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_that_would_say_something_else_is_not_written() {
        let text = "module a\nfn one() -> Int !{} { 1 }\n";
        let other = "module a\n\nfn one() -> Int !{} {\n    2\n}\n";
        let refused = rewritten(text, other);
        assert!(refused.is_err_and(|why| why.contains("a bug in `pw fmt`")));
        let kept = rewritten(text, &other.replace('2', "1"));
        assert_eq!(kept.map(|edits| edits.len()), Ok(1));
        assert_eq!(rewritten(text, text), Ok(Vec::new()));
    }
}

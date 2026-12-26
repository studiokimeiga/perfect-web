//! **What a browser is told is what the terminal prints** (ADR-0448): every
//! refused example of the guide with its output recorded, checked by this
//! crate and compared byte for byte. `compiler/pw-cli/tests/guide.rs` holds
//! the same blocks to the `pw` binary, so the two agree through them.

use pw_playground::check;

/// Each refused example of `docs/guide/*.md` and its recorded output.
fn recorded() -> Vec<(String, String, String)> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/guide");
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir).expect("docs/guide") {
        let path = entry.expect("entry").path();
        if path.extension().is_none_or(|x| x != "md") {
            continue;
        }
        let page = path
            .file_name()
            .expect("a name")
            .to_string_lossy()
            .to_string();
        let text = std::fs::read_to_string(&path).expect("read");
        let mut refused: Option<String> = None;
        let mut block: Option<(String, String)> = None;
        for line in text.lines() {
            match (&mut block, line.strip_prefix("```")) {
                (None, Some(info)) => block = Some((info.to_string(), String::new())),
                (Some((info, body)), Some("")) => {
                    if info.starts_with("pw fails=") {
                        refused = Some(body.clone());
                    } else if info == "text pw-check" {
                        // The output of an edit (`diff fails=..`) is held to
                        // this compiler by the site's own tests, which make
                        // the edit as the site does.
                        if let Some(program) = refused.take() {
                            out.push((page.clone(), program, body.clone()));
                        }
                    } else {
                        refused = None;
                    }
                    block = None;
                }
                (Some((_, body)), _) => {
                    body.push_str(line);
                    body.push('\n');
                }
                (None, None) => {}
            }
        }
    }
    out
}

#[test]
fn each_recorded_refusal_is_printed_as_the_terminal_prints_it() {
    let recorded = recorded();
    assert!(recorded.len() >= 3, "the guide records its refusals");
    for (page, program, output) in recorded {
        let answer = check(&program, None, &|_| None);
        assert!(!answer.ok, "{page}: {program}");
        assert_eq!(answer.printed.trim_end(), output.trim_end(), "{page}");
        for f in &answer.findings {
            assert!(
                output.contains(&format!("[{}]", f.code)),
                "{page}: {}",
                f.code
            );
            assert!(f.start < f.end, "{page}: {} marks nothing", f.code);
        }
    }
}

//! **An attribute's value is the same in either quotes** (ADR-0464).
//!
//! HTML takes `'..'` as it takes `".."`. Each rule took an attribute's quotes
//! off for itself, and until 2026-12-27 some knew the double ones alone.
//! `<a href='/nowhere'>` was no link to the check of dead links, a form sent
//! to `'/nowhere'` was no form of this site's, and
//! `<set attributeName='href' to={id}>` gave a link an address a reader chose,
//! past the check its own attribute gets.

use pw_core::check::check_sources;

/// What is refused of the last of `program`, with each quote written `"`.
fn refused(program: &[(String, String)]) -> Vec<(String, usize, String)> {
    let mut found: Vec<_> = check_sources(program)
        .into_iter()
        .filter(|(name, _)| *name == program[program.len() - 1].0)
        .flat_map(|(_, ds)| ds)
        .map(|d| {
            let message = d.message.replace('\'', "\"");
            (d.code.to_string(), d.primary_span.start, message)
        })
        .collect();
    found.sort();
    found
}

/// `src` with every attribute's value, `name=".."`, in single quotes, and how
/// many there were. One that holds a quote of either kind is left.
fn single(src: &str) -> (String, usize) {
    let (mut out, mut rest, mut changed) = (String::new(), src, 0);
    while let Some(at) = rest.find("=\"") {
        let named = rest[..at].ends_with(|c: char| c.is_ascii_alphanumeric());
        let value = &rest[at + 2..];
        let end = value.find(['"', '\'', '\n']).unwrap_or(value.len());
        if named && value[end..].starts_with('"') {
            out += &format!("{}='{}'", &rest[..at], &value[..end]);
            rest = &value[end + 1..];
            changed += 1;
        } else {
            out += &rest[..at + 2];
            rest = value;
        }
    }
    (out + rest, changed)
}

fn page(markup: &str) -> Vec<(String, String)> {
    let src = format!(
        "module t\n\npage Home() {{\n    route \"/\"\n    signal id: String = \"\"\n    \
         view {{\n        <title>Home</title>\n        {markup}\n    }}\n}}\n"
    );
    vec![("t.pw".to_string(), src)]
}

/// A rule about an attribute that is written as text, and what it refuses.
#[test]
fn a_rule_reads_an_attribute_in_either_quotes() {
    for (code, markup) in [
        ("PW5009", r#"<a href="/nowhere">x</a>"#),
        ("PW5009", r#"<a href="/nowhere/{id}">x</a>"#),
        (
            "PW5041",
            r#"<form action="/nowhere" method="post"><button>Go</button></form>"#,
        ),
        ("PW5023", r#"<a href="javascript:go()">x</a>"#),
        (
            "PW5024",
            r#"<svg><set attributeName="href" to="/a" /></svg>"#,
        ),
        (
            "PW5024",
            r#"<svg><animate attributeName="onclick" values={id} /></svg>"#,
        ),
        (
            "PW5052",
            r#"<iframe title="a" src="https://a.example/"></iframe>"#,
        ),
        ("PW5052", r#"<img alt="" src="https://a.example/{id}" />"#),
    ] {
        let double = page(markup);
        let found = refused(&double);
        let codes: Vec<&str> = found.iter().map(|(code, ..)| code.as_str()).collect();
        assert_eq!(codes, [code], "{markup}\n{found:#?}");
        let (src, changed) = single(&double[0].1);
        assert!(changed > 0, "{markup}");
        assert_eq!(refused(&[("t.pw".to_string(), src)]), found, "{markup}");
    }
}

/// **The repository's own programs are told the same in either quotes**: each
/// that is refused, and each it takes, with the platform's modules.
#[test]
fn every_program_is_told_the_same_in_either_quotes() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let sources = |dir: &str| {
        let mut out: Vec<(String, String)> = std::fs::read_dir(root.join(dir))
            .expect(dir)
            .map(|e| e.expect("an entry").path())
            .filter(|p| p.extension().is_some_and(|x| x == "pw"))
            .map(|p| {
                let name = p.file_name().expect("a name").to_string_lossy().to_string();
                (name, std::fs::read_to_string(&p).expect("read"))
            })
            .collect();
        out.sort();
        out
    };
    let mut library = sources("packages/pw-std");
    library.extend(sources("packages/pw-platform-web"));
    let (mut programs, mut said) = (0, 0);
    for dir in ["examples/rejected", "examples/accepted"] {
        for (name, src) in sources(dir) {
            let (other, changed) = single(&src);
            if changed == 0 {
                continue;
            }
            let program = |src: String| {
                let mut all = library.clone();
                all.push((name.clone(), src));
                all
            };
            let found = refused(&program(src));
            assert_eq!(refused(&program(other)), found, "{name}");
            programs += 1;
            said += found.len();
        }
    }
    assert!(
        programs > 40 && said > 40,
        "{programs} programs, {said} refusals"
    );
}

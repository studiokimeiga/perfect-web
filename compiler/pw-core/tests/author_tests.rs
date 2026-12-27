//! **What a `test` is held to** (ADR-0465): it expects something, in its own
//! body, and its sentence is one test's. A test that checks nothing would pass
//! whatever the program does, so each is refused where it is written.
//!
//! What a run of one tells is `compiler/pw-cli/tests/author_tests.rs`'s.

use pw_core::check::check_sources;

/// The standard packages, then `src` as `m.pw`.
fn program(src: &str) -> Vec<(String, String)> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut sources = Vec::new();
    for dir in ["packages/pw-std", "packages/pw-platform-web"] {
        let mut paths: Vec<std::path::PathBuf> = std::fs::read_dir(root.join(dir))
            .expect("dir")
            .map(|e| e.expect("entry").path())
            .filter(|p| p.extension().is_some_and(|x| x == "pw"))
            .collect();
        paths.sort();
        for p in paths {
            sources.push((
                p.display().to_string(),
                std::fs::read_to_string(&p).expect("read"),
            ));
        }
    }
    sources.push(("m.pw".to_string(), src.to_string()));
    sources
}

/// Each error in `m.pw`: its code, its reason, and the text it is at.
fn errors(src: &str) -> Vec<(&'static str, &'static str, String)> {
    assert!(pw_syntax::parse_tree(src).ok(), "it parses: {src}");
    check_sources(&program(src))
        .into_iter()
        .filter(|(path, _)| path == "m.pw")
        .flat_map(|(_, ds)| ds)
        .filter(|d| d.is_error())
        .map(|d| (d.code, d.reason, src[d.primary_span.clone()].to_string()))
        .collect()
}

const ONE: &str = "module m\n\nimport List\n\nfn one() -> Int !{} { 1 }\n\n";

fn with(tests: &str) -> String {
    format!("{ONE}{tests}")
}

#[test]
fn a_test_that_expects_something_is_clean() {
    for tests in [
        "test \"one is one\" {\n    expect one() == 1\n}\n",
        // In a branch, or a loop, it is still the test's own.
        "test \"each is one\" {\n    for n in [one(), one()] {\n        expect n == 1\n    }\n}\n",
        "test \"if it is one\" {\n    if one() == 1 {\n        expect one() < 2\n    } else {\n        expect one() > 1\n    }\n}\n",
        // What it compares may be computed with a function value.
        "test \"all are two\" {\n    expect List.map([1, 1], n => n + one()) == [2, 2]\n}\n",
    ] {
        assert_eq!(errors(&with(tests)), [], "{tests}");
    }
}

#[test]
fn a_test_that_expects_nothing_is_refused_at_its_name() {
    let src = with("test \"one is one\" {\n    let n = one()\n}\n");
    assert_eq!(
        errors(&src),
        [("PW7101", "nothing_expected", "\"one is one\"".to_string())]
    );
}

#[test]
fn an_expect_in_a_function_value_is_refused_and_counts_for_the_test() {
    let src =
        with("test \"each is one\" {\n    let all = List.map([one()], n => expect n == 1)\n}\n");
    let found = errors(&src);
    assert_eq!(found.len(), 1, "one mistake is said once: {found:?}");
    assert_eq!(found[0].0, "PW7102");
    assert!(found[0].2.starts_with("expect n == 1"), "{found:?}");
}

#[test]
fn a_sentence_is_one_tests() {
    let one = "test \"one is one\" {\n    expect one() == 1\n}\n";
    let src = with(&format!("{one}\n{one}"));
    let found = errors(&src);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(
        (found[0].0, found[0].1),
        ("PW7103", "two_tests_of_one_name")
    );
    // The control: another sentence.
    let other = one.replace("one is one", "it is one");
    assert_eq!(errors(&with(&format!("{one}\n{other}"))), []);
}

#[test]
fn what_is_expected_holds_or_does_not() {
    // `expect` takes a `Bool`, as an `if` does, so a value left uncompared is
    // refused rather than taken for a pass.
    let found = errors(&with("test \"one\" {\n    expect one()\n}\n"));
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!((found[0].0, found[0].2.as_str()), ("PW0609", "one()"));
}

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

/// A value the test works out and drops is one it does not hold the program
/// to: `one() == 2` on a line of its own passed, whatever `one` answered.
#[test]
fn a_bool_a_test_works_out_and_drops_is_refused() {
    let dropped = |body: &str, at: &str| {
        let src = with(&format!("test \"one\" {{\n    {body}\n}}\n"));
        let found = errors(&src);
        assert_eq!(
            found,
            [("PW7106", "a_bool_dropped", at.to_string())],
            "{src}"
        );
    };
    for (body, at) in [
        ("expect one() == 1; one() == 2", "one() == 2"),
        ("one() == 2\n    expect one() == 1", "one() == 2"),
        ("expect one() == 1\n    true", "true"),
        ("expect one() == 1\n    !(one() == 1)", "!(one() == 1)"),
        // In a branch, a loop and an arm, and before a block's value.
        (
            "expect one() == 1\n    if one() == 1 {\n        one() == 2\n    }",
            "one() == 2",
        ),
        (
            "for n in [1] {\n        expect n == 1\n        n == 2\n    }",
            "n == 2",
        ),
        (
            "match Some(1) {\n        Some(n) => n == 2,\n        None => expect 1 == 2,\n    }",
            "n == 2",
        ),
        (
            "let n = {\n        one() == 2\n        one()\n    }\n    expect n == 1",
            "one() == 2",
        ),
        (
            "expect List.map([1], n => {\n        n == 2\n        n\n    }) == [1]",
            "n == 2",
        ),
    ] {
        dropped(body, at);
    }
    // The control: a `Bool` that is used, one given to no name on purpose,
    // and a value that says nothing of what holds.
    for body in [
        "let same = one() == 1\n    expect same",
        "let _ = one() == 2\n    expect one() == 1",
        "expect if one() == 1 {\n        one() == 1\n    } else {\n        false\n    }",
        "expect List.filter([1, 2], n => n == 2) == [2]",
        "one()\n    expect one() == 1",
    ] {
        let src = with(&format!("test \"one\" {{\n    {body}\n}}\n"));
        assert_eq!(errors(&src), [], "{src}");
    }
}

/// Outside a test, a dropped value is what it was: this rule is a test's.
#[test]
fn a_function_may_drop_a_bool() {
    let src = with("fn two() -> Int !{} {\n    one() == 1\n    2\n}\n");
    assert_eq!(errors(&src), []);
}

/// `?` leaves the function it is in with its failure, and a test answers
/// nothing: it compiled to no test, in words about a function `run`.
#[test]
fn a_test_has_no_answer_to_leave_with() {
    let half =
        "fn half(n: Int) -> Option<Int> !{} { if n % 2 == 0 { Some(n / 2) } else { None } }\n\n";
    for (body, at) in [
        ("let h = half(3)?\n    expect h == 2", "half(3)?"),
        ("expect half(4)? == 2", "half(4)?"),
    ] {
        let src = with(&format!("{half}test \"one\" {{\n    {body}\n}}\n"));
        assert_eq!(
            errors(&src),
            [("PW7106", "a_question_in_a_test", at.to_string())],
            "{src}"
        );
    }
    for body in [
        "return",
        "expect one() == 1\n    if one() == 1 {\n        return\n    }",
    ] {
        let src = with(&format!(
            "test \"one\" {{\n    expect one() == 1\n    {body}\n}}\n"
        ));
        assert_eq!(
            errors(&src),
            [("PW7106", "a_return_in_a_test", "return".to_string())],
            "{src}"
        );
    }
    // The control: the whole value, and a `?` in a function beside the test.
    let src = with(&format!(
        "{half}fn quarter(n: Int) -> Option<Int> !{{}} {{\n    let h = half(n)?\n    half(h)\n}}\n\ntest \"one\" {{\n    expect half(3) == None\n    expect quarter(8) == Some(2)\n}}\n"
    ));
    assert_eq!(errors(&src), []);
}

/// **What a build is made from has no test in it**: every producer is lent
/// the program this lends, so a signal, a loop and a function value written in
/// a test are not there to be compiled, whichever producer walks for them. Its
/// markup, and so a handler, is refused before any producer is asked.
#[test]
fn what_a_producer_is_given_has_no_test_in_it() {
    let src = with(
        "test \"a press counts\" {
    signal pressed: Int = 0
    for n in [1, 2] {
        expect List.map([n], m => m * 7919) == [n * 7919]
    }
}

fn after() -> Int !{} { 2 }
",
    );
    let units: Vec<_> = program(&src)
        .into_iter()
        .map(|(path, src)| {
            let parsed = pw_syntax::parse_tree(&src);
            assert!(parsed.ok(), "{path}");
            pw_core::check::Unit {
                hir: pw_core::lower::lower_file(&src, &parsed.green),
                path,
                src,
            }
        })
        .collect();
    let written = &units.last().expect("m.pw").hir;
    let names = |hir: &pw_core::hir::Hir| -> Vec<String> {
        hir.all_decls().map(|(_, d)| d.name.clone()).collect()
    };
    assert!(names(written).contains(&"a press counts".to_string()));
    let given = pw_core::program::with_semantic_program(&units, |checked| {
        let hir = *checked.context().hirs.last().expect("m.pw");
        // By every way to it: the declarations, and the module's own list.
        let listed: Vec<String> = hir
            .modules
            .iter()
            .flat_map(|(_, m, _)| m.decls.iter().map(|d| hir.decl(*d).name.clone()))
            .collect();
        assert_eq!(listed, names(hir));
        // What is left is what it was, by the same id.
        for (id, d) in hir.all_decls() {
            assert_eq!(d.name, written.decl(id).name);
            assert_eq!(d.body, written.decl(id).body);
        }
        // Nor by the bodies themselves: what a test held is in none of them.
        let left: Vec<_> = hir.all_decls().map(|(id, _)| id).collect();
        let of_a_test = |hir: &pw_core::hir::Hir| -> usize {
            let bodies = hir.bodies.iter().map(|(_, body, _)| body);
            let others = bodies.filter(|body| !left.contains(&body.owner));
            others.map(|body| body.walk().len() - 1).sum()
        };
        assert!(of_a_test(written) > 0, "the control: the test's body");
        assert_eq!(of_a_test(hir), 0);
        names(hir)
    })
    .unwrap_or_else(|ds| panic!("it checks: {ds:?}"));
    let mut left = names(written);
    left.retain(|name| name != "a press counts");
    assert_eq!(given, left);
}

/// **A test holds no markup** (ADR-0472), as a function holds none: it is told
/// where it stands, and not by a run that could not run it. A view of its own
/// would be no test's to look at, so it is told to leave it out.
#[test]
fn markup_in_a_test_is_refused_where_it_is() {
    let press = "<p><button type=\"button\" on:press={() => ()}>x</button></p>";
    let compared = "<p class=\"a\">{one()}</p> == <p>1 = 1</p>";
    for (body, code, markup) in [
        ("let shown = <p>a</p>", "PW5055", "<p>a</p>"),
        ("<p>a</p>", "PW5055", "<p>a</p>"),
        (&format!("let shown = {press}"), "PW5055", press),
        (
            "expect <p class=\"a\">b</p>",
            "PW5055",
            "<p class=\"a\">b</p>",
        ),
        (
            "expect {#if one() == 1}<p>a</p>{/if}",
            "PW5055",
            "{#if one() == 1}<p>a</p>{/if}",
        ),
        (&format!("expect {compared}"), "PW5047", compared),
    ] {
        let src = with(&format!(
            "test \"one\" {{\n    {body}\n    expect 1 == 1\n}}\n"
        ));
        let told = errors(&src);
        assert_eq!(told.len(), 1, "{body}: {told:?}");
        assert_eq!((told[0].0, told[0].2.as_str()), (code, markup), "{body}");
        let told = check_sources(&program(&src)).into_iter();
        let help: Vec<String> = told
            .flat_map(|(_, ds)| ds.into_iter().flat_map(|d| d.repairs))
            .map(|r| r.description)
            .collect();
        assert_eq!(help, ["leave it out: a test runs functions, and no page"]);
    }
}

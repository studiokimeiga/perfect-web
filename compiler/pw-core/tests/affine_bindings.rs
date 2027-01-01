//! **The affine rule follows bindings, not names** (ADR-0080).
//!
//! PW2005 counts, on every path, how many times a transaction is ended
//! (ADR-0045). Until 2026-09-26 a use of it was any name spelled like it:
//! - an outer `tx` never ended passed, where each branch ended an inner `tx`;
//! - an outer and an inner `tx`, each ended once, were refused as the outer
//!   ended twice, and so was a lambda whose own parameter is named `tx`;
//! - `let end = Database.rollback` then `end(tx)` counted nothing, so ending
//!   it that way once was refused, and twice, with `Database.rollback(tx)`
//!   after, passed.
//!
//! A local bound to a declaration is that declaration where it is called; a
//! transaction given to any other function value may be ended there, where
//! nothing counts, and is refused. Each test states one case, with a control.

use pw_core::check::check_sources;

fn program(src: &str) -> Vec<(String, String)> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut out = Vec::new();
    for d in [
        "packages/pw-std",
        "packages/pw-platform-web",
        "examples/lib",
    ] {
        let mut paths: Vec<std::path::PathBuf> = std::fs::read_dir(root.join(d))
            .unwrap_or_else(|e| panic!("{d}: {e}"))
            .map(|e| e.expect("entry").path())
            .filter(|p| p.extension().is_some_and(|x| x == "pw"))
            .collect();
        paths.sort();
        for p in paths {
            out.push((
                p.display().to_string(),
                std::fs::read_to_string(&p).expect("read"),
            ));
        }
    }
    out.push((
        "domain.pw".to_string(),
        std::fs::read_to_string(root.join("examples/domain.pw")).expect("domain.pw"),
    ));
    out.push(("t.pw".to_string(), src.to_string()));
    out
}

fn command(body: &str) -> String {
    format!(
        "module t\n\nimport Carts\nimport Database\nimport context.{{ current_session }}\n\
         import domain.{{ CartError }}\n\n\
         command c(flag: Bool) -> Result<(), CartError>\n    requires SignedIn\n{{\n{body}\n}}\n"
    )
}

fn reported(body: &str) -> Vec<String> {
    check_sources(&program(&command(body)))
        .into_iter()
        .filter(|(n, _)| n == "t.pw")
        .flat_map(|(_, ds)| ds.into_iter().map(|d| format!("{} {}", d.code, d.message)))
        .collect()
}

fn refused(body: &str, says: &str) {
    let found = reported(body);
    assert_eq!(found.len(), 1, "{body}: {found:#?}");
    assert!(
        found[0].starts_with("PW2005") && found[0].contains(says),
        "{body}: {found:#?}"
    );
}

fn clean(body: &str) {
    let found = reported(body);
    assert!(found.is_empty(), "{body}: {found:#?}");
}

// The rollback's `Result` is discarded by name: a branch that is a statement
// uses nothing its last value holds (ADR-0099).
const INNER: &str =
    "        let tx = Database.begin()\n        let _rolled_back = Database.rollback(tx)";

#[test]
fn an_inner_transaction_does_not_end_an_outer_one() {
    refused(
        &format!(
            "    let tx = Database.begin()\n    if flag {{\n{INNER}\n    }} else {{\n{INNER}\n    }}\n    Ok(())"
        ),
        "is not consumed on every path",
    );
    // Each ended once.
    clean(&format!(
        "    let tx = Database.begin()\n    if flag {{\n{INNER}\n    }}\n    Database.rollback(tx)"
    ));
}

#[test]
fn a_lambdas_own_name_is_not_the_transaction() {
    clean(
        "    let tx = Database.begin()\n    let f = (tx) => Database.rollback(tx)\n    Database.rollback(tx)",
    );
    // The transaction itself, ended inside a function value, is refused.
    refused(
        "    let tx = Database.begin()\n    let f = () => Database.rollback(tx)\n    Database.rollback(tx)",
        "inside a loop or a function value",
    );
}

#[test]
fn a_local_bound_to_a_release_is_that_release() {
    clean("    let tx = Database.begin()\n    let end = Database.rollback\n    end(tx)");
    // The first rollback's `Result` discarded by name, as `INNER`'s is: a call
    // through `end` is typed since ADR-0351 (the generic-effects track), and
    // one dropped as a statement is PW0618's, which the call's untyped result
    // hid until then.
    refused(
        "    let tx = Database.begin()\n    let end = Database.rollback\n    let _ended = end(tx)\n    Database.rollback(tx)",
        "is released twice on one path",
    );
}

#[test]
fn a_transaction_given_to_a_function_value_is_refused() {
    refused(
        "    let tx = Database.begin()\n    let f = (t) => Database.rollback(t)\n    f(tx)",
        "is given to `f`, a function value, which may release it",
    );
    refused(
        "    let tx = Database.begin()\n    let end = if flag { Database.rollback } else { Database.commit }\n    end(tx)",
        "is given to `end`, a function value",
    );
    // A binding that may be reassigned holds whatever was assigned last.
    refused(
        "    let tx = Database.begin()\n    let mut end = Database.rollback\n    end = Database.commit\n    end(tx)",
        "is given to `end`, a function value",
    );
}

/// **`tx.ended` runs `ended(tx)`** (ADR-0048). Until 2026-12-31 what ends a transaction, and what
/// opens one, was counted of a call alone: a transaction read from `s.opened` and never ended
/// passed, one ended by `tx.ended` and again by `tx.commit()` passed, and one ended by `tx.ended`
/// alone was refused. Each is asked three ways, and told the same.
#[test]
fn a_member_read_opens_and_ends_as_its_call_does() {
    const OPENS: &str = "type S = S { n: Int }\n\n\
        fn opened(s: S) -> DatabaseTransaction\n    \
        !{ database.transaction, resource.acquire<DatabaseTransaction> }\n{\n    \
        let tx = Database.begin()\n    tx\n}\n\n\
        fn ended(tx: DatabaseTransaction) -> Result<(), CartError>\n    \
        !{ database.transaction, resource.release<DatabaseTransaction> }\n\
        { Database.commit(tx) }\n\n\
        fn seen(tx: DatabaseTransaction) -> Int !{} { 3 }\n\n";
    let told = |body: &str| -> Vec<String> {
        let src = command(body)
            .replace("CartError }", "CartError, DatabaseTransaction }")
            .replace("command c(flag: Bool)", &format!("{OPENS}command c(s: S)"));
        let all = check_sources(&program(&src)).into_iter();
        all.filter(|(n, _)| n == "t.pw")
            .flat_map(|(_, found)| found)
            .map(|d| format!("{} {}", d.code, d.message))
            .collect()
    };
    let call = |f: &str, v: &str| format!("{f}({v})");
    let read = |f: &str, v: &str| format!("{v}.{f}");
    let sent = |f: &str, v: &str| format!("{v}.{f}()");
    let ways: [&dyn Fn(&str, &str) -> String; 3] = [&call, &read, &sent];
    let begun = "    let tx = Database.begin()\n";
    for run in ways {
        let (opened, ended) = (run("opened", "s"), run("ended", "tx"));
        for (body, says) in [
            (
                format!("    let tx = {opened}\n    Ok(())"),
                "`tx: DatabaseTransaction` is not consumed on every path",
            ),
            (
                format!("    {opened}\n    Ok(())"),
                "is acquired, and its statement drops it",
            ),
            (
                format!("    let n = {}\n    Ok(())", run("seen", &opened)),
                "which does not release it",
            ),
            (
                format!("{begun}    let _a = {ended}\n    tx.commit()"),
                "is released twice on one path",
            ),
            (
                format!("{begun}    let _a = tx.commit()\n    {ended}"),
                "is released twice on one path",
            ),
            (
                format!("{begun}    if s.n > 1 {{\n Ok(())\n }} else {{\n {ended}\n }}"),
                "is not consumed on every path",
            ),
            (
                format!("{begun}    for i in [1, 2] {{\n let _a = {ended}\n }}\n    Ok(())"),
                "inside a loop or a function value",
            ),
        ] {
            let found = told(&body);
            assert_eq!(found.len(), 1, "{body}: {found:#?}");
            assert!(
                found[0].starts_with("PW2005") && found[0].contains(says),
                "{body}: {found:#?}"
            );
        }
        for right in [
            format!("    let tx = {opened}\n    {ended}"),
            format!("    {}", run("ended", &opened)),
            format!("{begun}    let _a = {ended}?\n    Ok(())"),
            format!("{begun}    if s.n > 1 {{\n tx.commit()\n }} else {{\n {ended}\n }}"),
            format!("{begun}    let _n = {}\n    {ended}", run("seen", "tx")),
        ] {
            assert_eq!(told(&right), Vec::<String>::new(), "{right}");
        }
    }
}

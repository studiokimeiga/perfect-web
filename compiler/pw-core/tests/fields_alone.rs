//! **A field given alone is the value of its name** (ADR-0467).
//!
//! `Said { token }` was a field with no value of its own, and each check that
//! reads a record's values had to know it by itself. The label check and the
//! resource check did not: a secret given so was logged in public, and a
//! resource left the scope that acquired it. A page's backend did not either,
//! and refused `d(Dog { age })` in a handler, saying `age` was not bound.
//!
//! So each program here is written both ways, and both say the same.

use pw_core::check::check_sources;

fn files() -> Vec<(String, String)> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut out = Vec::new();
    for dir in [
        "packages/pw-std",
        "packages/pw-platform-web",
        "examples/lib",
    ] {
        let mut paths: Vec<std::path::PathBuf> = std::fs::read_dir(root.join(dir))
            .expect(dir)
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
    let domain = std::fs::read_to_string(root.join("examples/domain.pw")).expect("domain.pw");
    out.push(("domain.pw".to_string(), domain));
    out
}

/// What is said of a program: each code and message.
fn said(src: &str) -> Vec<(String, String)> {
    let mut all = files();
    all.push(("t.pw".to_string(), src.to_string()));
    check_sources(&all)
        .into_iter()
        .filter(|(n, _)| n == "t.pw")
        .flat_map(|(_, ds)| ds)
        .map(|d| (d.code.to_string(), d.message.clone()))
        .collect()
}

/// `FIELD` in `src` written both ways: the same is said of each, by these
/// codes.
fn both_ways(src: &str, field: &str, codes: &[&str]) {
    let alone = said(&src.replace("FIELD", field));
    let named = said(&src.replace("FIELD", &format!("{field}: {field}")));
    assert_eq!(alone, named, "{src}");
    let got: Vec<&str> = alone.iter().map(|(c, _)| c.as_str()).collect();
    assert_eq!(got, codes, "{src}\n{alone:#?}");
}

const SECRETS: &str = "module t

import log
import secrets
import capability.{ Payments, Public, Secret }

type Said = Said { token: Secret<Payments>, n: Int }
type Told = Told { n: Int, token: Secret<Payments> }

";

#[test]
fn a_secret_given_alone_is_a_secret() {
    for (record, codes) in [
        ("Said { FIELD, n: 1 }", ["PW5006"]),
        ("Told { n: 1, FIELD }", ["PW5006"]),
    ] {
        both_ways(
            &format!(
                "{SECRETS}fn trace() -> () !{{ log<Public>, secret<Payments> }} {{
    let token = secrets.payments()
    log.public({record})
}}
"
            ),
            "token",
            &codes,
        );
    }
    // And through a function that gives it.
    both_ways(
        &format!(
            "{SECRETS}fn keys() -> Said !{{ secret<Payments> }} {{
    let token = secrets.payments()
    Said {{ FIELD, n: 1 }}
}}

fn trace() -> () !{{ log<Public>, secret<Payments> }} {{
    log.public(keys())
}}
"
        ),
        "token",
        &["PW5006"],
    );
}

/// A user's id is private as a secret is.
#[test]
fn a_users_id_given_alone_is_the_users() {
    let src = "module t

import log
import context.{ current_user }
import capability.{ UserId, id_of, Public }

type Seen = Seen { who: UserId, n: Int }

fn trace() -> () !{ log<Public>, session.read } {
    let who = id_of(current_user())
    log.public(Seen { FIELD, n: 1 })
}
";
    both_ways(src, "who", &["PW5006"]);
}

#[test]
fn a_resource_given_alone_is_the_resource() {
    let src = "module t

import Maps
import Maps.{ default_center }
import browser.{ MapHandle, MapError, ElementRef }

type Held = Held { handle: Result<MapHandle, MapError> }

let mut cached: Option<Held> = None

fn setup(container: ElementRef) -> ()
    !{ resource.acquire<MapHandle>, dom.mutate, layout.measure }
{
    use handle = Maps.create(container, default_center())
    cached = Some(Held { FIELD })
}
";
    both_ways(src, "handle", &["PW2005"]);
}

const DOGS: &str = "module t

type Dog = Dog { age: Int }

fn d(x: Dog) -> Int !{} { x.age }

";

/// Where a page computes it: from a signal and a parameter in a handler, from
/// a parameter in the markup, and in a list's row.
#[test]
fn a_page_builds_a_record_of_a_field_alone() {
    for page in [
        "page P() {
    signal age: Int = 0
    signal dog: Int = 1
    <button on:press={() => dog = d(Dog { FIELD })}>{dog}</button>
}
",
        "page P(age: Int) {
    signal dog: Int = 1
    <button on:press={() => dog = d(Dog { FIELD })}>{dog}</button>
}
",
        "view V(age: Int) {
    <p>{d(Dog { FIELD })}</p>
}
",
        "view V(ages: List<Int>) {
    {#each ages as age (age)}<p>{d(Dog { FIELD })}</p>{/each}
}
",
    ] {
        both_ways(&format!("{DOGS}{page}"), "age", &[]);
    }
}

/// One that names nothing is told as any name is.
#[test]
fn a_field_alone_that_names_nothing_is_told() {
    both_ways(
        &format!("{DOGS}fn f() -> Int !{{}} {{ d(Dog {{ FIELD }}) }}\n"),
        "age",
        &["PW0021"],
    );
}

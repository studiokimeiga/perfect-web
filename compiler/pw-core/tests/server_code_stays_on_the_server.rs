//! **What a command, a query or a resource does, it does on the server** (ADR-0058, amended
//! 2026-12-31).
//!
//! A page's handler that called a query was refused, and one that called a command inside a
//! function value was. Both were asked where a call names one. Held as a function value or
//! given to a list operation, neither was asked: `let g: fn(Int) -> .. = add` compiled the
//! command's body into the browser's file, ran it there and sent nothing, with no `requires`
//! asked. And a part that the browser computes and an optimistic value asked neither question
//! at all.
//!
//! What a browser runs is a `fn`. Each test states one way to name what is not, with its control.

use pw_core::check::{Unit, check_sources};
use pw_core::lower::lower_file;
use pw_syntax::parse_tree;

const DECLARED: &str = "module t\n\
    import List\n\n\
    opaque type InteractionId = String\n\
    type Shop = Shop { name: String, count: Int }\n\n\
    command add(q: Int) -> Result<Int, String>\n    requires Anyone\n    \
    idempotent_by InteractionId\n    invalidates Main()\n{ Ok(q + 41) }\n\n\
    command yes(q: Int) -> Bool\n    requires Anyone\n    idempotent_by InteractionId\n{ q > 1 }\n\n\
    query num(k: Int) -> Int !{}\n    freshness 5.minutes\n{ k + 77 }\n\n\
    query Main() -> Shop !{}\n    freshness 5.minutes\n{ Shop { name: \"a\", count: 2 } }\n\n\
    resource Held(k: Int) -> Int { k + 6 }\n\n\
    fn twice(q: Int) -> Int !{} { q * 2 }\n\
    fn with(s: Shop, count: Int) -> Shop !{} { Shop { name: s.name, count: count } }\n\
    fn asks() -> Int !{} { num(1) }\n\
    fn sends() -> Int !{} { tries(add, 1) }\n\
    fn maps() -> Int !{} { List.length(List.map([1, 2], num)) }\n\
    fn ap(f: fn(Int) -> Int, q: Int) -> Int !{} { f(q) }\n\
    fn tries(f: fn(Int) -> Result<Int, String>, q: Int) -> Int !{} \
    { match f(q) { Ok(a) => a, Err(_) => 0 } }\n\n";

/// What `pw check` tells of a program, and where it tells nothing, what the build refuses.
fn said(src: &str) -> Vec<String> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packages/pw-std");
    let mut sources: Vec<(String, String)> = std::fs::read_dir(&root)
        .expect("the standard library")
        .map(|f| f.expect("a file").path())
        .filter(|p| p.extension().is_some_and(|x| x == "pw"))
        .map(|p| {
            let text = std::fs::read_to_string(&p).expect("a library file");
            (p.display().to_string(), text)
        })
        .collect();
    sources.sort();
    sources.push(("t.pw".to_string(), src.to_string()));
    let told: Vec<String> = check_sources(&sources)
        .into_iter()
        .filter(|(name, _)| name == "t.pw")
        .flat_map(|(_, found)| found)
        .map(|d| format!("{} {}", d.code, d.message))
        .collect();
    if !told.is_empty() {
        return told;
    }
    let units: Vec<Unit> = sources
        .into_iter()
        .map(|(path, src)| Unit {
            path,
            hir: lower_file(&src, &parse_tree(&src).green),
            src,
        })
        .collect();
    pw_core::build::build(&units)
        .expect("what checks is built")
        .refusals()
}

/// A page whose markup is `markup`, which has a signal `n` and reads the query `Main`.
fn page(markup: &str) -> String {
    format!(
        "{DECLARED}page P() {{\n    route \"/p\"\n    signal n: Int = 0\n    \
         let shop = query Main()\n    view {{\n        <title>t</title>\n        <main>\n            \
         <button type=\"button\" on:press={{() => n = n + 1}}>{{n}}</button>\n            \
         <p>{{shop.count}}</p>\n            {markup}\n        </main>\n    }}\n}}\n"
    )
}

/// The page whose button does `work`.
fn pressed(work: &str) -> String {
    page(&format!(
        "<button type=\"button\" on:press={{() => {{\n                {work}\n            }}}}>go</button>"
    ))
}

fn builds(src: &str) {
    assert_eq!(said(src), Vec::<String>::new(), "{src}");
}

/// Refused, and each of `told` is said of it, once: a part that the browser computes is a
/// component that the host has too, and is one mistake.
fn refuses(src: &str, told: &[&str]) {
    let said = said(src);
    for each in told {
        let of_it = said.iter().filter(|s| s.contains(each)).count();
        assert_eq!(of_it, 1, "`{each}` of\n{src}\n{said:#?}");
    }
}

const A_COMMAND: &str = "a command's body run where it is named";
const A_QUERY: &str = "a query answered in the browser";

#[test]
fn a_command_is_not_held_as_a_function_value() {
    for work in [
        "let g: fn(Int) -> Result<Int, String> = add\n                n = tries(g, 3)",
        "n = tries(add, 3)",
        "let xs = List.map([1, 2], add)\n                n = List.length(xs)",
        "n = List.length(List.filter([1, 2], yes))",
        "let xs = [1, 2] |> List.map(add)\n                n = List.length(xs)",
    ] {
        refuses(&pressed(work), &[A_COMMAND]);
    }
    // Called in the handler's own body, it is sent.
    builds(&pressed("match add(3) { Ok(_) => n = 1, Err(_) => n = 2 }"));
    // And a function is held.
    builds(&pressed(
        "let g: fn(Int) -> Int = twice\n                n = g(3) + ap(twice, 1)",
    ));
    builds(&pressed("n = List.length(List.map([1, 2], twice))"));
}

/// Nor on the server, where its body would run with no `requires` asked, nothing invalidated
/// and no event told: PW0339 says so of a call.
#[test]
fn a_command_held_on_the_server_is_not_run_there() {
    let read = |body: &str| {
        format!("{DECLARED}query Z() -> Int !{{}}\n    freshness 5.minutes\n{{ {body} }}\n")
    };
    refuses(&read("tries(add, 1)"), &[A_COMMAND]);
    refuses(&read("List.length(List.map([1, 2], add))"), &[A_COMMAND]);
    refuses(
        &read("match add(1) { Ok(a) => a, Err(_) => 0 }"),
        &["PW0339"],
    );
    // What answers on the server is a function there.
    builds(&read("ap(num, 1) + List.length(List.map([1, 2], num))"));
    builds(&read("ap(twice, 1) + num(1)"));
}

#[test]
fn a_handler_answers_no_query() {
    for work in [
        "n = num(1)",
        "n = asks()",
        "let g: fn(Int) -> Int = num\n                n = g(1)",
        "n = ap(num, 1)",
        "n = List.length(List.map([1, 2], num))",
    ] {
        refuses(&pressed(work), &[A_QUERY, "`num`"]);
    }
}

#[test]
fn a_part_the_browser_computes_answers_no_query() {
    for markup in [
        "<p>{n + num(1)}</p>",
        "<p>{n + asks()}</p>",
        "<p>{n + maps()}</p>",
        "{#if n > num(1)}<p>a</p>{/if}",
        "<p title={if n > num(1) { \"a\" } else { \"b\" }}>a</p>",
    ] {
        refuses(&page(markup), &[A_QUERY, "`num`"]);
    }
    // Named there and not called, it is told where the name is.
    refuses(
        &page("<p>{n + ap(num, 1)}</p>"),
        &["PW0629 `num` is a query"],
    );
    builds(&page("<p>{n + twice(1)}</p>"));
    builds(&page("{#if n > twice(1)}<p>a</p>{/if}"));
    // One the server computes, from what it read.
    builds(&page("<p>{shop.count + num(1)}</p>"));
    refuses(&page("<p>{shop.count + sends()}</p>"), &[A_COMMAND]);
}

/// Nor does a step that takes what the device kept to its next version, which the browser
/// runs before it shows the value.
#[test]
fn a_step_between_kept_versions_answers_no_query() {
    let kept = |step: &str| {
        page("<p>{kept + n}</p>").replacen(
            "page P() {\n",
            &format!(
                "signal kept: Int = 0\n    storage  device \"t-kept\"\n    privacy  Device\n    \
                 conflict last_write_wins\n    version  2\n    migrate  from_1\n\n\
                 fn from_1(old: Int) -> Int !{{}} {{ {step} }}\n\npage P() {{\n    cache private\n"
            ),
            1,
        )
    };
    builds(&kept("twice(old)"));
    refuses(&kept("num(old)"), &[A_QUERY, "`num`"]);
    refuses(&kept("ap(num, old)"), &[A_QUERY, "`num`"]);
    refuses(&kept("tries(add, old)"), &[A_COMMAND]);
}

/// An optimistic value is the browser's, before the command is sent.
#[test]
fn an_optimistic_value_sends_and_answers_nothing() {
    let speculates = |count: &str| {
        page("<button type=\"button\" on:press={() => { match add(3) { Ok(_) => n = 1, Err(_) => n = 2 } }}>go</button>").replacen(
            "    invalidates Main()\n",
            &format!(
                "    invalidates Main()\n    \
                 optimistic Main() as s => with(s, {count})\n"
            ),
            1,
        )
    };
    builds(&speculates("twice(s.count + q)"));
    refuses(&speculates("num(q)"), &[A_QUERY, "`num`"]);
    refuses(&speculates("ap(num, q)"), &[A_QUERY, "`num`"]);
    refuses(
        &speculates("match add(q) { Ok(_) => 1, Err(_) => 0 }"),
        &["`add`"],
    );
    refuses(&speculates("tries(add, q)"), &[A_COMMAND]);
}

/// A resource is held by the server for a request: none of its body is the browser's.
#[test]
fn a_resource_is_not_held_by_a_handler() {
    refuses(&pressed("n = Held(1)"), &["`Held`"]);
    refuses(&pressed("n = ap(Held, 1)"), &["`Held`"]);
}

/// **Nor is what one acquires left out.** A resource's `acquire` and `release` are clauses, and its
/// own lines are all that were compiled where the server called it: the page showed `k + 6`, and
/// nothing was acquired.
#[test]
fn a_resource_that_acquires_is_not_called_for_its_own_lines() {
    let says = "nothing acquires and releases `Held` where it is called";
    let calls = |resource: &str, body: &str| {
        let held = "resource Held(k: Int) -> Int { k + 6 }";
        let src =
            format!("{DECLARED}query Z() -> Int !{{}}\n    freshness 5.minutes\n{{ {body} }}\n");
        src.replace(held, resource)
    };
    for resource in [
        "resource Held(k: Int) -> Int {\n    acquire { twice(k) }\n    k + 6\n}",
        "resource Held(k: Int) -> Int {\n    acquire { twice(k) }\n    release(h) { twice(h) }\n    k + 6\n}",
        "resource Held(k: Int) -> Int {\n    release(h) { twice(h) }\n    k + 6\n}",
        "resource Held(k: Int) -> Int {\n    acquire { twice(k) }\n}",
    ] {
        refuses(&calls(resource, "Held(1)"), &[says]);
        refuses(&calls(resource, "ap(Held, 1)"), &[says]);
        refuses(
            &calls(resource, "List.length(List.map([1], Held))"),
            &[says],
        );
    }
    // Control: one that has neither is its lines.
    for body in ["Held(1)", "ap(Held, 1)", "List.length(List.map([1], Held))"] {
        builds(&calls("resource Held(k: Int) -> Int { k + 6 }", body));
        builds(&calls(
            "resource Held(k: Int) -> Int {\n    let z = k\n    z + 6\n}",
            body,
        ));
    }
}

/// And a materialization runs when the materializer says, as PW0027 says of a call.
#[test]
fn a_materialization_is_run_by_nothing_that_names_it() {
    let read = |body: &str| {
        format!(
            "{DECLARED}materialize Kept() -> Int\n    partition public\n{{ 7 }}\n\n\
             query Z() -> Int !{{}}\n    freshness 5.minutes\n{{ {body} }}\n"
        )
    };
    refuses(&read("Kept()"), &["PW0027"]);
    refuses(
        &read("calls(Kept)").replace(
            "fn asks()",
            "fn calls(f: fn() -> Int) -> Int !{} { f() }\nfn asks()",
        ),
        &["the materializer decides when `Kept` runs"],
    );
}

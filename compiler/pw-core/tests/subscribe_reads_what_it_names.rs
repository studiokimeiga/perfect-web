//! **`subscribe X(..)` and `subscription X(..)` are one read.**
//!
//! Each names a subscription, gives it its arguments and is its value. Until
//! 2026-12-30 each was left out where the other was looked for:
//! - `subscribe Nothing(n)` checked, and so did one of a query, one given too
//!   few arguments and one given a value of another type: what asks those
//!   knew `query` and `subscription`;
//! - a shared cache could hold what `subscription Mine(n)` reads of a
//!   session: what asks that knew `query` and `subscribe`.
//!
//! Each case here is written both ways and has to be told the same.

use pw_core::check::check_sources;

fn sources(src: &str) -> Vec<(String, String)> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut out = Vec::new();
    for d in ["packages/pw-std", "packages/pw-platform-web"] {
        let mut paths: Vec<std::path::PathBuf> = std::fs::read_dir(root.join(d))
            .unwrap_or_else(|e| panic!("{d}: {e}"))
            .map(|e| e.expect("entry").path())
            .filter(|p| p.extension().is_some_and(|x| x == "pw"))
            .collect();
        paths.sort();
        for p in paths {
            let text = std::fs::read_to_string(&p).expect("read");
            out.push((p.display().to_string(), text));
        }
    }
    out.push(("t.pw".to_string(), src.to_string()));
    out
}

const DECLARED: &str = "module t\n\nimport capability.{ SessionId }\n\n\
     opaque type OrderId = String\n\n\
     type Progress = Progress { stage: String }\n\n\
     subscription Tracking(order: OrderId, n: Int) -> Progress !{} {\n    \
     Progress { stage: \"a\" }\n}\n\n\
     session subscription Mine(n: Int) -> String !{} { \"a\" }\n\n\
     query Now(order: OrderId, n: Int) -> Progress !{} {\n    \
     Progress { stage: \"a\" }\n}\n\n";

/// What the program `rest`, `READ` in it written `keyword`, is told.
fn told(keyword: &str, rest: &str) -> Vec<String> {
    let src = format!("{DECLARED}{}\n", rest.replace("READ", keyword));
    check_sources(&sources(&src))
        .into_iter()
        .filter(|(path, _)| path == "t.pw")
        .flat_map(|(_, ds)| ds)
        .map(|d| format!("{} {}", d.code, d.message))
        .collect()
}

/// Both spellings are told `expected`, `READ` in it the one written.
fn both(rest: &str, expected: &[&str]) {
    for keyword in ["subscription", "subscribe"] {
        let expected: Vec<_> = expected
            .iter()
            .map(|e| e.replace("READ", keyword))
            .collect();
        assert_eq!(told(keyword, rest), expected, "{rest}");
    }
}

fn card(read: &str) -> String {
    format!(
        "component Card(order: OrderId) {{\n    let p = {read}\n    \
         view {{ <p>{{p.stage}}</p> }}\n}}"
    )
}

#[test]
fn it_is_the_value_it_names() {
    both(&card("READ Tracking(order, 1)"), &[]);
    both(
        &card("READ Tracking(order, 1)").replace("p.stage", "p.stag"),
        &["PW0610 `t.Progress` has no member `stag`"],
    );
}

#[test]
fn its_name_is_one_declared() {
    let src = card("READ Nothing(order)").replace("{p.stage}", "x");
    both(&src, &["PW0021 `Nothing` does not resolve"]);
}

#[test]
fn it_reads_a_subscription() {
    both(
        &card("READ Now(order, 1)"),
        &["PW5108 `READ Now` reads a query, and a `READ` reads a subscription"],
    );
}

#[test]
fn its_arguments_are_what_the_subscription_takes() {
    both(
        &card("READ Tracking(order)"),
        &["PW0604 `t.Tracking` declares 2 arguments and this call passes 1"],
    );
    both(
        &card("READ Tracking(order, 1, 2)"),
        &["PW0604 `t.Tracking` declares 2 arguments and this call passes 3"],
    );
    both(
        &card("READ Tracking(order, \"1\")"),
        &["PW0605 argument 2 of `t.Tracking` is declared `Int` and this is `String`"],
    );
    both(
        &card("READ Tracking(nobody, 1)"),
        &["PW0021 `nobody` does not resolve"],
    );
}

/// A cache every reader shares holds nothing a subscription read of one.
#[test]
fn a_shared_cache_holds_nothing_it_read_of_a_session() {
    both(
        "subscription Shared(n: Int) -> String !{}\n    cache shared\n    key n\n{\n    \
         let c = READ Mine(n)\n    \"{c}\"\n}",
        &["PW5001 `Shared` is Session<SessionId> and declares a shared cache"],
    );
}

/// What the device keeps is not sent to the server as its key.
#[test]
fn its_key_is_sent_to_the_server() {
    let page = |key: &str| {
        format!(
            "signal kept: Int = 0\n    storage  device \"t-kept\"\n    privacy  Device\n    \
             conflict last_write_wins\n\n\
             component Counts(order: OrderId) {{\n    let p = READ Tracking(order, {key})\n    \
             view {{ <p>{{p.stage}}</p> }}\n}}"
        )
    };
    both(&page("1"), &[]);
    both(
        &page("kept"),
        &[
            "PW6802 `kept` is kept on this device, and a subscription's key is sent to the \
             server to read it again",
            "PW5301 `kept` is a signal, and this reads it once, on the server, where it never \
             changes",
        ],
    );
}

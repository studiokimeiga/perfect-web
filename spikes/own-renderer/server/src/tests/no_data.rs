//! **A program that reads no data layer is given none of the store's**
//! (ADR-0220, amended 2026-12-24): a page over a query that computes its
//! answer, in a program that declares no table. The store's layer had served
//! it: its style in the page's head, and its cart, which the page has not,
//! read as its stream opened, so the page was told to reload for ever.

use super::*;

const APP: &str = r#"module app

type Greeting = Greeting { id: Int, words: String }

query Greetings() -> List<Greeting>
    freshness   30.seconds
    consistency snapshot
    cache       shared
    concurrency one_per_key
    timeout     2.seconds
{
    [Greeting { id: 1, words: "Hello" }]
}

page Hello() {
    route "/hello"
    cache private

    let greetings = query Greetings()

    view {
        <title>Hello</title>
        <main>
            <ul>{#each greetings as g (g.id)}<li>{g.words}</li>{/each}</ul>
        </main>
    }
}
"#;

fn served_greeting() -> Served {
    let (dir, out) = super::tables::built(&[], &[("app.pw", APP)]);
    Served {
        server: Server::from_build(out.clone(), out).expect("served"),
        _dir: dir,
    }
}

fn answered(s: &Server, path: &str) -> String {
    fetched_as(s, path, Some("a"))
        .into_iter()
        .map(|(_, c)| c)
        .collect()
}

/// A page that is told to reload as its stream opens reloads for ever: the
/// document it reads next opens its own stream.
#[test]
fn a_page_over_no_data_opening_its_stream_is_not_told_to_reload() {
    let s = served_greeting();
    let page = answered(&s, "/hello");
    assert!(page.contains("-->Hello<!--"), "{page}");
    let doc = latest(&s.pending.lock().expect("pending"), "a");
    for mode in ["", "&mode=stream"] {
        let told = answered(&s, &format!("/stream?doc={}&since={}{mode}", doc.1, doc.1));
        assert!(told.starts_with("HTTP/1.1 200"), "{told}");
        assert!(!told.contains("reload"), "{told}");
    }
}

#[test]
fn a_page_over_no_data_carries_no_style_of_the_stores() {
    let page = answered(&served_greeting(), "/hello");
    assert!(page.contains("<title>Hello</title>"), "{page}");
    assert!(!page.contains("<style>"), "{page}");
}

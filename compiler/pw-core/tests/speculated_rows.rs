//! **A list inside a block that a speculation renders again has what each of
//! its rows reads of its item through a member** (ADR-0449).
//!
//! The browser renders such a block from the value it speculates on. A row's
//! field is in that value, and what a member computes of the row is not: a
//! list at the top of a page is given it by the page's module (ADR-0172), and
//! one inside a block was not, nor refused. So
//! `{#if cart.lines}{#each cart.lines as line}{line.quantity.count}{/each}{/if}`
//! built, and its reader's first press failed (found 2026-12-25, writing
//! ADR-0448's demo). The module gives a region the value as a host renders
//! it, each row with what is computed of it, however deep its list is. It
//! runs here under Node.

use pw_core::backend::wasm::Encoding;
use pw_core::check::Unit;
use pw_core::lower::lower_file;
use pw_syntax::parse_tree;
use serde_json::{Value, json};

/// A post a session replies to, `markup` in its page. `shout` is a member of
/// each reply, and of the post.
fn program(markup: &str) -> String {
    format!(
        r#"module m

import List
import context.{{ current_session }}
import capability.{{ Session, SessionId }}

opaque type InteractionId = String

type Post = Post {{ id: Int, text: String, replies: List<Post>, pinned: Option<Post>, side: Side }}

type Side = Side {{ notes: List<Note> }}

type Note = Note {{ id: Int, text: String, tags: List<String> }}

event Replied(id: Int)

fn post_of(s: Session<SessionId>) -> Post !{{ database.read<Post> }}
    host "m:data/posts#post"

fn add(s: Session<SessionId>, text: String) -> Post !{{ database.write<Post> }}
    host "m:data/posts#add"

session query Thread(session: Session<SessionId>) -> Post
    freshness      0.seconds
    consistency    read_your_writes
    cache          private
    key            session
    invalidates_on Replied(_)
    concurrency    one_per_key
    on_key_change  cancel
    timeout        2.seconds
{{
    post_of(session)
}}

command reply(text: String) -> Post
    requires      SignedIn
    idempotent_by InteractionId
    emits         Replied(1)
    optimistic    Thread(current_session()) as t => replied(t, text)
{{
    add(current_session(), text)
}}

fn replied(t: Post, text: String) -> Post !{{}} {{
    Post {{ id: t.id, text: t.text, replies: List.concat(t.replies, [Post {{ id: 0, text: text, replies: [], pinned: None, side: t.side }}]), pinned: t.pinned, side: t.side }}
}}

fn shout(post: Post) -> String !{{}} {{
    "{{post.text}}!"
}}

fn whisper(post: Post) -> String !{{}} {{
    "({{post.text}})"
}}

fn firsts(post: Post) -> List<Post> !{{}} {{
    post.replies
}}

fn aside(post: Post) -> Side !{{}} {{
    post.side
}}

fn brief(side: Side) -> String !{{}} {{
    "aside"
}}

fn loud(note: Note) -> String !{{}} {{
    "{{note.text}}!"
}}

fn cry(tag: String) -> String !{{}} {{
    "{{tag}}!"
}}

fn tagged(post: Post, tag: String) -> String !{{}} {{
    "{{post.text}} {{tag}}"
}}

view Loud(t: String) !{{}} {{
    <b>{{cry(t)}}</b>
}}

view Card(p: Post) !{{}} {{
    <p>{{p.shout}}</p>
}}

view Says(t: String) !{{}} {{
    <b><button type="button" on:press|refusable={{() => reply(t)}}>Say</button></b>
}}

view Shown(t: String) !{{}} {{
    <b>{{t}}</b>
}}

view Titled(t: String) !{{}} {{
    <b title={{t}}>x</b>
}}

view Cards(ps: List<Post>) !{{}} {{
    <div>{{#each ps as p (p.id)}}<p>{{p.whisper}}</p>{{/each}}</div>
}}

view Whole(of: Post) !{{}} {{
    <div>{{#each of.replies as p (p.id)}}<p>{{p.shout}}</p>{{/each}}</div>
}}

session page P() {{
    route     "/"
    placement origin
    cache     private

    let post = query Thread(current_session())

    view {{
        <title>P</title>
        <main>
            {markup}
            <button type="button" on:press|refusable={{() => reply("new")}}>Reply</button>
        </main>
    }}
}}
"#
    )
}

fn units(program: &str) -> Vec<Unit> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    for dir in ["packages/pw-std", "packages/pw-platform-web"] {
        let mut paths: Vec<std::path::PathBuf> = std::fs::read_dir(root.join(dir))
            .expect(dir)
            .map(|e| e.expect("entry").path())
            .filter(|p| p.extension().is_some_and(|x| x == "pw"))
            .collect();
        paths.sort();
        files.extend(paths);
    }
    let mut out: Vec<Unit> = files
        .into_iter()
        .map(|p| {
            let src = std::fs::read_to_string(&p).expect("read");
            Unit {
                path: p.display().to_string(),
                hir: lower_file(&src, &parse_tree(&src).green),
                src,
            }
        })
        .collect();
    out.push(Unit {
        path: "m.pw".into(),
        hir: lower_file(program, &parse_tree(program).green),
        src: program.to_string(),
    });
    out
}

/// The page's speculation, or why it was refused.
fn speculation(program: &str) -> Result<pw_core::backend::speculation::Speculation, String> {
    pw_core::backend::speculation::compile(&units(program))
        .expect("the program checks")
        .into_iter()
        .find(|c| c.page == "m.P~ui")
        .map(|c| match c.module {
            Encoding::Encoded(m) => Ok(m),
            other => Err(format!("{other:?}")),
        })
        .expect("the page's speculation")
}

/// The page's module in the program `source`, or that it was refused.
fn module(source: &str) -> String {
    match speculation(source) {
        Ok(module) => module.source,
        Err(why) => format!("refused: {why}"),
    }
}

/// What the module `source` gives its regions, of the value `value` as it is
/// held: `region`, the value itself for a block of it, and `rows`, each of
/// its items for a list at the top of the page. Null where it gives nothing. And `paths`, each
/// value it computes of `value` by the path that the page reads it by.
fn given(source: &str, value: &Value) -> Value {
    static RUNS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "pw-speculated-rows-{}-{}",
        std::process::id(),
        RUNS.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
    ));
    std::fs::create_dir_all(&dir).expect("temp");
    std::fs::write(dir.join("module.mjs"), source).expect("write");
    std::fs::write(dir.join("value.json"), value.to_string()).expect("write");
    // The list's rows as `rowOf` in the browser's runtime makes them.
    std::fs::write(
        dir.join("run.mjs"),
        "import { readFileSync } from \"node:fs\";\n\
         const value = JSON.parse(readFileSync(\"value.json\", \"utf8\"));\n\
         const say = (v) => console.log(JSON.stringify(v, (_, x) => (typeof x === \"bigint\" ? Number(x) : x)));\n\
         try {\n\
           const { computed, regions } = await import(\"./module.mjs\");\n\
           const whole = computed.post.post;\n\
           const list = regions.post.find((r) => r.kind === \"list\");\n\
           const at = (path) => path.split(\".\").slice(1).reduce((v, f) => v[f], value);\n\
           const row = (item) => ({ ...item, ...Object.fromEntries(Object.entries(list.rows).map(([k, f]) => [k, f(item)])) });\n\
           const paths = Object.entries(computed.post).filter(([path]) => path.includes(\".\"));\n\
           say({ region: whole ? whole(value) : null, rows: list ? at(list.collection).map(row) : null, paths: Object.fromEntries(paths.map(([path, f]) => [path, f(value)])) });\n\
         } catch (e) { say({ threw: String(e) }); }\n",
    )
    .expect("write");
    let out = std::process::Command::new("node")
        .arg("run.mjs")
        .current_dir(&dir)
        .output()
        .expect("node runs");
    std::fs::remove_dir_all(&dir).ok();
    serde_json::from_slice(&out.stdout).unwrap_or(Value::Null)
}

/// A post, its replies and its notes.
fn post(id: i64, text: &str, replies: Vec<Value>) -> Value {
    json!({
        "id": id, "text": text, "replies": replies, "pinned": { "$case": "none" },
        "side": { "notes": [{ "id": 7, "text": "seven", "tags": [] }] },
    })
}

/// `value` with `set` in it, each by its path.
fn with(mut value: Value, set: Value) -> Value {
    for (name, v) in set.as_object().expect("a record") {
        value[name] = v.clone();
    }
    value
}

/// A block that `post`'s replies decide, listing them, `row` in each.
fn listed(row: &str) -> String {
    format!(
        "{{#if post.replies}}<ul>{{#each post.replies as r (r.id)}}<li>{row}</li>{{/each}}</ul>{{/if}}"
    )
}

fn thread() -> Value {
    post(
        1,
        "a",
        vec![
            post(2, "b", vec![post(3, "c", vec![])]),
            post(4, "d", vec![]),
        ],
    )
}

#[test]
fn a_list_inside_a_block_is_given_its_rows_members() {
    let b = || post(2, "b", vec![post(3, "c", vec![])]);
    let d = || post(4, "d", vec![]);
    let shouted = with(
        thread(),
        json!({ "replies": [with(b(), json!({ "shout": "b!" })), with(d(), json!({ "shout": "d!" }))] }),
    );
    for row in [
        "{r.shout}",
        "<p title={r.shout}>x</p>",
        "{#if r.shout}<p>x</p>{/if}",
        // One read twice is given once.
        "{r.shout}{r.shout}",
    ] {
        let source = module(&program(&listed(row)));
        assert_eq!(
            given(&source, &thread())["region"],
            shouted,
            "{row}: {source}"
        );
        assert_eq!(source.matches("\"shout\": f").count(), 1, "{row}: {source}");
    }
    // A value computed from the item whole (ADR-0228), by the path the
    // compiler names.
    let source = module(&program(&listed("{shout(r)}")));
    let row = given(&source, &thread())["region"]["replies"][0].clone();
    let named: Vec<&Value> = row
        .as_object()
        .map(|r| {
            r.iter()
                .filter(|(k, _)| k.starts_with('#'))
                .map(|(_, v)| v)
                .collect()
        })
        .unwrap_or_default();
    assert_eq!(named, [&json!("b!")], "{source}");
    // A member of what a member computes, by the whole path.
    let source = module(&program(&listed("{r.aside.brief}")));
    let row = given(&source, &thread())["region"]["replies"][0].clone();
    assert_eq!(row["aside.brief"], json!("aside"), "{source}");
    // Control: a row that reads fields has them, and the value is as it is.
    let source = module(&program(&listed("{r.text}")));
    assert_eq!(given(&source, &thread())["region"], Value::Null, "{source}");
}

#[test]
fn every_list_of_the_value_is_given_its_own() {
    // Two loops over one list, and one over a list in a record of the value's.
    let markup = "{#if post.replies}\
                  {#each post.replies as r (r.id)}<p>{r.shout}</p>{/each}\
                  {#each post.replies as again (again.id)}<b>{again.whisper}</b>{/each}\
                  {#each post.side.notes as n (n.id)}<i>{n.loud}</i>{/each}{/if}";
    let source = module(&program(markup));
    let note = json!({ "id": 7, "text": "seven", "tags": [], "loud": "seven!" });
    let want = with(
        post(
            1,
            "a",
            vec![with(
                post(2, "b", vec![]),
                json!({ "shout": "b!", "whisper": "(b)" }),
            )],
        ),
        json!({ "side": { "notes": [note] } }),
    );
    let value = post(1, "a", vec![post(2, "b", vec![])]);
    assert_eq!(given(&source, &value)["region"], want, "{source}");
}

#[test]
fn a_value_that_is_a_list_is_given_its_rows() {
    // The query's value is the list itself, as a feed's is.
    let of_a_list = |markup: &str| {
        let mut source = program(markup);
        for (from, to) in [
            (
                "-> Post !{ database.read<Post> }",
                "-> List<Post> !{ database.read<Post> }",
            ),
            (
                "(session: Session<SessionId>) -> Post\n",
                "(session: Session<SessionId>) -> List<Post>\n",
            ),
            (
                "fn replied(t: Post, text: String) -> Post !{} {\n    Post { id: t.id, text: t.text, replies: List.concat(t.replies, ",
                "fn replied(t: List<Post>, text: String) -> List<Post> !{} {\n    List.concat(t, ",
            ),
            (
                "[Post { id: 0, text: text, replies: [], pinned: None, side: t.side }]), pinned: t.pinned, side: t.side }",
                "[Post { id: 0, text: text, replies: [], pinned: None, side: Side { notes: [] } }])",
            ),
        ] {
            assert_eq!(source.matches(from).count(), 1, "{from}");
            source = source.replace(from, to);
        }
        source
    };
    let source = module(&of_a_list(
        "{#if post}<ul>{#each post as r (r.id)}<li>{r.shout}</li>{/each}</ul>{/if}",
    ));
    let value = json!([post(2, "b", vec![])]);
    let want = json!([with(post(2, "b", vec![]), json!({ "shout": "b!" }))]);
    assert_eq!(given(&source, &value)["region"], want, "{source}");
}

#[test]
fn a_list_inside_a_row_is_given_its_own() {
    let c = with(post(3, "c", vec![]), json!({ "shout": "c!" }));
    let b = with(post(2, "b", vec![]), json!({ "replies": [c] }));
    let want = json!([b, post(4, "d", vec![])]);
    let nested = "{#each r.replies as x (x.id)}<b>{x.shout}</b>{/each}";
    // Inside a block.
    let source = module(&program(&listed(nested)));
    let block = given(&source, &thread());
    assert_eq!(block["region"]["replies"], want, "{source}");
    // And in a list at the top of the page, whose rows are drawn one by one.
    let top = format!("{{#each post.replies as r (r.id)}}<p>{nested}</p>{{/each}}");
    let source = module(&program(&top));
    let list = given(&source, &thread());
    assert_eq!(list["rows"], want, "{source}");
    // Nothing on that page is drawn from the value whole.
    assert_eq!(list["region"], Value::Null, "{source}");
}

#[test]
fn a_row_read_inside_another_loop_is_given_what_is_read_there() {
    let nested = "{#each r.replies as x (x.id)}<b>{r.shout} {x.text}</b>{/each}";
    let source = module(&program(&listed(nested)));
    let row = given(&source, &thread())["region"]["replies"][0].clone();
    assert_eq!(row["shout"], json!("b!"), "{source}");
}

#[test]
fn a_loop_named_as_the_one_around_it_has_its_own_rows() {
    let nested = "{r.whisper}{#each r.replies as r (r.id)}<b>{r.shout}</b>{/each}";
    let source = module(&program(&listed(nested)));
    let c = with(post(3, "c", vec![]), json!({ "shout": "c!" }));
    let b = with(
        post(2, "b", vec![]),
        json!({ "replies": [c], "whisper": "(b)" }),
    );
    let d = with(post(4, "d", vec![]), json!({ "whisper": "(d)" }));
    let block = given(&source, &thread());
    assert_eq!(block["region"]["replies"], json!([b, d]), "{source}");
}

#[test]
fn a_list_a_member_computes_of_a_row_is_given() {
    let nested = "{#each r.firsts as f (f.id)}<b>{f.text}</b>{/each}";
    let source = module(&program(&listed(nested)));
    let rows = given(&source, &thread())["region"]["replies"].clone();
    assert_eq!(rows[0]["firsts"], json!([post(3, "c", vec![])]), "{source}");
    let top = format!("{{#each post.replies as r (r.id)}}<p>{nested}</p>{{/each}}");
    let source = module(&program(&top));
    let rows = given(&source, &thread())["rows"].clone();
    assert_eq!(rows[0]["firsts"], json!([post(3, "c", vec![])]), "{source}");
}

#[test]
fn a_rows_value_computed_from_a_field_of_it_is_given() {
    // The view is given the row's text, and computes from that.
    let computed = |row: &Value| -> Vec<Value> {
        let fields = row.as_object().into_iter().flatten();
        fields
            .filter(|(k, _)| k.starts_with('#'))
            .map(|(_, v)| v.clone())
            .collect()
    };
    let source = module(&program(&listed("<Loud t={r.text} />")));
    let rows = given(&source, &thread())["region"]["replies"].clone();
    assert_eq!(computed(&rows[0]), [json!("b!")], "{source}");
    assert_eq!(computed(&rows[1]), [json!("d!")], "{source}");
    // Of what a member computes of the row.
    let source = module(&program(&listed("<Loud t={r.shout} />")));
    let rows = given(&source, &thread())["region"]["replies"].clone();
    assert_eq!(computed(&rows[0]), [json!("b!!")], "{source}");
    // In a list inside a row, at the top of the page, which built before the
    // module gave a list inside a row anything (found in review).
    let nested = "{#each r.replies as x (x.id)}<Loud t={x.text} />{/each}";
    let top = format!("{{#each post.replies as r (r.id)}}<p>{{r.text}}{nested}</p>{{/each}}");
    let source = module(&program(&top));
    let rows = given(&source, &thread())["rows"].clone();
    assert_eq!(computed(&rows[0]["replies"][0]), [json!("c!")], "{source}");
}

/// Takes `key` out of each row of the list at `path` in `value`, `*` each item
/// of a list on the way, and says how many rows had it.
fn taken(value: &mut Value, path: &[&str], key: &str) -> usize {
    let mut rows = |rest: &[&str], each: &dyn Fn(&mut Value, &[&str]) -> usize| {
        let items = value.as_array_mut().into_iter().flatten();
        items.map(|row| each(row, rest)).sum()
    };
    match path {
        [] => rows(&[], &|row, _| {
            usize::from(row.as_object_mut().is_some_and(|r| r.remove(key).is_some()))
        }),
        ["*", rest @ ..] => rows(rest, &|row, rest| taken(row, rest, key)),
        [field, rest @ ..] => value.get_mut(*field).map_or(0, |v| taken(v, rest, key)),
    }
}

/// **The module sets in the value what the page's plan has a host set**, in
/// the same rows, by the same names, and nothing else: `rows_at` in the
/// host's `main.rs` reads the same plan.
#[test]
fn the_module_gives_what_the_pages_plan_computes() {
    let nested = "{#each r.replies as x (x.id)}<b>{x.shout}</b>{/each}";
    for (markup, rows) in [
        (listed("{r.shout}{r.aside.brief}"), 4),
        (listed("{shout(r)}<Loud t={r.text} />"), 4),
        (listed(nested), 1),
        (listed(&format!("{{r.whisper}}{nested}")), 3),
        (listed("<Card p={r} />"), 2),
        // A block and a list in it, inside another block.
        (
            format!(
                "{{#if post.text}}{}<i>{{post.text}}</i>{{/if}}",
                listed("{r.shout}")
            ),
            2,
        ),
        (listed("<Cards ps={r.replies} />"), 1),
        (
            "{#if post.replies}<Cards ps={post.replies} />{/if}".into(),
            2,
        ),
        ("{#if post.replies}<Whole of={post} />{/if}".into(), 2),
        (
            "{#if post.replies}{#each post.side.notes as n (n.id)}<i>{n.loud}</i>{/each}{/if}"
                .into(),
            1,
        ),
    ] {
        let program = program(&markup);
        let built = pw_core::build::build(&units(&program)).expect("it builds");
        assert_eq!(built.refusals(), Vec::<String>::new(), "{markup}");
        let page = built.pages.iter().find(|p| p.page == "m.P~ui");
        let plan = page.expect("the page").plan.as_ref().expect("its plan");
        let source = module(&program);
        let mut value = given(&source, &thread())["region"].clone();
        let mut set = 0;
        for read in &plan.rows {
            let path: Vec<&str> = read.collection.split('.').skip(1).collect();
            let (_, key) = read.path.split_once('.').expect("of the row");
            set += taken(&mut value, &path, key);
        }
        assert_eq!(value, thread(), "{markup}: {source}");
        assert_eq!(set, rows, "{markup}: {:?}", plan.rows);
    }
}

#[test]
fn a_rows_value_from_the_row_and_another_is_refused_for_that_alone() {
    let markup = "{#each post.replies as r (r.id)}<p>{tagged(r, post.text)}</p>{/each}";
    let built = pw_core::build::build(&units(&program(markup))).expect("it is read");
    let refusals = built.refusals();
    assert!(
        refusals
            .first()
            .is_some_and(|r| r.contains("computes a value from `r` and `post`")),
        "{refusals:#?}"
    );
    assert!(
        !refusals.iter().any(|r| r.contains("the checker should")),
        "{refusals:#?}"
    );
}

/// A button that replies with what it reads.
fn says(reads: &str) -> String {
    format!("<button type=\"button\" on:press|refusable={{() => reply({reads})}}>Say</button>")
}

/// **What a handler captures through a member is given as what a row shows is** (ADR-0217): the
/// browser renders a handler's element again with the row, and had nothing to write on it.
#[test]
fn a_handler_is_given_what_a_member_computes() {
    let rows = json!([
        with(
            post(2, "b", vec![post(3, "c", vec![])]),
            json!({ "shout": "b!" })
        ),
        with(post(4, "d", vec![]), json!({ "shout": "d!" })),
    ]);
    for row in [says("r.shout"), "<Says t={r.shout} />".into()] {
        let source = module(&program(&listed(&row)));
        let region = given(&source, &thread())["region"].clone();
        assert_eq!(region["replies"], rows, "{row}: {source}");
        let top = format!("{{#each post.replies as r (r.id)}}<p>{row}</p>{{/each}}");
        let source = module(&program(&top));
        assert_eq!(given(&source, &thread())["rows"], rows, "{row}: {source}");
    }
    // Control: a handler that reads a field is given nothing more.
    let source = module(&program(&listed(&says("r.text"))));
    assert_eq!(given(&source, &thread())["region"], Value::Null, "{source}");
}

/// **And what a view is given so, wherever it reads it**: its own template reads `t`, and says
/// nothing of a member. Nothing was computed for a handler or an attribute of it, beside a page
/// whose text was: the browser would have rendered the element again with nothing.
#[test]
fn a_view_is_given_what_a_member_computes_of_the_value() {
    let views = |t: &str| {
        let given = ["Says", "Titled", "Shown"].map(|v| format!("<{v} t={{{t}}} />"));
        [says(t)].into_iter().chain(given)
    };
    let of = |markup: &str| given(&module(&program(markup)), &thread())["paths"].clone();
    for read in views("post.shout") {
        let within = format!("{{#if post.replies}}{read}{{/if}}");
        assert_eq!(of(&within), json!({ "post.shout": "a!" }), "{within}");
        // A text part at the top of the page is recomputed from a binding its view is given whole.
        if !read.contains("Shown") {
            assert_eq!(of(&read), json!({ "post.shout": "a!" }), "{read}");
        }
    }
    // One value, whatever reads it.
    let all: String = views("post.shout").collect();
    let source = module(&program(&format!("{{#if post.replies}}{all}{{/if}}")));
    assert_eq!(source.matches("\"post.shout\"").count(), 1, "{source}");
    // Control: a field is in the value.
    for read in views("post.text") {
        let within = format!("{{#if post.replies}}{read}{{/if}}");
        let paths = of(&within);
        assert!(paths.is_null() || paths == json!({}), "{within}: {paths}");
    }
    // What an arm binds the module gives no value of, and says so.
    for read in views("q.shout") {
        let arm = format!("{{#match post.pinned}}{{:Some(q)}}{read}{{:None}}<i>n</i>{{/match}}");
        let told = module(&program(&arm));
        let of_it = "`q.shout` through a member of an arm's binding";
        assert!(
            told.starts_with("refused") && told.contains(of_it),
            "{arm}: {told}"
        );
    }
    for read in views("q.text") {
        let arm = format!("{{#match post.pinned}}{{:Some(q)}}{read}{{:None}}<i>n</i>{{/match}}");
        let told = module(&program(&arm));
        assert!(!told.starts_with("refused"), "{arm}: {told}");
    }
}

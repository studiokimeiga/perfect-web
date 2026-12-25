//! **A list inside a block that a speculation renders again has what each of
//! its rows reads of its item through a member** (ADR-0449).
//!
//! The browser renders such a block from the value it speculates on. A row's
//! field is in that value, and what a member computes of the row is not: a
//! list at the top of a page is given it by the page's module (ADR-0172), and
//! one inside a block was not, nor refused. So
//! `{#if cart.lines}{#each cart.lines as line}{line.quantity.count}{/each}{/if}`
//! built, and its reader's first press failed (found 2026-12-25, writing
//! ADR-0448's demo). The module gives the block its list with each computed
//! value set in its item. Where it does not, it says so by name.

use pw_core::backend::wasm::Encoding;
use pw_core::check::Unit;
use pw_core::lower::lower_file;
use pw_syntax::parse_tree;

/// A post a session replies to, `markup` in its page. `shout` is a member of
/// each reply, and of the post.
fn program(markup: &str) -> String {
    format!(
        r#"module m

import List
import context.{{ current_session }}
import capability.{{ Session, SessionId }}

opaque type InteractionId = String

type Post = Post {{ id: Int, text: String, replies: List<Post>, pinned: Option<Post> }}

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
    Post {{ id: t.id, text: t.text, replies: List.concat(t.replies, [Post {{ id: 0, text: text, replies: [], pinned: None }}]), pinned: t.pinned }}
}}

fn shout(post: Post) -> String !{{}} {{
    post.text
}}

fn whisper(post: Post) -> String !{{}} {{
    post.text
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

/// What the page's module gives its regions of `post`, beside its value, or
/// why there is none.
fn given(markup: &str) -> String {
    let source = match speculation(&program(markup)) {
        Ok(module) => module.source,
        Err(why) => return why,
    };
    let computed = source.split("export const computed = {").nth(1);
    let line = computed.and_then(|c| c.lines().find(|l| l.starts_with("  \"post\": ")));
    line.unwrap_or(&source).to_string()
}

/// Why the page's module was refused, or that it was not.
fn refused(markup: &str) -> String {
    match speculation(&program(markup)) {
        Ok(module) => format!("compiled: {}", module.source),
        Err(why) => why,
    }
}

const REPLIES: &str = "\"post.replies\": (value) => value.replies.map((row) => ({ ...row, ";

/// A block that `post`'s replies decide, listing them, `row` in each.
fn listed(row: &str) -> String {
    format!(
        "{{#if post.replies}}<ul>{{#each post.replies as r (r.id)}}<li>{row}</li>{{/each}}</ul>{{/if}}"
    )
}

#[test]
fn a_list_inside_a_block_is_given_its_rows_members() {
    for row in [
        "{r.shout}",
        "<p title={r.shout}>x</p>",
        "{#if r.shout}<p>x</p>{/if}",
        // A value computed from the item whole (ADR-0228).
        "{shout(r)}",
    ] {
        let given = given(&listed(row));
        assert_eq!(given.matches(REPLIES).count(), 1, "{row}: {given}");
    }
    // Control: a row that reads fields has them, and is given nothing.
    let given = given(&listed("{r.text}"));
    assert!(!given.contains("post.replies"), "{given}");
}

#[test]
fn each_member_is_given_once_whichever_loop_reads_it() {
    let two = "{#if post.replies}\
               {#each post.replies as r (r.id)}<p>{r.shout}{r.whisper}{r.shout}</p>{/each}\
               {#each post.replies as again (again.id)}<b>{again.whisper}</b>{/each}{/if}";
    let given = given(two);
    assert_eq!(given.matches("\"post.replies\": ").count(), 1, "{given}");
    assert_eq!(given.matches("\"shout\": f").count(), 1, "{given}");
    assert_eq!(given.matches("\"whisper\": f").count(), 1, "{given}");
}

#[test]
fn a_list_of_the_page_inside_a_row_of_one_is_given_them_too() {
    // The inner list is the page's own value's, not the row's.
    let inside = "{#each post.replies as r (r.id)}<p>{r.text}\
                  {#each post.replies as other (other.id)}<b>{other.shout}</b>{/each}</p>{/each}";
    let given = given(inside);
    assert_eq!(given.matches(REPLIES).count(), 1, "{given}");
}

#[test]
fn a_member_no_module_gives_is_refused_by_name() {
    let why = "a member read of a row the browser is not given";
    for (markup, read) in [
        // A list inside a row, in a block and at the top of the page.
        (
            listed("{#each r.replies as x (x.id)}<b>{x.shout}</b>{/each}"),
            "reads `x.shout`",
        ),
        (
            "{#each post.replies as r (r.id)}<p>{#each r.replies as x (x.id)}<b>{x.shout}</b>{/each}</p>{/each}".to_string(),
            "reads `x.shout`",
        ),
        // A list of what an arm binds.
        (
            "{#match post.pinned}{:Some(p)}{#each p.replies as x (x.id)}<b>{x.shout}</b>{/each}{:None}<p>none</p>{/match}".to_string(),
            "reads `x.shout`",
        ),
    ] {
        let said = refused(&markup);
        assert!(said.contains(why), "{markup}: {said}");
        assert!(said.contains(read), "{markup}: {said}");
        // Control: the same rows, reading a field.
        let fields = markup.replace("x.shout", "x.text");
        let said = refused(&fields);
        assert!(said.starts_with("compiled: "), "{fields}: {said}");
    }
}

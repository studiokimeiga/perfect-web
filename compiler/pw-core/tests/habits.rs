//! **What a habit from JavaScript is written as** (ADR-0463).
//!
//! `pw_syntax::habits::HABITS` is what a refusal says to write instead of
//! `const x = 1`, `fetch(..)` or `onClick={..}`. Advice that does not compile
//! is worse than none, so each row is proved here twice:
//! - a program with the habit is refused, and its first refusal gives the
//!   row's help and nothing else;
//! - the programs written as the help says check clean, as `pw check` checks
//!   them, handlers and pages compiled too. Each piece of code the help shows
//!   is in them, word for word, and what it says to leave out is not.
//!
//! A row no program proves fails, so none can be added on belief alone.
//!
//! `habits_before.txt` is what the compiler before ADR-0463 said of programs
//! with no habit in them ([`controls`]), which are told that still.

use pw_core::program::validate_sources;
use pw_syntax::habits::Place::{Event, Member, Name, Shape, Tag, Type, Value, Word};
use pw_syntax::habits::{HABITS, Place, of};

fn library() -> Vec<(String, String)> {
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
            out.push((
                p.file_name().expect("a name").to_string_lossy().to_string(),
                std::fs::read_to_string(&p).expect("read"),
            ));
        }
    }
    out
}

/// One refusal of a program's `Home.pw`: its line and column are the page's.
#[derive(Debug, Clone)]
struct Refusal {
    code: String,
    message: String,
    helps: Vec<String>,
    line: usize,
    column: usize,
}

/// The refusals of `Home.pw`, in the order they are told, of the program that
/// `files` are, beside the library's.
fn refusals(files: &[(&str, &str)]) -> Vec<Refusal> {
    let mut all = library();
    // A program's module of a platform's name stands in its place.
    all.retain(|(n, _)| !files.iter().any(|(o, _)| o == n));
    all.extend(files.iter().map(|(n, s)| (n.to_string(), s.to_string())));
    // What is told of the library is told of no habit, and would go unheard: a build
    // that is refused for a part of it is told there.
    let (mut pages, others): (Vec<_>, Vec<_>) =
        (validate_sources(&all).diagnostics.into_iter()).partition(|(n, _)| n == "Home.pw");
    let of_the_librarys: Vec<_> = (others.iter())
        .filter(|(n, _)| !files.iter().any(|(own, _)| own == n))
        .flat_map(|(n, ds)| ds.iter().map(move |d| format!("{n}: {}", d.message)))
        .collect();
    assert_eq!(of_the_librarys, Vec::<String>::new());
    let (_, mut found) = pages.pop().expect("the file is reported");
    found.sort_by_key(|d| d.primary_span.start);
    let page = files.iter().find(|(n, _)| *n == "Home.pw");
    let src = page.expect("the page").1;
    found
        .into_iter()
        .map(|d| {
            let before = &src[..d.primary_span.start.min(src.len())];
            Refusal {
                code: d.code.to_string(),
                message: d.message,
                helps: d.repairs.into_iter().map(|r| r.description).collect(),
                line: before.matches('\n').count() + 1,
                column: before.chars().rev().take_while(|c| *c != '\n').count() + 1,
            }
        })
        .collect()
}

/// What each refusal of `src` says: its code, its message and its helps.
/// `others` are the program's other files.
fn told_with(others: &[(&str, &str)], src: &str) -> Vec<(String, String, Vec<String>)> {
    let files: Vec<(&str, &str)> = others.iter().copied().chain([("Home.pw", src)]).collect();
    let told = |r: Refusal| (r.code, r.message, r.helps);
    refusals(&files).into_iter().map(told).collect()
}

fn told(src: &str) -> Vec<(String, String, Vec<String>)> {
    told_with(&[], src)
}

/// The signals a page of [`page`] holds: what the helps' examples name.
const SIGNALS: &str = "\
    signal count: Int = 0
    signal open: Bool = false
    signal name: String = \"Ada\"
    signal names: List<String> = [\"Ada\"]
    signal counts: List<Int> = [1]
    signal size: Int = 1
    signal picked: Option<Int> = None
    signal found: Bool = false
";

/// A program of `top`, and a page of [`SIGNALS`] whose view is `markup`.
fn page_with(top: &str, markup: &str) -> String {
    format!(
        "module Home\n\nimport List\nimport String\n\n{top}\n\npage Home() {{\n    route \
         \"/\"\n\n{SIGNALS}\n    view {{\n        <title>Home</title>\n        {markup}\n    \
         }}\n}}\n"
    )
}

fn page(markup: &str) -> String {
    page_with("", markup)
}

/// A page whose button does `what`, after `top`.
fn press_with(top: &str, what: &str) -> String {
    page_with(
        top,
        &format!("<button type=\"button\" on:press={{() => {what}}}>Go</button>"),
    )
}

fn press(what: &str) -> String {
    press_with("", what)
}

/// A function `f` of `params`, whose body is `body`, after `top`.
fn body_with(top: &str, params: &str, body: &str) -> String {
    format!(
        "module Home\n\nimport List\nimport String\n\n{top}\n\nfn f{params} !{{}} {{\n    {body}\n}}\n"
    )
}

fn body(params: &str, body: &str) -> String {
    body_with("", params, body)
}

/// `top` beside a page that uses none of it.
fn beside(top: &str) -> String {
    page_with(top, "<p>Hi</p>")
}

/// A page that holds `held` before its view, and shows `markup`.
fn holding(held: &str, markup: &str) -> String {
    format!(
        "module Home\n\npage Home() {{\n    route \"/\"\n\n    {held}\n\n    view {{\n        \
         <title>Home</title>\n        {markup}\n    }}\n}}\n"
    )
}

/// A query, a command and a page of both.
const DATA: &str = "module Home

type Note = Note { text: String }

table Home
    row     Note
    key     text
    bounded 100
    written by anyone

query AllNotes() -> List<Note> {
    Home.all()
}

opaque type PressId = String

command add(text: String) -> Result<(), Note>
    requires      Anyone
    idempotent_by PressId
    invalidates   AllNotes()
{
    Home.insert(Note { text: text })
}

page Notes() {
    route \"/\"

    signal draft: String = \"\"
    let notes = query AllNotes()

    view {
        <title>Notes</title>
        <button type=\"button\" on:press={() => match add(draft) {
            Ok(_) => draft = \"\",
            Err(_) => (),
        }}>Add</button>
        {#each notes as note (note.text)}
            <p>{note.text}</p>
        {/each}
    }
}
";

/// One habit's spelling: the program with it, the code it is refused by, and
/// the programs its help makes of it.
struct Proof {
    place: Place,
    spelling: &'static str,
    code: &'static str,
    bad: String,
    good: Vec<String>,
}

/// Rows, each of the programs with its habit and, after `=>`, the programs its
/// help makes of them. In a macro's braces, rustfmt leaves one a line.
macro_rules! rows {
    ($($place:ident { $($spelling:literal $code:ident $bad:expr;)+ => $($good:expr;)+ })+) => {{
        let mut out: Vec<Proof> = Vec::new();
        $(
            let good: Vec<String> = vec![$($good),+];
            $(out.push(Proof {
                place: $place,
                spelling: $spelling,
                code: stringify!($code),
                bad: $bad,
                good: good.clone(),
            });)+
        )+
        out
    }};
}

fn proofs() -> Vec<Proof> {
    let int = |b: &str| body("(a: Int) -> Int", b);
    let hold = |held: &str| holding(held, "<p>Hi</p>");
    let data = || DATA.to_string();
    let dog = |top: &str| beside(&format!("type Dog = Dog {{ name: String }}\n\n{top}"));
    let old = |b: &str| {
        let dog = "type Dog = Dog { name: String, age: Int }";
        beside(&format!("{dog}\n\nfn renamed(dog: Dog) -> Dog {{ {b} }}"))
    };
    let imports = |written: &str| {
        let one = "fn one(names: List<String>) -> Int !{} {\n    List.length(names)\n}";
        format!("module Home\n\n{written}\n\n{one}\n")
    };
    let half = "fn half(n: Int) -> Result<Int, String> {\n    if n < 2 { Err(\"too small\") } else \
                { Ok(n) }\n}";
    let strings = |b: &str| body("(names: List<String>) -> Int", b);
    let both = |b: &str| body("(a: List<String>, b: List<String>) -> List<String>", b);
    let home =
        |view: &str| format!("module Home\n\npage Home() {{\n    route \"/\"\n\n    {view}\n}}\n");
    let whole = || home("view {\n        <title>Home</title>\n        <h1>Hello</h1>\n    }");
    let about = "page About() {\n    route \"/about\"\n\n    view {\n        \
                 <title>About</title>\n        <p>About</p>\n    }\n}";
    let theme = "signal theme: String = \"light\"\n    storage device \"theme\"\n    privacy \
                 Device\n    conflict last_write_wins";
    let takes = |ty: &str| beside(&format!("fn g(a: {ty}) -> Int {{ 1 }}"));
    let input = |on: &str| page(&format!("<label>Name <input {on} /></label>"));
    let reads = |event: &str, read: &str| input(&format!("on:{event}={{(e) => name = {read}}}"));
    let does = |on: &str| input(&format!("{on}={{() => count = 1}}"));
    let checkbox = |on: &str| input(&format!("type=\"checkbox\" checked={{open}} {on}"));
    let button = |on: &str| page(&format!("<button type=\"button\" {on}>Go</button>"));
    let form = |on: &str| {
        page(&format!(
            "<form {on}><button type=\"submit\">Go</button></form>"
        ))
    };
    let returns = |b: &str| page_with(&format!("view App() {{ return {b} }}"), "<App />");
    let any = || press("found = List.any(names, (name) => name == \"Ada\")");

    rows! {
        // --- words ---
        Word {
            "const" PW0007 beside("const x = 1;");
            "const" PW0007 beside("export const x = 1");
            "const" PW0005 hold("const x = 1");
            "const" PW0030 int("const x = 1\n    x");
            =>
            int("let x = 1\n    x + a");
            holding("signal x: Int = 1", "<p>{x}</p>");
        }
        Word {
            "var" PW0007 beside("var x = 1;");
            =>
            int("let mut x = 1\n    x = x + a\n    x");
            holding("signal x: Int = 1", "<p>{x}</p>");
        }
        Word {
            "function" PW0007 beside("function add(a, b) { return a + b; }");
            "function" PW0007 beside("export default async function add() { }");
            "function" PW0007 beside("const add = (a, b) => a + b");
            "function" PW0005 hold("function go() { }");
            =>
            press_with("fn add(a: Int, b: Int) -> Int { a + b }", "count = count + 1");
        }
        Word {
            "function App" PW0007 beside("function App() { return <p>Hi</p> }");
            "function App" PW0007 beside("export default function App({ name }) { return <p>Hi</p> }");
            "function App" PW0007 beside("const App = () => <p>Hi</p>");
            =>
            page_with("view App() { <p>Hi</p> }", "<App />");
        }
        Word {
            "class" PW0007 beside("class Dog { }");
            "interface" PW0007 beside("interface Dog { name: string }");
            "type {" PW0007 beside("type Dog = { name: String }");
            =>
            dog("fn bark(dog: Dog) -> String { \"{dog.name} barks\" }");
        }
        Word { "enum" PW0007 beside("enum Color { Red, Blue }"); => beside("type Color = Red | Blue"); }
        Word {
            "export" PW0007 beside("export fn one() -> Int { 1 }");
            "export" PW0007 beside("export default App");
            =>
            beside("fn one() -> Int { 1 }");
        }
        Word {
            "import" PW0007 imports("import React from \"react\"");
            "import" PW0007 imports("import React, {\n  useState,\n  useEffect,\n} from 'react'");
            "import" PW0007 imports("import type { Dog } from './dog'");
            "import" PW0001 imports("import { useState } from \"react\"");
            "import" PW0001 imports("import * as React from \"react\"");
            "import" PW0001 imports("import './App.css'");
            =>
            imports("import List\nimport context.{ current_user }");
        }
        Word { "await" PW0030 press("{ await save() }"); => data(); }
        Word {
            "try" PW0030 press("{ try { count = 1 } catch (e) { count = 2 } }");
            "throw" PW0030 int("throw new Error(\"too small\")");
            =>
            press_with(half, "match half(count) { Ok(n) => count = n, Err(why) => name = why }");
        }
        Word {
            "new" PW0030 dog("fn rex() -> Dog { new Dog(\"Rex\") }");
            =>
            dog("fn rex() -> Dog { Dog { name: \"Rex\" } }");
        }
        Word {
            "switch" PW0030 int("switch (a) {\n        case 1: 1\n    }");
            =>
            press("name = match size { 1 => \"small\", _ => \"large\" }");
        }
        Word {
            "for (" PW0018 strings("for (const n of names) { }\n    1");
            "for (" PW0018 strings("for n of names { }\n    1");
            "for (" PW0013 int("for (let i = 0; i < 3; i++) { }\n    1");
            =>
            strings("let mut n = 0\n    for name in names { n = n + String.length(name) }\n    n");
            int("let mut n = a\n    for i in List.range(0, 3) { n = n + i }\n    n");
        }

        // --- shapes ---
        Shape {
            "===" PW0009 body("(a: Int, b: Int) -> Bool", "a === b");
            "===" PW0009 press("found = count !== 1");
            "===" PW0009 page("{#if count === 1}<p>One</p>{/if}");
            =>
            body("(a: Int, b: Int) -> Bool", "a == b");
            page("{#if count != 1}<p>One</p>{/if}");
        }
        Shape {
            "++" PW0009 press("count++");
            "++" PW0009 press("count += 1");
            =>
            press("count = count + 1");
        }
        Shape {
            "--" PW0009 press("count--");
            "--" PW0009 press("count -= 1");
            =>
            press("count = count - 1");
        }
        Shape {
            "`" PW0009 press("name = `Hello ${name}`");
            "'" PW0009 press("name = 'Hello'");
            =>
            press("name = \"Hello {name}\"");
            press("name = \"Hello\"");
        }
        Shape {
            "? :" PW0001 press("count = open ? 1 : 2");
            "? :" PW0001 page("<p>{open ? 1 : 2}</p>");
            "? :" PW0030 body("(open: Bool) -> Int", "open ? 1 : 2");
            "? :" PW0009 page("{open ? <p>Hi</p> : null}");
            "? :" PW0030 page("{open ? null : <p>Hi</p>}");
            "? :" PW0009 page("{open ? (\n<p>Hi</p>\n) : (\n<p>No</p>\n)}");
            "? :" PW0009 page("{open\n? <p>Hi</p>\n: <p>No</p>}");
            =>
            press("count = if open { 1 } else { 2 }");
            page("{#if open}<p>Hi</p>{:else}<p>No</p>{/if}");
        }
        Shape {
            "&& <" PW0009 page("{open && <p>Hello</p>}");
            "&& <" PW0009 page("{open && (\n<p>Hi</p>\n)}");
            =>
            page("{#if open}<p>Hi</p>{/if}");
        }
        Shape {
            "[0]" PW0001 press("name = names[0]");
            "[0]" PW0001 page("<p>{names[0]}</p>");
            =>
            press("name = match List.get(names, 0) { Some(text) => text, None => \"\" }");
            press("name = String.slice(name, 0, 1)");
        }
        Shape {
            "[..." PW0009 both("[...a, ...b]");
            "[..." PW0009 press("names = [\"Ada\", ...names]");
            =>
            both("List.concat(a, b)");
            both("List.concat(a, [\"Ada\"])");
        }
        Shape { "{..." PW0001 old("Dog { ...dog, name: \"Rex\" }"); => old("Dog { name: \"Rex\", age: dog.age }"); }
        Shape {
            "/*" PW0007 beside("/** a note */");
            "/*" PW0009 int("/* a note */\n    1");
            "/*" PW0009 int("let x = 1 /* a note */\n    x");
            "/*" PW5019 page("{/* a note */}<p>Hi</p>");
            "/*" PW5019 page("{/* a note */}\n        <p>Hi</p>");
            "/*" PW0006 page("<ul>{/* <li>{name}</li> */}<li>a</li></ul>");
            "/*" PW0009 page("{/* <p>{name}</p> */}\n<p>Hi</p>");
            =>
            page_with("// a note", "<!-- a note --><p>Hi</p>");
        }
        Shape {
            "<" PW0007 "<h1>Hello</h1>\n".to_string();
            "<" PW0007 "<script>\n  let count = 0;\n</script>\n\n<p>{count}</p>\n".to_string();
            =>
            whole();
        }

        // --- names ---
        Name {
            "console.log" PW0021 press("console.log(count)");
            "console.error" PW0021 press("console.error(count)");
            =>
            page("<p>{count}</p>");
        }
        Name {
            "alert(" PW0021 press("alert(\"Hi\")");
            "window.alert" PW0021 press("window.alert(\"Hi\")");
            "document.getElementById" PW0021 press("document.getElementById(\"p\")");
            "document.querySelector" PW0021 press("document.querySelector(\"p\")");
            =>
            page("<button type=\"button\" on:press={() => name = \"Hi\"}>Go</button><p>{name}</p>");
        }
        Name {
            "window.location" PW0021 press("window.location = \"/about\"");
            "location.href" PW0021 press("location.href = \"/about\"");
            "history.back" PW0021 press("history.back()");
            "history.pushState" PW0021 press("history.pushState(1, 2, \"/about\")");
            =>
            page_with(about, "<a href=\"/about\">About</a>");
        }
        Name {
            "fetch(" PW0021 press("fetch(\"https://x\")");
            "fetch(" PW0030 press("{ let x = await fetch(\"https://x\") }");
            "axios" PW0021 press("axios.get(\"https://x\")");
            "async" PW0021 press("async () => count = 1");
            "useEffect" PW0021 hold("useEffect(() => { }, [])");
            "useLayoutEffect" PW0021 hold("useLayoutEffect(() => { }, [])");
            "onMount" PW0021 hold("onMount(() => { })");
            "$effect" PW0009 hold("$effect(() => { })");
            =>
            data();
        }
        Name {
            "localStorage.getItem" PW0021 press("localStorage.getItem(\"theme\")");
            "localStorage.setItem" PW0021 press("localStorage.setItem(\"theme\", \"dark\")");
            =>
            press_with(theme, "theme = \"dark\"");
        }
        Name {
            "useState" PW0030 hold("const [count, setCount] = useState(0)");
            "useState" PW0001 hold("let [count, setCount] = useState(0)");
            "useReducer" PW0021 hold("let state = useReducer(reduce, 0)");
            "$state" PW0009 hold("let count = $state(0)");
            =>
            press("count = count + 1");
        }
        Name {
            "useMemo" PW0021 hold("let next = useMemo(() => 1, [])");
            "$derived" PW0009 hold("let next = $derived(1)");
            "@const" PW0009 page("{@const next = 1}");
            =>
            page("<p>{count + 1}</p>");
        }
        Name {
            "props." PW0021 page("<p>{props.name}</p>");
            "$props" PW0009 hold("let name = $props()");
            =>
            page_with("view Card(name: String) { <p>{name}</p> }", "<Card name={name} />");
        }
        Name {
            "null" PW0021 int("null");
            "undefined" PW0021 int("if a == undefined { 1 } else { 2 }");
            =>
            body("(a: Int) -> Option<Int>", "if a > 1 { Some(a) } else { None }");
            press("count = match picked { Some(n) => n, None => 0 }");
        }
        Name {
            "while" PW0030 int("while a < 3 { }\n    1");
            "while" PW0021 int("while (a > 1) { f(1) }\n    1");
            =>
            int("let mut n = a\n    for i in List.range(0, 3) { n = n + i }\n    n");
            int("if a > 1 { f(a - 1) } else { a }");
        }

        // --- types ---
        Type { "string" PW0026 takes("string"); => takes("String"); }
        Type { "number" PW0026 takes("number"); => takes("Int, b: Float"); }
        Type { "boolean" PW0026 takes("boolean"); => takes("Bool"); }
        Type { "Array" PW0026 takes("Array<String>"); "[]" PW0005 takes("string[]"); => takes("List<String>"); }

        // --- members ---
        Member {
            "List.includes" PW0610 press("found = names.includes(\"Ada\")");
            "List.some" PW0610 press("found = names.some((n) => n == \"Ada\")");
            =>
            any();
        }
        Member { "List.push" PW0610 press("names.push(\"Ada\")"); => press("names = List.concat(names, [\"Ada\"])"); }
        Member {
            "List.forEach" PW0610 press("names.forEach((n) => count = 1)");
            =>
            press("{ let mut n = 0; for name in names { n = n + 1 }; count = n }");
        }
        Member { "String.toUpperCase" PW0610 press("name = name.toUpperCase()"); => press("name = String.to_upper(name)"); }
        Member { "String.toLowerCase" PW0610 press("name = name.toLowerCase()"); => press("name = String.to_lower(name)"); }
        Member { "String.includes" PW0610 press("found = name.includes(\"a\")"); => press("found = String.contains(name, \"a\")"); }
        Member {
            "String.startsWith" PW0610 press("found = name.startsWith(\"a\")");
            =>
            press("found = String.starts_with(name, \"a\")");
        }
        Member {
            "String.endsWith" PW0610 press("found = name.endsWith(\"a\")");
            =>
            press("found = String.ends_with(name, \"a\")");
        }
        Member { "String.substring" PW0610 press("name = name.substring(1, 3)"); => press("name = String.slice(name, 1, 3)"); }
        Member {
            "Int.toString" PW0610 press("name = count.toString()");
            "Bool.toString" PW0610 press("name = open.toString()");
            "String.toString" PW0610 press("name = name.toString()");
            =>
            press("name = \"{count}\"");
            press("name = \"{open} {name}\"");
        }
        Member {
            "target.value" PW0610 reads("input", "e.target.value");
            "target.value" PW0610 reads("change", "e.target.value");
            =>
            reads("input", "e.value");
            reads("change", "e.value");
        }
        Member {
            "target.checked" PW0610 checkbox("on:change={(e) => open = e.target.checked}");
            =>
            checkbox("on:press={() => open = !open}");
        }
        Member {
            "events.SubmitEvent.preventDefault" PW0610 form("on:submit={(e) => e.preventDefault()}");
            =>
            form("on:submit|prevent={() => count = 1}");
        }

        // --- events ---
        Event {
            "click" PW0001 button("@click=\"count = 1\"");
            "click" PW0001 button("(click)=\"go()\"");
            "click" PW0001 button("{onclick}");
            "click" PW5023 button("onClick={() => count = 1}");
            "click" PW5023 button("onclick=\"go()\"");
            "click" PW5022 button("on:click={() => count = 1}");
            "click" PW5054 button("v-on:click=\"go\"");
            =>
            button("on:press={() => count = 1}");
        }
        Event {
            "submit" PW0001 form("@submit.prevent=\"go()\"");
            "submit" PW5023 form("onSubmit={() => count = 1}");
            "submit" PW5054 form("x-on:submit.prevent=\"go()\"");
            =>
            form("on:submit|prevent={() => count = 1}");
        }
        Event {
            "input" PW5023 does("onInput");
            "change" PW5023 does("onChange");
            "change" PW5054 page("<input type=\"checkbox\" aria-label=\"Open\" v-model=\"open\">");
            "change" PW5054 page("<input x-model=\"open\" type=\"radio\" aria-label=\"Open\">");
            "change" PW5054 page("<select aria-label=\"Size\" v-model=\"size\"><option>1</option></select>");
            =>
            reads("input", "e.value");
            reads("change", "e.value");
            checkbox("on:press={() => open = !open}");
        }
        Event {
            "keyup" PW0001 page("<input aria-label=\"Name\" (keyup.enter)=\"go()\">");
            "keydown" PW5023 does("onKeyDown");
            "keyup" PW5022 does("on:keyup");
            "keypress" PW5023 does("onKeyPress");
            =>
            reads("keydown", "e.key");
        }

        // --- values ---
        Value {
            "\"\" +" PW0609 press("name = \"Hello \" + name");
            "\"\" +" PW0609 press("name = \"Hello \" + count");
            "\"\" +" PW0609 page("<p>{\"Hello \" + name}</p>");
            "\"\" +" PW0609 page("<p>{count + \" dogs\"}</p>");
            =>
            page("<p>{\"Hello {name}\"}</p>");
        }
        Value {
            "{list}" PW0609 page("<ul>{names}</ul>");
            "{list}" PW5055 page("<ul>{names.map((n) => <li>{n}</li>)}</ul>");
            "{list}" PW5055 page("<ul>{for n in names { <li>{n}</li> }}</ul>");
            =>
            page("<ul>{#each names as name (name)}<li>{name}</li>{/each}</ul>");
        }
        Value {
            ".length" PW6601 page("<p>{names.length}</p>");
            ".length" PW6601 page("{#if names.length > 0}<p>Hi</p>{/if}");
            ".length" PW6601 press("count = names.length");
            ".length" PW6601 press("name = name.trim");
            ".length" PW6601 page("<p>{names.join(\", \")}</p>");
            ".length" PW6601 press("name = name.trim()");
            ".length" PW6601 data().replace("{#each notes as", "<p>{notes.length}</p>\n        {#each notes as");
            =>
            press("count = List.length(names)");
            press_with("fn shout(name: String) -> String { String.trim(name) }", "name = shout(name)");
            page("<p>{List.length(names)} {String.join(names, \", \")} {String.trim(name)}</p>");
        }
        Value {
            "return <" PW5056 home("return <p>Hi</p>");
            "return <" PW5056 returns("<p>Hi</p>");
            "return <" PW5056 returns("(\n        <p>Hi</p>\n    )");
            =>
            whole();
            page_with("view App() { <p>Hi</p> }", "<App />");
        }

        // --- another framework's marks in a tag ---
        Tag {
            "*ngIf" PW0001 page("<p *ngIf=\"open\">Hi</p>");
            "v-if" PW5054 page("<p v-if=\"open\">Hi</p>");
            "x-if" PW5054 page("<template x-if=\"open\"><p>Hi</p></template>");
            =>
            page("{#if open}<p>Hi</p>{/if}");
        }
        Tag {
            "*ngFor" PW0001 page("<ul><li *ngFor=\"let name of names\">Hi</li></ul>");
            "v-for" PW5054 page("<ul><li v-for=\"name in names\">Hi</li></ul>");
            "x-for" PW5054 page("<template x-for=\"name in names\"><p>Hi</p></template>");
            =>
            page("<ul>{#each names as name (name)}<li>{name}</li>{/each}</ul>");
        }
        Tag {
            "[(ngModel)]" PW0001 page("<input aria-label=\"Name\" [(ngModel)]=\"name\">");
            "v-model" PW5054 page("<input aria-label=\"Name\" v-model=\"name\">");
            "v-model" PW5054 page("<textarea aria-label=\"Name\" v-model.trim=\"name\"></textarea>");
            "x-model" PW5054 page("<input type=\"email\" x-model=\"name\" aria-label=\"Name\">");
            =>
            page("<input aria-label=\"Name\" bind:value={name}>");
            page("<textarea aria-label=\"Name\" bind:value={name}></textarea>");
        }

        // --- another framework's names in a tag ---
        Tag {
            "v-else" PW5054 page("<p>Hi</p><p v-else>No</p>");
            "v-else-if" PW5054 page("<p>Hi</p><p v-else-if=\"found\">No</p>");
            =>
            page("{#if open}<p>Hi</p>{:else if found}<p>Yes</p>{:else}<p>No</p>{/if}");
        }
        Tag {
            "v-show" PW5054 page("<p v-show=\"open\">Hi</p>");
            "x-show" PW5054 page("<p x-show=\"open\">Hi</p>");
            =>
            page("<p hidden={!open}>Hi</p>");
        }
        Tag {
            "key" PW5054 page("<ul>{#each names as name (name)}<li key={name}>{name}</li>{/each}</ul>");
            =>
            page("<ul>{#each names as name (name)}<li>{name}</li>{/each}</ul>");
        }
        Tag {
            "v-bind:" PW5054 page("<p v-bind:title=\"name\">Hi</p>");
            "x-bind:" PW5054 page("<p x-bind:title=\"name\">Hi</p>");
            =>
            page("<p title={name}>Hi</p>");
        }
        Tag {
            "v-on:" PW5054 button("v-on:mouseenter=\"go\"");
            "x-on:" PW5054 button("x-on:mouseenter=\"go()\"");
            =>
            button("on:press={() => count = 1}");
        }
        Tag {
            "className" PW5054 page("<p className=\"big\">Hi</p>");
            "className" PW5054 page("<p className={name}>Hi</p>");
            "className" PW5054 page("<p classname=\"big\">Hi</p>");
            =>
            page("<p class=\"big\">Hi</p>");
        }
        Tag {
            "class:" PW5054 page("<p class:big={open}>Hi</p>");
            =>
            page("<p class={if open { \"big\" } else { \"\" }}>Hi</p>");
        }
        Tag {
            "htmlFor" PW5054 page("<label htmlFor=\"name\">Name</label><input id=\"name\">");
            =>
            page("<label for=\"name\">Name</label><input id=\"name\">");
        }
        Tag {
            "defaultValue" PW5054 input("defaultValue={name}");
            =>
            input("value={name}");
        }
        Tag {
            "defaultChecked" PW5054 input("type=\"checkbox\" defaultChecked={open}");
            =>
            input("type=\"checkbox\" checked={open}");
        }
    }
}

/// **A program with a habit is refused, and told what to write instead**: its
/// first refusal's help is the row's, alone.
#[test]
fn a_habit_is_told_what_it_is_written_as() {
    for p in proofs() {
        let help = of(p.place, p.spelling).map(|help| vec![help.to_string()]);
        let told = told(&p.bad);
        let first = told.first().map(|t| (t.0.as_str(), t.2.clone()));
        let wanted = help.map(|help| (p.code, help));
        assert_eq!(first, wanted, "`{}`:\n{}\n{told:#?}", p.spelling, p.bad);
    }
}

/// **And written as the help says, it compiles**: nothing is reported, of the
/// page, its handlers or its functions.
#[test]
fn a_program_written_as_its_help_says_checks_clean() {
    let mut read = std::collections::BTreeSet::new();
    for p in proofs() {
        for good in &p.good {
            if read.insert(good.clone()) {
                assert_eq!(told(good), Vec::new(), "`{}`:\n{good}", p.spelling);
            }
        }
    }
    assert!(read.len() > 40, "the programs were read: {}", read.len());
}

/// The code a help shows, each with whether it is said to be left out:
/// "leave out `export`", "with no `$`", "that is not `private`".
fn shown_in(help: &str) -> Vec<(&str, bool)> {
    let parts: Vec<&str> = help.split('`').collect();
    (1..parts.len())
        .step_by(2)
        .map(|i| {
            let before = parts[i - 1];
            let out = ["leave out ", " no ", " not "]
                .iter()
                .any(|w| before.ends_with(w));
            (parts[i], out)
        })
        .collect()
}

/// **What a help shows is what was compiled**: each piece of its code is in
/// the programs that prove it, `..` standing for anything, and what it says
/// to leave out is in none of them.
#[test]
fn the_code_a_help_shows_is_the_code_that_compiles() {
    let flat = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    for p in proofs() {
        let help = of(p.place, p.spelling).expect("a row");
        let good = flat(&p.good.join("\n"));
        for (code, left_out) in shown_in(help) {
            let mut rest = good.as_str();
            let all = code.split("..").map(flat).all(|piece| {
                let found = rest.find(&piece);
                rest = &rest[found.map_or(0, |at| at + piece.len())..];
                found.is_some()
            });
            assert_eq!(
                all, !left_out,
                "`{}`: `{code}` in the programs that prove it:\n{good}",
                p.spelling
            );
        }
    }
}

/// **Every row is proved**, and each of its spellings.
#[test]
fn no_habit_is_answered_on_belief() {
    let proved = proofs();
    for (place, spellings, _) in HABITS {
        for s in *spellings {
            assert!(
                proved.iter().any(|p| p.place == *place && p.spelling == *s),
                "{place:?} `{s}` is proved by no program"
            );
        }
    }
}

/// A help completes "To fix it, ..", as the playground prints it.
#[test]
fn a_help_is_one_plain_sentence() {
    for (_, spellings, help) in HABITS {
        // Its words alone: the code it shows may hold `..`.
        let words: String = help.split('`').step_by(2).collect();
        assert!(
            help.starts_with(|c: char| c.is_ascii_lowercase())
                && !help.ends_with('.')
                && !words.contains('.')
                && !help.contains('\n')
                && help.matches('`').count() % 2 == 0,
            "{spellings:?}: {help}"
        );
    }
}

/// Is what a refusal was given a habit's help? None at all is not.
fn is_a_habits(helps: &[String]) -> bool {
    helps
        .iter()
        .any(|help| HABITS.iter().any(|(_, _, h)| h == help))
}

/// **A name the program declares is never a habit's**, though it does not
/// resolve where it is used, since another module declares it: the help is what
/// it was, to import it.
#[test]
fn a_name_the_program_declares_is_no_habit() {
    for (other, uses) in [
        (
            "module net\n\nfn fetch(n: Int) -> Int { n }\n",
            "fn f() -> Int { fetch(1) }",
        ),
        (
            "module app.axios\n\nfn get() -> Int { 1 }\n",
            "fn f() -> Int { axios.get() }",
        ),
        (
            "module net\n\nopaque type string = String\n",
            "fn f(a: string) -> Int { 1 }",
        ),
        (
            "module net\n\nfn includes(a: Int) -> Int { a }\n",
            "fn f(a: List<Int>) -> Bool { a.includes(1) }",
        ),
    ] {
        let uses = format!("module Home\n\n{uses}\n");
        // The control: nothing declares it.
        assert!(is_a_habits(&told(&uses)[0].2), "{uses}");
        let told = told_with(&[("net.pw", other)], &uses);
        assert!(!told.is_empty(), "{uses}");
        for (_, message, helps) in &told {
            assert!(!is_a_habits(helps), "{message}: {helps:?}");
        }
    }
}

/// **A word the file names something by is no habit**, where the parser
/// reports it: its error keeps its own help. What an npm package's import names
/// is not the program's: under React's own first line, `useState` is answered.
#[test]
fn a_word_the_file_names_something_by_is_no_habit() {
    let separate = "write `;` between them, or the second on a line of its own";
    let uses = |first: &str| int_body(&format!("{first}\n    await a(1)"));
    for declares in [
        "let await = a",
        "let g = (await) => await",
        "let g = (await, b) => b",
    ] {
        assert_eq!(told(&uses(declares))[0].2, [separate], "{declares}");
    }
    let await_ = of(Word, "await").expect("a row");
    assert_eq!(told(&uses("let g = a"))[0].2, [await_]);

    let fetches = |import: &str| {
        let src = format!(
            "module Home\n\n{import}\n\nfn f() -> Int {{\n    let x = await fetch(1)\n}}\n"
        );
        told(&src).pop().expect("a refusal").2
    };
    let fetch = of(Name, "fetch(").expect("a row");
    assert_eq!(fetches("import net.{ fetch }"), [await_]);
    assert_eq!(fetches("import List"), [fetch]);
    assert_eq!(fetches("import { fetch } from \"undici\""), [fetch]);
    assert_eq!(
        fetches("import http, { get, fetch } from 'undici'"),
        [fetch]
    );
}

fn int_body(b: &str) -> String {
    body("(a: Int) -> Int", b)
}

/// **A comment or an import is told once, where it begins**, and nothing in it
/// is a habit, whatever its words are.
#[test]
fn a_comment_or_an_import_is_told_once() {
    let once = |src: &str, help: Option<&str>| {
        let told = told(src);
        assert_eq!(told[0].2, [help.expect("a row")], "{src}\n{told:#?}");
        let rest = told.iter().skip(1).filter(|t| is_a_habits(&t.2));
        assert_eq!(rest.count(), 0, "{src}\n{told:#?}");
    };
    let lines = "/*\n     * new things(1), don't export them\n     * const x = 1\n     */";
    for note in ["/* new things(1) */", lines] {
        once(&beside(note), of(Shape, "/*"));
        once(&int_body(&format!("{note}\n    1")), of(Shape, "/*"));
    }
    // One inside an element of a block is told where that element ends.
    let inside = "<main>{#if 1 == 1}<i>{/* a */}</i>{/if}</main>";
    let inside = told(&beside("").replace("<p>Hi</p>", inside));
    let named = inside
        .iter()
        .filter(|t| t.2 == [of(Shape, "/*").expect("a row")]);
    assert_eq!(named.count(), 1, "{inside:#?}");
    once(
        &beside("import {\n  a,\n} from 'const x = 1'"),
        of(Word, "import"),
    );
    // A module's import before it is not part of it.
    let src = "module Home\n\nimport List, String\nimport React from \"react\"\n";
    assert!(!is_a_habits(&told(src)[0].2), "{:?}", told(src));
}

/// The guide's table: what each row's first cell is a habit of.
const GUIDE: &[(&str, Place, &[&str])] = &[
    ("`const x = 1`", Word, &["const"]),
    ("`useState(0)`", Name, &["useState"]),
    ("`useEffect(..)`", Name, &["useEffect"]),
    ("`function add(a, b) { .. }`", Word, &["function"]),
    ("`function App() { return .. }`", Word, &["function App"]),
    ("`props.name`", Name, &["props."]),
    ("`className=\"big\"`", Tag, &["className"]),
    ("`htmlFor=\"name\"`", Tag, &["htmlFor"]),
    ("`onClick={..}`, `@click`, `(click)`", Event, &["click"]),
    ("`{open && <p>Hello</p>}`", Shape, &["&& <"]),
    ("`{names.map(..)}`", Value, &["{list}"]),
    ("`open ? 1 : 2`", Shape, &["? :"]),
    ("`a === b`", Shape, &["==="]),
    ("a template literal", Shape, &["`"]),
    ("`null`", Name, &["null"]),
    ("`fetch(..)`", Name, &["fetch("]),
    (
        "`string`, `number`, `boolean`",
        Type,
        &["string", "number", "boolean"],
    ),
];

/// The code in a line of Markdown.
fn code_in(text: &str) -> impl Iterator<Item = &str> {
    text.split('`').skip(1).step_by(2)
}

/// **What the guide's table says is what the compiler says**, of that habit:
/// each row's first cell is code a program with the habit holds, and each
/// piece of Pleris beside it is in that habit's help, word for word.
#[test]
fn the_guides_table_says_what_the_compiler_says() {
    let page = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/guide/errors.md");
    let page = std::fs::read_to_string(page).expect("the guide");
    let rows: Vec<Vec<&str>> = page
        .lines()
        .skip_while(|l| *l != "| You write | Pleris writes |")
        .skip(2)
        .take_while(|l| l.starts_with('|'))
        .map(|l| l.trim_matches('|').split('|').map(str::trim).collect())
        .collect();
    let written: Vec<&str> = rows.iter().filter_map(|r| r.first().copied()).collect();
    let habits: Vec<&str> = GUIDE.iter().map(|(written, _, _)| *written).collect();
    assert_eq!(written, habits, "the rows are the habits this test reads");
    let proofs = proofs();
    for (row, (written, place, spellings)) in rows.iter().zip(GUIDE) {
        assert_eq!(row.len(), 2, "{row:?}");
        for code in code_in(written) {
            let holds = |src: &str| {
                let mut rest = src;
                code.split("..").all(|piece| {
                    let found = rest.find(piece.trim_end());
                    rest = &rest[found.map_or(0, |at| at + piece.trim_end().len())..];
                    found.is_some()
                })
            };
            assert!(
                proofs
                    .iter()
                    .any(|p| p.place == *place && spellings.contains(&p.spelling) && holds(&p.bad)),
                "no program with {spellings:?} holds `{code}`"
            );
        }
        for code in code_in(&row.concat()[written.len()..]) {
            let shown =
                |s: &&str| of(*place, s).is_some_and(|help| help.contains(&format!("`{code}`")));
            assert!(
                spellings.iter().any(shown),
                "the help of {spellings:?} does not show `{code}`: {row:?}"
            );
        }
    }
}

/// The two sides of `"Hello " + count` are each refused, and told one thing.
#[test]
fn both_errors_of_a_sum_say_the_same() {
    let told = told(&press("name = \"Hello \" + count"));
    assert_eq!(told.len(), 2, "{told:?}");
    assert!(
        told[0].2 == told[1].2 && is_a_habits(&told[0].2),
        "{told:?}"
    );
}

/// **A line is answered once**: the errors after its first, which the habit
/// made, do not repeat it.
#[test]
fn a_habit_is_answered_once_on_its_line() {
    let both = "(a: List<Int>, b: List<Int>) -> List<Int>";
    for src in [
        body("(s: String) -> String", "`Hello ${s}`"),
        body(both, "[...a, ...b]"),
    ] {
        let told = told(&src);
        let answered: Vec<bool> = told.iter().map(|t| is_a_habits(&t.2)).collect();
        assert!(told.len() > 2 && answered[0], "{told:?}");
        assert!(!answered[1..].contains(&true), "{told:?}");
    }
}

/// The program `src`, with text of two, three and four bytes a letter.
fn beyond_ascii(src: &str) -> String {
    src.replace("Hi", "H\u{e9} \u{65e5}\u{672c} \u{1f600}")
        .replace("Hello", "H\u{e9}llo\u{2019}")
        .replace("a note", "une note \u{2014} \u{e9}crite")
}

/// Reading a habit never fails, wherever a file being typed stops: the parser
/// at each letter of each program, and every check at some of them.
#[test]
fn a_file_cut_anywhere_is_still_read() {
    let mut bads: Vec<String> = proofs().into_iter().map(|p| p.bad).collect();
    bads.push("const (x) = 1".to_string());
    bads.push("export".to_string());
    bads.push("export default async".to_string());
    bads.push("import React, { useState } from".to_string());
    bads.push("import '".to_string());
    bads.push("/*".to_string());
    bads.push("/* \u{e9}".to_string());
    bads.push("fn f() -> Int { a ? <".to_string());
    // Many programs begin alike, and a beginning is read once.
    let mut read = std::collections::HashSet::new();
    let (mut parsed, mut checked) = (0, 0);
    for (n, bad) in bads.iter().map(|b| beyond_ascii(b)).enumerate() {
        for (i, (at, _)) in bad.char_indices().enumerate() {
            if !read.insert(bad[..at].to_string()) {
                continue;
            }
            let cut = pw_syntax::parse_tree(&bad[..at]);
            assert_eq!(pw_syntax::tree_text(&cut.green), bad[..at]);
            parsed += 1;
            // At another letter of each program, so that all kinds are met.
            if i % 149 == n % 149 {
                for (_, message, _) in told(&bad[..at]) {
                    assert!(!message.is_empty());
                }
                checked += 1;
            }
        }
    }
    assert!(parsed > 10_000 && checked > 80, "{parsed}, {checked}");
}

macro_rules! controls {
    ($($what:literal $src:expr;)+) => { vec![$(($what, $src)),+] };
}

/// **Programs with no habit in them**, or none that is known to be one: a
/// mistyped program, text, a value of a kind the example is not of. What each
/// is told is what it was told before ADR-0463.
///
/// Each was answered with some habit's help until an independent review.
fn controls() -> Vec<(&'static str, String)> {
    let half = "type Dog = Dog { age: Int, name: String }\n\nfn half(n: Int) -> Result<Int, \
                String> { Ok(n) }";
    let tries = |what: &str| body_with(half, "(a: Int) -> Result<Dog, String>", what);
    let home = |rest: &str| format!("module Home\n\n{rest}\n\nfn one() -> Int {{ 1 }}\n");
    let priced = |ty: &str, b: &str| body(&format!("(prices: {ty}, name: String) -> String"), b);
    let map = "Map<String, String>";
    let untitled = |src: String| src.replace("<title>Home</title>", "");
    let ratio = |what: &str| {
        let ratio = format!("{SIGNALS}    signal ratio: Float = 1.5\n");
        press(what).replacen(SIGNALS, &ratio, 1)
    };
    let field = |read: &str| {
        page(&format!(
            "<label>Name <input on:input={{(e) => {read}}} /></label>"
        ))
    };
    let one = "view Card(n: Option<Int>) {\n    match n {\n        Some?(one) => <p>One : \
               {one}</p>,\n        None => <p>No</p>,\n    }\n}";
    let app = "view App() {\n    let n = 1\n    <p>Free to return <b>it</b></p>\n}";
    let tea =
        "type Tea = Tea { name: String }\n\nfn best() -> Tea !{} {\n    Tea { name: \"Assam\" }\n}";
    let mut out = controls! {
        // --- a `?` that asks nothing ---
        "a comma left out after `?`" tries("Ok(Dog { age: half(a)? name: \"Rex\" })");
        "a `let` after `?`" tries("let n = half(a)? let m: Int = 2\n    Err(\"no\")");
        "a `let` after `?`, a space before it" tries("let n = half(a) ? let m: Int = 2\n    Err(\"no\")");
        "a comparison after `?`" tries("let small = half(a)? < a a\n    Err(\"no\")");
        "a `?` before a field's `:`" tries("Ok(Dog { age?: a, name: \"Rex\" })");
        "a `?` in a type" holding("signal items: List?<String> = [\"a\"]", "<p>Hi</p>");
        "a `?` in a pattern, whose arm's text has a `:`" beside(one);

        // --- one letter too many or too few ---
        "a `+` twice between values" press("count = count ++ 1");
        "a quote in text whose tag lost its `<`" page("<p>a</p>p>The store's and the shop's logos</p>");
        "a backtick typed by itself" press("name = name`");
        "a `'` typed after `import`" home("import' List");
        "a `.` typed before what an import names" home("import .List{ range }");
        "a string after a module's import" home("import List \"lists\"");
        "two modules on one line" home("import List, String");
        "a comment that goes on with no `//`" beside("// The page lists what\n`names` holds, in order.");
        "a `)` left out, before a function given a name" tries("let b = half(a\n    let g = n => n\n    Err(\"no\")");
        "a `<` between declarations" beside("< 5");
        "a block's end by itself" page("{/if}");
        "two values after `&&`" press("open = open && found");

        // --- brackets that index no list ---
        "text in brackets" priced(map, "prices[\"tea\"]");
        "a name in brackets" priced(map, "prices[name]");
        "a list on its own" priced(map, "prices [0]");
        "a list's type in brackets" priced("List[String]", "\"a\"");
        "a `[` typed after a value in a list" press("names = List.concat([name[], names)");

        // --- text that reads as code ---
        "a page with no title, whose text says `return`" untitled(page("<p>Free to return <b>it</b></p>"));
        "a view whose text says `return`" page_with(app, "<App />");

        // --- what the example does not say ---
        "text added to a number" press("count = count + name");
        "text less a number" press("name = \"a \" - 1");
        "text joined in an attribute" page("<p title={\"Hello \" + name}>Hi</p>");
        "text joined to a `Float`" ratio("name = \"a \" + ratio");
        "a `Float` joined to text" ratio("name = ratio + \" a\"");
        "text joined to a list" press("name = \"a \" + names");
        "a list as an attribute" page("<p title={names}>Hi</p>");
        "an `Option` as text" page("<p>{picked}</p>");
        "a record as text" page_with(tea, "<p>{best()}</p>");
        "an event's target by itself" field("name = e.target");
        "another field of a target" field("name = e.target.id");
        "a date" press("{ let d = new Date() }");
        "a type a parameter is of" beside("fn f(born: Date) -> Int { let now = new Date() 1 }");
        "a sound" press("{ let d = new Audio(\"a.mp3\") }");
        "a key event's value" page("<input aria-label=\"Name\" on:keydown={(e) => name = e.target.value}>");
        "an event the platform has no word for" field("1").replace("on:input", "on:mouseenter");
        "what the build refuses, and calls no member" holding("let count = 1 + 2", "<p>{count}</p>");
    };
    // A page's text, let out of its page by a `}` too many, and read as code
    // after a `{` too many.
    for text in [
        "<p>b</p>",
        "new things, export them",
        "export them to a shop",
        "const and class are words",
        "function follows form",
        "try them, or throw them away",
        "await the return of it",
        "case one: we ship it",
        "switch to a shop",
        "while stocks last",
        "null and void",
        "try our <a href=\"/tea\">tea</a>",
        "new teas (six of them)",
        "import them from a shop",
        "await delivery (two days)",
        "throw them away (all of them)",
    ] {
        let src = beside(&format!("view Card() {{\n    <p>a</p>}}\n    {text}\n}}"));
        out.push(("text after a `}` too many", src));
    }
    for text in [
        "await delivery.",
        "or throw away.",
        "or throw(away) the box.",
        "new cards.",
    ] {
        let src = page(&format!("<p>Pay here {{ {text}</p>"));
        out.push(("text after a `{` too many", src));
    }
    // A record's field, or a noun, a letter away from what is declared.
    for read in [
        "document.title",
        "location.city",
        "history.length",
        "window.price",
        "console.name",
        "alert",
        "fetch",
        "props",
        "location.hrefs",
    ] {
        out.push(("a noun in a page", page(&format!("<p>{{{read}}}</p>"))));
    }
    out
}

/// What the compiler at `875152537`, the last before ADR-0463, said of each
/// program: a `==` line naming it, then each refusal's code, line, column and
/// message, and its helps. Three are what ADR-0469 made of them: what is
/// wrong in a `{ }` is told once, where "expected `}`" had followed it. What
/// a declaration may start with has `test` too, since ADR-0465. And what
/// a page computes in a `let` is told where its view reads it (ADR-0486).
const BEFORE: &str = include_str!("habits_before.txt");

/// **What is no habit is told what it was told before**, help and all.
#[test]
fn what_is_no_habit_is_told_what_it_was() {
    let controls = controls();
    let before: Vec<&str> = BEFORE.split("== ").skip(1).collect();
    assert_eq!(before.len(), controls.len(), "each program is recorded");
    let mut told_now = Vec::new();
    for ((what, src), before) in controls.iter().zip(before) {
        let mut now = format!("{what}\n");
        for r in refusals(&[("Home.pw", src)]) {
            now += &format!("{} {}:{} {}\n", r.code, r.line, r.column, r.message);
            r.helps
                .iter()
                .for_each(|help| now += &format!("    {help}\n"));
        }
        assert!(before.lines().count() > 1, "{what}: refused");
        if now != before {
            told_now.push(now);
        }
    }
    assert_eq!(told_now, Vec::<String>::new());
}

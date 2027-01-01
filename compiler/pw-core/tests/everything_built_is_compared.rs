//! **What `told_apart` compares is everything that is built** (ADR-0486).
//!
//! `spelled_otherwise.rs` says that a local's name changes nothing, by what `told_apart` tells of
//! two builds. What that leaves out, a name could change unseen. It left out each word that either
//! spelling had, until 2027-01-01, and two reviews found what it hid.
//!
//! So each value in what is built of the programs written for it is changed here, one at a time: a
//! name to another that stands in such a place, a number, a text, an entry left out. Each must be
//! told otherwise then, but for a template's `schema`: it is a hash of the template as it is
//! written, its names with it, and what it is a hash of is compared. So is a handler's identity,
//! which is told by the handler that it finds.
//!
//! The components, the modules, the contracts, and what is made of declarations alone are told as
//! they are, and nothing here changes them.

use std::collections::{BTreeMap, BTreeSet};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};

use pw_core::backend::wasm::Encoding;
use pw_core::build::{Build, build};
use pw_core::check::Unit;
use pw_core::lower::lower_file;
use pw_syntax::parse_tree;
use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;

mod told_apart;

fn sources_in(dir: &str) -> Vec<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let all = std::fs::read_dir(root.join(dir)).unwrap_or_else(|e| panic!("{dir}: {e}"));
    let all = all.map(|e| e.expect("an entry").path());
    let mut all: Vec<PathBuf> = all
        .filter(|p| p.extension().is_some_and(|x| x == "pw"))
        .collect();
    all.sort();
    all
}

/// What is built of the file, without its components: they are told as they are.
fn built(file: &Path) -> Option<(Build, told_apart::Own)> {
    let mut files = sources_in("packages/pw-std");
    files.extend(sources_in("packages/pw-platform-web"));
    files.push(file.to_path_buf());
    let units: Vec<Unit> = (files.iter())
        .map(|p| {
            let src = std::fs::read_to_string(p).expect("a source");
            let path = p.display().to_string();
            let hir = lower_file(&src, &parse_tree(&src).green);
            Unit { path, hir, src }
        })
        .collect();
    let mut built = build(&units).ok()?;
    built.components.clear();
    Some((built, told_apart::own(&units)))
}

/// Each place in `value`, and what kind of place it is: its path, without the places in lists.
fn places(value: &Value, at: &str, kind: &str, out: &mut Vec<(String, String)>) {
    out.push((at.to_string(), kind.to_string()));
    match value {
        Value::Array(all) => {
            for (i, v) in all.iter().enumerate() {
                places(v, &format!("{at}/{i}"), kind, out);
            }
        }
        Value::Object(all) => {
            for (name, v) in all {
                let step = name.replace('~', "~0").replace('/', "~1");
                // By what it is in, so that the rows' paths are beside each other at any depth.
                places(v, &format!("{at}/{step}"), &format!("/{name}"), out);
            }
        }
        _ => {}
    }
}

/// `of` with one place of it changed, each that there is, and what was done there.
fn changed<T: Serialize + DeserializeOwned + PartialEq>(of: &T) -> Vec<(String, T)> {
    let whole = serde_json::to_value(of).expect("it is written");
    let mut all = Vec::new();
    places(&whole, "", "", &mut all);
    let mut beside: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for (at, kind) in &all {
        if let Some(Value::String(s)) = whole.pointer(at) {
            beside.entry(kind).or_default().insert(s);
        }
    }
    let mut out = Vec::new();
    let mut put = |said: String, other: Value| {
        if let Ok(other) = serde_json::from_value::<T>(other)
            && other != *of
        {
            out.push((said, other));
        }
    };
    for (at, kind) in &all {
        let here = whole.pointer(at).expect("a place");
        let others: Vec<Value> = match here {
            Value::String(s) => {
                let others = beside[kind.as_str()].iter().filter(|o| *o != s);
                let others = others.map(|o| o.to_string()).chain(["zz".to_string()]);
                others.map(Value::String).collect()
            }
            Value::Number(n) => n.as_u64().map(|n| Value::from(n + 1)).into_iter().collect(),
            Value::Bool(b) => vec![Value::Bool(!b)],
            Value::Array(all) => (0..all.len())
                .map(|i| {
                    let mut fewer = all.clone();
                    fewer.remove(i);
                    Value::Array(fewer)
                })
                .collect(),
            Value::Object(all) => (all.keys())
                .map(|k| {
                    let mut fewer = all.clone();
                    fewer.remove(k);
                    Value::Object(fewer)
                })
                .collect(),
            Value::Null => Vec::new(),
        };
        for other in others {
            let said = format!("{at}: {here} is {other}");
            let mut changed = whole.clone();
            *changed.pointer_mut(at).expect("a place") = other;
            put(said, changed);
        }
    }
    out
}

/// `text` with each word of it another, in turn.
fn misspelled(text: &str) -> Vec<(String, String)> {
    let word = |c: char| c.is_alphanumeric() || c == '_';
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(i) = text[from..].find(word) {
        let start = from + i;
        let end = text[start..]
            .find(|c| !word(c))
            .map_or(text.len(), |n| start + n);
        let other = format!("{}zz9{}", &text[..start], &text[end..]);
        let line = text[..start].matches('\n').count() + 1;
        out.push((format!("line {line}: {} is zz9", &text[start..end]), other));
        from = end;
    }
    out
}

/// What was changed, and was told as it was.
struct Asked<'a> {
    built: &'a mut Build,
    own: &'a told_apart::Own,
    as_it_is: Vec<String>,
    asked: usize,
    unseen: Vec<String>,
}

impl Asked<'_> {
    /// Each of `all` put where `place` is, and taken out again.
    fn each<T>(&mut self, what: &str, all: Vec<(String, T)>, place: impl Fn(&mut Build) -> &mut T) {
        for (said, mut other) in all {
            std::mem::swap(place(self.built), &mut other);
            // A plan that names nothing of its template is told so by a panic.
            let told = catch_unwind(AssertUnwindSafe(|| told_apart::made(self.built, self.own)));
            std::mem::swap(place(self.built), &mut other);
            if said.starts_with("/schema: ") {
                continue;
            }
            self.asked += 1;
            if told.is_ok_and(|told| told == self.as_it_is) {
                self.unseen.push(format!("{what}{said}"));
            }
        }
    }
}

fn encoded<T>(module: &mut Encoding<T>) -> &mut T {
    match module {
        Encoding::Encoded(m) => m,
        _ => panic!("it compiled"),
    }
}

#[test]
fn each_thing_that_is_built_is_compared() {
    let (mut asked, mut unseen) = (0, Vec::new());
    std::panic::set_hook(Box::new(|_| {}));
    for file in sources_in("compiler/pw-core/tests/fixtures/spelled") {
        let Some((mut built, own)) = built(&file) else {
            continue;
        };
        let as_it_is = told_apart::made(&built, &own);
        let mut a = Asked {
            built: &mut built,
            own: &own,
            as_it_is,
            asked: 0,
            unseen: Vec::new(),
        };
        for i in 0..a.built.templates.len() {
            let all = changed(&a.built.templates[i]);
            a.each("template", all, |b| &mut b.templates[i]);
        }
        for i in 0..a.built.pages.len() {
            let Ok(plan) = &a.built.pages[i].plan else {
                continue;
            };
            let all = changed(plan);
            a.each("page", all, |b| b.pages[i].plan.as_mut().expect("a plan"));
        }
        let all = changed(&a.built.graph);
        a.each("graph", all, |b| &mut b.graph);
        for i in 0..a.built.handlers.len() {
            let Encoding::Encoded(m) = &a.built.handlers[i].module else {
                continue;
            };
            let all = misspelled(&m.source);
            a.each("handler ", all, |b| {
                &mut encoded(&mut b.handlers[i].module).source
            });
        }
        for i in 0..a.built.computed.len() {
            let Ok(source) = &a.built.computed[i].module else {
                continue;
            };
            let all = misspelled(source);
            a.each("computed ", all, |b| {
                b.computed[i].module.as_mut().expect("a module")
            });
        }
        for i in 0..a.built.speculations.len() {
            let Encoding::Encoded(m) = &a.built.speculations[i].module else {
                continue;
            };
            let (texts, bindings) = (misspelled(&m.source), changed(&m.bindings));
            let (commands, regions) = (changed(&m.commands), changed(&m.regions));
            a.each("speculation ", texts, |b| {
                &mut encoded(&mut b.speculations[i].module).source
            });
            a.each("speculation's bindings", bindings, |b| {
                &mut encoded(&mut b.speculations[i].module).bindings
            });
            a.each("speculation's commands", commands, |b| {
                &mut encoded(&mut b.speculations[i].module).commands
            });
            a.each("speculation's regions", regions, |b| {
                &mut encoded(&mut b.speculations[i].module).regions
            });
        }
        asked += a.asked;
        let name = file.file_name().expect("a name").display().to_string();
        unseen.extend(a.unseen.iter().map(|u| format!("{name}: {u}")));
    }
    let _ = std::panic::take_hook();
    println!("{asked} changes, {} unseen", unseen.len());
    assert!(asked > 3000, "{asked} changes");
    assert!(
        unseen.is_empty(),
        "{}:\n{}",
        unseen.len(),
        unseen.join("\n")
    );
}

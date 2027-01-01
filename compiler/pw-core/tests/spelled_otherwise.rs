//! **How a local is spelled changes nothing** (ADR-0063, amended 2027-01-01).
//!
//! A name means the binding it is written in, so a program with a `let`, an arm's name or a
//! loop's spelled otherwise is the same program, whatever else has the new spelling: a command, a
//! signal of another page, or a local of the same function. Each rule was asked that of itself, in
//! `names_mean_their_binding.rs`, and the next rule was not.
//!
//! Here each program of the repository is written again with its locals spelled as something else
//! it holds, and what the compiler tells and compiles is compared. The scopes are the compiler's
//! own (`lexical`): a spelling that would bind another use is not tried.
//!
//! `PW_SPELLINGS=20` asks each program twenty times, and the test a sample of them once.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use pw_core::build::build;
use pw_core::check::{Unit, check_program_sources};
use pw_core::hir::{Decl, DeclId, DeclKind, Expr, ExprId, Hir, Node, Pattern};
use pw_core::lexical::{Binder, Lexical};
use pw_core::lower::lower_file;
use pw_syntax::parse_tree;

/// One declaration of each kind, whose names the locals are given: no program's own.
const NAMESAKES: &str = "\n\n\
    opaque type NmKey = String\n\
    type NmShop = NmShop { count: Int }\n\
    type NmCase = NmOne(Int) | NmTwo\n\
    let nmlet = 3\n\
    signal nmsignal: Int = 0\n    storage  device \"nm\"\n    privacy  Device\n    \
    conflict last_write_wins\n    version  1\n\
    fn nmfn(a: Int) -> Int !{} { a }\n\
    user fn nmuser(a: Int) -> Int !{} { a }\n\
    fn nmread(a: Int) -> Int !{ database.read<NmShop> }\n    host \"nm:data/items#read\"\n\
    command nmcmd(a: Int) -> Result<Int, String>\n    requires Anyone\n    idempotent_by NmKey\n\
    { Ok(a) }\n\
    query nmquery(a: Int) -> Int !{}\n    freshness 5.minutes\n{ a }\n";

/// Those names, a member's, and the words that the language reads somewhere and keeps nowhere.
const NAMED: [&str; 25] = [
    "nmlet",
    "nmsignal",
    "nmfn",
    "nmuser",
    "nmread",
    "nmcmd",
    "nmquery",
    "count",
    "todo",
    "scope",
    "detached",
    "view",
    "acquire",
    "resumable",
    "cache",
    "session",
    "log",
    "key",
    "NmShop",
    "NmOne",
    "NmTwo",
    "Some",
    "None",
    "Ok",
    "Err",
];

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn sources_in(dir: &str) -> Vec<PathBuf> {
    let mut all: Vec<PathBuf> = std::fs::read_dir(root().join(dir))
        .unwrap_or_else(|e| panic!("{dir}: {e}"))
        .map(|e| e.expect("an entry").path())
        .filter(|p| p.extension().is_some_and(|x| x == "pw"))
        .collect();
    all.sort();
    all
}

fn hir(src: &str) -> Hir {
    lower_file(src, &parse_tree(src).green)
}

/// A binding of a file: the declaration it is made in, and which of its bindings.
type Bound = (DeclId, Binder);

/// Each use of a local in a file, where it is written, and the binding it means.
fn uses(hir: &Hir) -> Vec<(DeclId, ExprId, Bound)> {
    let scopes: BTreeMap<DeclId, Lexical> = hir
        .all_decls()
        .filter_map(|(id, _)| Some((id, Lexical::build_in(hir, id)?)))
        .collect();
    let mut all = Vec::new();
    for (id, lexical) in &scopes {
        let body = hir.body(hir.decl(*id).terms_body().expect("a body"));
        for (e, x, _) in body.exprs() {
            if !matches!(x, Expr::Name(_)) {
                continue;
            }
            let Some(mut b) = lexical.binder(e) else {
                continue;
            };
            let mut at = *id;
            while let Binder::Outer(n) = b {
                let (outer, binder) = scopes[&at]
                    .outer_bindings()
                    .nth(n as usize)
                    .expect("an outer binding");
                (at, b) = (outer, binder);
            }
            all.push((*id, e, (at, b)));
        }
    }
    all
}

/// A file without its spellings: each expression, element and pattern, with what a caller or a
/// field names kept apart, for that is no local's spelling.
fn shape(hir: &Hir, unspelled: &dyn Fn(&str) -> String) -> Vec<String> {
    let mut all = Vec::new();
    let mut given = |names: String| all.push(names);
    for (_, d) in hir.all_decls() {
        let Some(body) = d.terms_body().map(|b| hir.body(b)) else {
            continue;
        };
        // What a resumable handler lists is a name and no field.
        let mut lists = BTreeSet::new();
        for (_, x, _) in body.exprs() {
            if let Expr::Lambda {
                descriptor: Some(d),
                ..
            } = x
            {
                lists.extend(body.walk_from(*d));
            }
        }
        for (e, x, _) in body.exprs() {
            match x {
                Expr::Record { fields, .. } if !lists.contains(&e) => {
                    let names: Vec<&str> = fields.iter().map(|f| f.name.as_str()).collect();
                    given(format!("{e:?} {names:?}"));
                }
                Expr::Call { args, .. } => {
                    let names: Vec<_> = args.iter().map(|a| a.name.clone()).collect();
                    given(format!("{e:?} {names:?}"));
                }
                Expr::Template { roots, .. } => {
                    for n in body.walk_markup(roots) {
                        if let Node::Element { attrs, .. } = body.node(n) {
                            let names: Vec<&str> = attrs.iter().map(|a| a.name.as_str()).collect();
                            given(format!("{n:?} {names:?}"));
                        }
                        given(unspelled(&format!("{:?}", body.node(n))));
                    }
                }
                _ => {}
            }
            given(unspelled(&format!("{x:?}")));
        }
    }
    all
}

/// `text` with each of `names`, where it is a word, written `~`, and each span left out.
fn without(text: &str, names: &BTreeSet<String>) -> String {
    let mut out = String::new();
    let mut word = String::new();
    let flush = |word: &mut String, out: &mut String| {
        out.push_str(if names.contains(word.as_str()) {
            "~"
        } else {
            word
        });
        word.clear();
    };
    for c in text.chars() {
        if c.is_alphanumeric() || c == '_' {
            word.push(c);
        } else {
            flush(&mut word, &mut out);
            out.push(c);
        }
    }
    flush(&mut word, &mut out);
    out
}

/// A span is two numbers, which a longer name moves.
fn placeless(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(i) = rest.find("..") {
        let before = rest[..i].trim_end_matches(|c: char| c.is_ascii_digit());
        let after = rest[i + 2..].trim_start_matches(|c: char| c.is_ascii_digit());
        let span = before.len() < i && after.len() < rest.len() - i - 2;
        out.push_str(if span { before } else { &rest[..i] });
        out.push_str(if span { "@" } else { ".." });
        rest = if span { after } else { &rest[i + 2..] };
    }
    out + rest
}

/// One binding of a file, and each place its name is written.
#[derive(Debug, Clone)]
struct Local {
    bound: Bound,
    name: String,
    at: Vec<std::ops::Range<usize>>,
}

/// `src` with each of `change`'s locals spelled as the name beside it.
fn spelled(src: &str, change: &[(Local, String)]) -> String {
    let mut edits: Vec<(std::ops::Range<usize>, &str)> = Vec::new();
    for (local, new) in change {
        edits.extend(local.at.iter().map(|r| (r.clone(), new.as_str())));
    }
    edits.sort_by_key(|(r, _)| r.start);
    let mut out = String::new();
    let mut from = 0;
    for (r, new) in edits {
        if r.start < from {
            continue;
        }
        out.push_str(&src[from..r.start]);
        out.push_str(new);
        from = r.end;
    }
    out + &src[from..]
}

/// A file as it was first spelled.
struct Spelled<'a> {
    src: &'a str,
    hir: Hir,
    uses: Vec<(DeclId, ExprId, Bound)>,
}

impl<'a> Spelled<'a> {
    fn of(src: &'a str) -> Self {
        let hir = hir(src);
        let uses = uses(&hir);
        Spelled { src, hir, uses }
    }

    /// Whether `change` changes how its locals are spelled, and nothing else.
    fn is_the_same_with(&self, change: &[(Local, String)]) -> bool {
        let changed = hir(&spelled(self.src, change));
        let names = spellings(change);
        let of = |h: &Hir| shape(h, &|t| without(&placeless(t), &names));
        // Which parameters take the name of one before: none that did not.
        let twice = |h: &Hir| -> Vec<(DeclId, usize)> {
            let named_twice = |ps: &[pw_core::hir::Param]| {
                let names: BTreeSet<&String> = ps.iter().map(|p| &p.name).collect();
                ps.len() - names.len()
            };
            h.all_decls()
                .map(|(id, d)| (id, named_twice(&d.params)))
                .collect()
        };
        self.uses == uses(&changed)
            && twice(&self.hir) == twice(&changed)
            && of(&self.hir) == of(&changed)
    }
}

fn spellings(change: &[(Local, String)]) -> BTreeSet<String> {
    let both = change.iter().flat_map(|(l, n)| [l.name.clone(), n.clone()]);
    both.collect()
}

/// Every local of `src` whose name can be changed where it is bound and used, and nowhere else.
fn locals(file: &Spelled<'_>) -> Vec<Local> {
    let (src, h) = (file.src, &file.hir);
    let mut all: BTreeMap<Bound, Local> = BTreeMap::new();
    for (decl, e, bound) in file.uses.iter().copied() {
        let body = h.body(h.decl(decl).terms_body().expect("a body"));
        let Expr::Name(name) = body.expr(e) else {
            continue;
        };
        let local = all.entry(bound).or_insert_with(|| Local {
            bound,
            name: name.clone(),
            at: Vec::new(),
        });
        local.at.push(body.expr_span(e));
    }
    // One that nothing reads hides what has its name all the same.
    for (decl, d) in h.all_decls() {
        let Some(body) = d.terms_body().map(|b| h.body(b)) else {
            continue;
        };
        let mut pats: Vec<_> = (body.exprs())
            .flat_map(|(_, x, _)| match x {
                Expr::Let { pat: Some(p), .. } | Expr::For { pat: Some(p), .. } => vec![*p],
                Expr::Lambda { params, .. } => params.clone(),
                Expr::Match { arms, .. } => arms.iter().map(|a| a.pat).collect(),
                _ => Vec::new(),
            })
            .collect();
        while let Some(p) = pats.pop() {
            if let Pattern::Ctor { args, .. } | Pattern::Or(args) = body.pat(p) {
                pats.extend(args);
            }
            if let Pattern::Bind { name, .. } = body.pat(p) {
                let bound = (decl, Binder::Pattern(p));
                all.entry(bound).or_insert_with(|| Local {
                    bound,
                    name: name.clone(),
                    at: Vec::new(),
                });
            }
        }
    }
    let calls = h.all_decls().filter_map(|(_, d)| d.terms_body());
    let named: BTreeSet<String> = calls
        .flat_map(|b| h.body(b).exprs())
        .filter_map(|(_, x, _)| match x {
            Expr::Call { args, .. } => Some(args.iter().filter_map(|a| a.name.clone())),
            _ => None,
        })
        .flatten()
        .collect();
    let mut out = Vec::new();
    for mut local in all.into_values() {
        if local.name.starts_with('_') || local.at.iter().any(|r| src[r.clone()] != local.name) {
            continue;
        }
        let (id, binder) = local.bound;
        let decl: &Decl = h.decl(id);
        let body = h.body(decl.terms_body().expect("a body"));
        // A clause names a signal by its text, and so does a hole in a stylesheet: neither is a
        // use that is known to be one.
        let inside = &src[h.decl_span(id)];
        let in_a_clause = |p: &pw_core::hir::Policy| {
            let mut words = p.value.split(|c: char| !(c.is_alphanumeric() || c == '_'));
            words.any(|w| w == local.name)
        };
        let in_a_text = |(i, _): (usize, &str)| {
            let at = h.decl_span(id).start + i + 1;
            !local.at.iter().any(|r| r.start == at)
        };
        if decl.policies.iter().any(in_a_clause)
            || inside
                .match_indices(&format!("{{{}", local.name))
                .any(in_a_text)
        {
            continue;
        }
        let fresh = |local: &Local| file.is_the_same_with(&[(local.clone(), "nmfresh".into())]);
        if let Binder::Pattern(p) = binder {
            if matches!(body.pat(p), Pattern::Bind { .. }) {
                let span = body.pat_span(p);
                let Some(i) = src[span.clone()].rfind(&local.name) else {
                    continue;
                };
                local
                    .at
                    .push(span.start + i..span.start + i + local.name.len());
                if fresh(&local) {
                    out.push(local);
                }
            }
            continue;
        }
        // A parameter is its caller's to name: a host's, a page's that uses a view, and a call's
        // that names its arguments.
        if matches!(binder, Binder::Param(_))
            && (decl.kind != DeclKind::Fn || named.contains(&local.name))
        {
            continue;
        }
        // Another is named in a clause or in markup: the one place that, changed with the uses,
        // leaves the file the same. It is before the first of them, and near.
        let Some(first) = local.at.iter().map(|r| r.start).min() else {
            continue;
        };
        let span = h.decl_span(id).start..first;
        let used: BTreeSet<usize> = local.at.iter().map(|r| r.start).collect();
        let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
        for (i, _) in src[span.clone()].rmatch_indices(&local.name).take(40) {
            let (from, to) = (span.start + i, span.start + i + local.name.len());
            if used.contains(&from)
                || word(src[..from].chars().next_back())
                || word(src[to..].chars().next())
            {
                continue;
            }
            let mut tried = local.clone();
            tried.at.push(from..to);
            if fresh(&tried) {
                out.push(tried);
                break;
            }
        }
    }
    out
}

/// What the compiler tells of a program, and what it compiles it to.
struct Said {
    /// Where, the code and its words.
    told: Vec<(String, String)>,
    made: Vec<String>,
}

impl Said {
    /// The same, without `names`.
    fn without(&self, names: &BTreeSet<String>) -> (Vec<String>, Vec<String>) {
        let told = (self.told.iter()).map(|(at, what)| format!("{at} {}", without(what, names)));
        let mut told: Vec<String> = told.collect();
        told.sort();
        let made = self.made.iter().map(|m| without(&placeless(m), names));
        (told, made.map(|m| unhashed(&m)).collect())
    }
}

fn said(files: &[(String, String)]) -> Said {
    let mut told = Vec::new();
    for (path, found) in check_program_sources(files) {
        let src = &files.iter().find(|(p, _)| *p == path).expect("a file").1;
        for d in found {
            let line = src[..d.primary_span.start.min(src.len())]
                .matches('\n')
                .count()
                + 1;
            let file = path.rsplit('/').next().unwrap_or(&path);
            let related: Vec<&str> = d.related.iter().map(|r| r.label.as_str()).collect();
            let related = related.join("; ");
            told.push((
                format!("{file}:{line} {}", d.code),
                format!("{} {related}", d.message),
            ));
        }
    }
    let made = Vec::new();
    if !told.is_empty() {
        return Said { told, made };
    }
    let units: Vec<Unit> = files
        .iter()
        .map(|(path, src)| Unit {
            path: path.clone(),
            hir: hir(src),
            src: src.clone(),
        })
        .collect();
    let built = match build(&units) {
        Ok(built) => built,
        Err(why) => {
            told.push(("the build".to_string(), why));
            return Said { told, made };
        }
    };
    let mut made = made;
    for (name, c) in &built.components {
        made.push(format!("component {name} {c:?}"));
    }
    for m in &built.handlers {
        made.push(format!("handler {} {:?}", m.declaration, m.module));
    }
    let held = Held::of(&built.pages);
    for m in &built.computed {
        made.push(held.apart(&m.page, format!("computed {m:?}")));
    }
    for m in &built.speculations {
        made.push(held.apart(&m.page, format!("speculation {m:?}")));
    }
    for p in &built.pages {
        made.push(held.apart(&p.page, format!("page {} {:?}", p.page, p.plan)));
    }
    for t in &built.templates {
        made.push(held.apart(&t.path, format!("template {t:?}")));
    }
    Said { told, made }
}

/// **What each page holds, and the name it holds it under**: its parameters, what its queries
/// answer, and its signals. A name may go from one of a page's values to another where they are
/// spelled otherwise, and what a part reads, a speculation shows or a query is asked with is the
/// same value as it was.
struct Held(BTreeMap<String, BTreeMap<String, String>>);

impl Held {
    fn of(pages: &[pw_core::page_values::Planned]) -> Held {
        let held = |plan: &pw_core::page_values::PageValues| {
            let mut all = BTreeMap::new();
            for (i, p) in plan.params.iter().enumerate() {
                all.insert(p.clone(), format!("param{i}"));
            }
            for (i, b) in plan.bindings.iter().enumerate() {
                all.insert(b.binding.clone(), format!("answer{i}"));
            }
            for (i, s) in plan.signals.iter().enumerate() {
                all.insert(s.name.clone(), format!("signal{i}"));
            }
            all
        };
        let of =
            |p: &pw_core::page_values::Planned| Some((p.page.clone(), held(p.plan.as_ref().ok()?)));
        Held(pages.iter().filter_map(of).collect())
    }

    /// `text`, of `page`, with each text in it that is one of those names, or begins as a path
    /// of one does, told as which of them it is.
    fn apart(&self, page: &str, text: String) -> String {
        let Some(held) = self.0.get(page) else {
            return text;
        };
        // What a handler captures is told as its source spells it.
        let mut text = text;
        for (open, close) in [("captures: [", ']'), ("renames: {", '}'), ("fixed: {", '}')] {
            text = between(&text, open, close, &|all| all.replace('"', "'"));
        }
        let word = |c: char| c.is_alphanumeric() || c == '_' || c == '~';
        let mut out = String::new();
        let mut rest = text.as_str();
        while let Some((before, after)) = rest.split_once('"') {
            out.push_str(before);
            out.push('"');
            let name = &after[..after.len() - after.trim_start_matches(word).len()];
            let ends = after[name.len()..].starts_with(['"', '.', '\\']);
            // A name as its source spells it, a declaration's path, a part's kind, a text, and
            // compiled source are none.
            let declared = ["page: ", "resource: ", "Template { path: "];
            let others = ["name: ", "kind: ", "Text(", "\\"].iter().chain(&declared);
            let spelled = others.cloned().any(|w| before.ends_with(w));
            let which = held.get(name).filter(|_| ends && !spelled);
            out.push_str(which.map_or(name, |w| w));
            rest = &after[name.len()..];
        }
        out + rest
    }
}

/// `text` with what is between each `open` and the `close` after it as `change` makes it.
fn between(text: &str, open: &str, close: char, change: &dyn Fn(&str) -> String) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(i) = rest.find(open) {
        let (before, after) = rest.split_at(i + open.len());
        let end = after.find(close).unwrap_or(after.len());
        out.push_str(before);
        out.push_str(&change(&after[..end]));
        rest = &after[end..];
    }
    out + rest
}

/// What is compiled, without what may follow a name. A handler's identity is a hash of its
/// source, 16 digits. A template tells two blocks that bind one name apart by a number after
/// it, `item~1`, as a page does two values that it holds, and says which it renamed. What a part reads is in the order of the names.
fn unhashed(text: &str) -> String {
    let mut out = String::new();
    let mut from = 0;
    for (i, _) in text.match_indices('~') {
        if i < from {
            continue;
        }
        out.push_str(&text[from..=i]);
        let after = &text[i + 1..];
        let digit = |c: char| c.is_ascii_digit();
        // A page's, `item~own2` (ADR-0486).
        let after = (["own", "kept"].iter())
            .find_map(|w| after.strip_prefix(w).filter(|a| a.starts_with(digit)))
            .unwrap_or(after);
        from = text.len() - after.trim_start_matches(digit).len();
    }
    let text = (out + &text[from..]).replace("~~", "~");
    let text = between(&text, "reads: [", ']', &|all| {
        let mut all: Vec<&str> = all.split(", ").collect();
        all.sort();
        all.join(", ")
    });
    let text = between(&text, "renames: {", '}', &|all| {
        let kept = |one: &&str| one.split_once(": ").is_none_or(|(a, b)| a != b);
        all.split(", ").filter(kept).collect::<Vec<_>>().join(", ")
    });
    // And which value a handler's signal is, where that is held under another name.
    let signals = "data-pw-signals=\\\"";
    let text = between(&text, signals, ' ', &|_| String::new()).replace(&format!("{signals} "), "");
    let mut out = String::new();
    for w in text.split_inclusive(|c: char| !c.is_ascii_alphanumeric()) {
        let hash = w.len() >= 16 && w[..16].chars().all(|c| c.is_ascii_hexdigit());
        out.push_str(if hash { "#" } else { w });
    }
    out
}

/// The names there are to give: one of each kind of declaration, and what the file spells so.
fn namesakes(src: &str, own: &[Local]) -> Vec<String> {
    let mut all: BTreeSet<String> = NAMED.iter().map(|n| n.to_string()).collect();
    all.extend(own.iter().map(|l| l.name.clone()));
    for (_, d) in hir(src).all_decls() {
        let names = d.params.iter().map(|p| &p.name).chain(&d.imports);
        all.extend(names.chain([&d.name]).cloned());
    }
    let is_a_local = |n: &String| {
        n.starts_with(|c: char| c.is_ascii_alphabetic())
            && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    };
    all.into_iter().filter(is_a_local).collect()
}

/// Spell the locals of one file of a program otherwise. Each round gives each of them another of
/// the names there are. Returns how many were, and each difference, by the fewest changes that
/// make it. `base` is what is said of the file as it is.
fn ask(
    library: &[(String, String)],
    path: &str,
    text: &str,
    round: usize,
    base: &OnceLock<Said>,
) -> (usize, Vec<String>) {
    let src = text.to_string() + NAMESAKES;
    let file = Spelled::of(&src);
    let own = locals(&file);
    let names = namesakes(&src, &own);
    let program = |src: &str| {
        let mut all = library.to_vec();
        all.push((path.to_string(), src.to_string()));
        all
    };
    let from = path.len();
    // What is added to the file is right, and hides nothing that is told of the rest.
    let added = text.matches('\n').count() + 1;
    let base = base.get_or_init(|| said(&program(&src)));
    let short = path.rsplit('/').next().unwrap_or(path);
    let line = |(at, _): &(String, String)| {
        let after = at.strip_prefix(short)?.strip_prefix(':')?;
        after.split(' ').next()?.parse().ok()
    };
    let of_added: Vec<_> = (base.told.iter())
        .filter(|t| line(t) > Some(added))
        .collect();
    assert!(of_added.is_empty(), "{path}: {of_added:?}");
    let (mut asked, mut found) = (0, Vec::new());
    if round < names.len() {
        // Each local is given another name that it could have, and each of them in turn: all of
        // them at once, and then beside the one whose name it was, from the first and the last.
        let changes = |beside: bool, mut order: Vec<usize>| {
            let mut change: Vec<(Local, String)> = Vec::new();
            for i in order.drain(..) {
                let local = &own[i];
                let new = names[(from + i + round) % names.len()].clone();
                let keeps_its_own = beside && change.iter().any(|(_, n)| *n == local.name);
                if new == local.name || keeps_its_own {
                    continue;
                }
                change.push((local.clone(), new));
                if !file.is_the_same_with(&change) {
                    change.pop();
                }
            }
            change
        };
        let differs = |change: &[(Local, String)]| -> Option<String> {
            // Some of the changes alone may bind what all of them together did not.
            if !file.is_the_same_with(change) {
                return None;
            }
            let spellings = spellings(change);
            let (told, made) = base.without(&spellings);
            let (told2, made2) = said(&program(&spelled(&src, change))).without(&spellings);
            if told != told2 {
                let only = |a: &[String], b: &[String]| -> Vec<String> {
                    a.iter().filter(|x| !b.contains(x)).cloned().collect()
                };
                return Some(format!(
                    "told {:?}, and was told {:?}",
                    only(&told2, &told),
                    only(&told, &told2)
                ));
            }
            if made.len() != made2.len() {
                return Some(format!("{} compiled, and were {}", made2.len(), made.len()));
            }
            let other = made.iter().zip(&made2).find(|(a, b)| a != b);
            other.map(|(a, b)| {
                let i = a.bytes().zip(b.bytes()).take_while(|(x, y)| x == y).count();
                let near = |s: &str| {
                    let b = s.as_bytes();
                    let part = &b[i.saturating_sub(120)..(i + 120).min(b.len())];
                    String::from_utf8_lossy(part).into_owned()
                };
                let what: String = a.chars().take(60).collect();
                format!(
                    "compiled otherwise, {what}..\n      {}\n      {}",
                    near(a),
                    near(b)
                )
            })
        };
        let (first, last) = ((0..own.len()).collect(), (0..own.len()).rev().collect());
        for (beside, order) in [(false, Vec::clone(&first)), (true, first), (true, last)] {
            let mut change = changes(beside, order);
            asked += change.len();
            // Each difference by the fewest changes that make it, until what is left makes none.
            while !change.is_empty() && differs(&change).is_some() {
                let mut fewest = change.clone();
                let mut part = fewest.len().div_ceil(2);
                loop {
                    let mut i = 0;
                    while i < fewest.len() {
                        let mut fewer = fewest.clone();
                        fewer.drain(i..(i + part).min(fewest.len()));
                        match !fewer.is_empty() && differs(&fewer).is_some() {
                            true => fewest = fewer,
                            false => i += part,
                        }
                    }
                    if part == 1 {
                        break;
                    }
                    part = part.div_ceil(2);
                }
                let why = differs(&fewest).expect("the fewest differ");
                let lines = fewest.iter().map(|(l, n)| {
                    let at = l.at.last().expect("a place").start;
                    let line = src[..at].matches('\n').count() + 1;
                    format!("`{}` at {line} spelled `{n}`", l.name)
                });
                let lines: Vec<String> = lines.collect();
                found.push(format!("{path}: {}: {why}", lines.join(", ")));
                change.retain(|(l, _)| !fewest.iter().any(|(m, _)| m.bound == l.bound));
            }
        }
    }
    found.sort();
    found.dedup();
    (asked, found)
}

fn read(paths: &[PathBuf]) -> Vec<(String, String)> {
    let text = |p: &PathBuf| std::fs::read_to_string(p).expect("a source");
    paths
        .iter()
        .map(|p| (p.display().to_string(), text(p)))
        .collect()
}

/// Each file to ask, and the program around it.
fn programs() -> Vec<(Vec<PathBuf>, PathBuf)> {
    let mut platform = sources_in("packages/pw-std");
    platform.extend(sources_in("packages/pw-platform-web"));
    let mut domain = platform.clone();
    domain.extend(sources_in("examples/lib"));
    domain.push(root().join("examples/domain.pw"));
    let mut all = Vec::new();
    // Written for this: a local in each place that one can be read, called or shadowed.
    let dense = sources_in("compiler/pw-core/tests/fixtures/spelled");
    all.extend(dense.into_iter().map(|p| (domain.clone(), p)));
    for dir in ["examples/accepted", "examples/rejected"] {
        all.extend(sources_in(dir).into_iter().map(|p| (domain.clone(), p)));
    }
    let mut dirs: Vec<PathBuf> = vec![root().join("examples"), root().join("site")];
    while let Some(d) = dirs.pop() {
        let inside = std::fs::read_dir(&d).into_iter().flatten().flatten();
        let mut inside: Vec<PathBuf> = inside.map(|e| e.path()).collect();
        inside.sort();
        let skipped = |p: &Path| {
            let n = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
            [
                "accepted",
                "rejected",
                "lib",
                "node_modules",
                "target",
                "dist",
            ]
            .contains(&n)
        };
        let files: Vec<PathBuf> = inside
            .iter()
            .filter(|p| p.extension().is_some_and(|x| x == "pw"))
            .cloned()
            .collect();
        dirs.extend(inside.into_iter().filter(|p| p.is_dir() && !skipped(p)));
        if d.ends_with("examples") {
            continue;
        }
        for f in &files {
            let mut around = platform.clone();
            around.extend(files.iter().filter(|g| *g != f).cloned());
            all.push((around, f.clone()));
        }
    }
    all
}

#[test]
fn how_a_local_is_spelled_changes_nothing() {
    let asked_for = std::env::var("PW_SPELLINGS").ok();
    let rounds: Option<usize> = asked_for.and_then(|n| n.parse().ok());
    let only = std::env::var("PW_SPELLED").unwrap_or_default();
    let all = programs();
    // Each local of the files written for this has each name, and a sample of the rest has one.
    let mut asks: Vec<(&[PathBuf], &PathBuf, usize)> = Vec::new();
    for (i, (around, file)) in all.iter().enumerate() {
        let path = file.display().to_string();
        let times = match rounds {
            Some(n) => n,
            None if path.contains("fixtures/spelled/") => 100,
            None => usize::from(i % 24 == 0),
        };
        let times = if path.contains(&only) { times } else { 0 };
        asks.extend((0..times).map(|r| (around.as_slice(), file, r)));
    }
    let bases: BTreeMap<&PathBuf, OnceLock<Said>> = all
        .iter()
        .map(|(_, file)| (file, OnceLock::new()))
        .collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let ask_each = || {
        let (mut asked, mut found) = (0, Vec::new());
        loop {
            let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let Some((around, file, round)) = asks.get(i) else {
                return (asked, found);
            };
            let text = std::fs::read_to_string(file).expect("a source");
            let path = file.display().to_string();
            let (n, differ) = ask(&read(around), &path, &text, *round, &bases[file]);
            for d in &differ {
                println!("DIFFERS {d}");
            }
            asked += n;
            found.extend(differ);
        }
    };
    let (mut asked, mut found) = (0, Vec::new());
    std::thread::scope(|s| {
        let threads: Vec<_> = (0..4)
            .map(|_| {
                let big = std::thread::Builder::new().stack_size(64 << 20);
                big.spawn_scoped(s, ask_each).expect("a thread")
            })
            .collect();
        for t in threads {
            let (n, f) = t.join().expect("a thread's answer");
            asked += n;
            found.extend(f);
        }
    });
    println!(
        "{} files and rounds, {asked} locals spelled otherwise",
        asks.len()
    );
    assert!(asked > 500 || !only.is_empty(), "nothing is asked: {asked}");
    assert!(
        found.is_empty(),
        "{} differ:\n{}",
        found.len(),
        found.join("\n")
    );
}

/// **Each place that asks whether a name is a local, asked by a program of its own**: a file of
/// `fixtures/spelled_pairs` is told and compiled as it is with its `zq` named what its first line
/// says, which something else in it is named too. And it is told what the lines after that say,
/// since a place that takes every local for no local takes both alike. A new place has a new file:
/// `scripts/name_places_mutations.py` undoes each place in turn, and a test must notice.
#[test]
fn a_local_may_have_the_name_of_anything() {
    let mut library = sources_in("packages/pw-std");
    library.extend(sources_in("packages/pw-platform-web"));
    let library = read(&library);
    let pairs = read(&sources_in("compiler/pw-core/tests/fixtures/spelled_pairs"));
    assert!(pairs.len() > 40, "{}", pairs.len());
    let ask = |(path, src): &(String, String)| -> Option<String> {
        let (other, after) = src
            .strip_prefix("// `zq`, or `")
            .and_then(|s| s.split_once("`.\n"))
            .unwrap_or_else(|| panic!("{path} says what else `zq` is named"));
        let names = ["zq", other].map(String::from).into();
        let with = |src: String, names: &BTreeSet<String>| {
            let mut all = library.clone();
            all.push((path.clone(), src));
            said(&all).without(names)
        };
        let (zq, named) = (
            with(src.clone(), &names),
            with(src.replace("zq", other), &names),
        );
        let short = path.rsplit('/').next().unwrap_or(path);
        let made = zq.1.iter().zip(&named.1).find(|(a, b)| a != b);
        if zq.0 != named.0 || made.is_some() || zq.1.len() != named.1.len() {
            let made = made.map(|(a, _)| a.chars().take(60).collect::<String>());
            let told = (&zq.0, &named.0);
            return Some(format!(
                "{short}: `{other}` is told {told:?}, compiled otherwise: {made:?}"
            ));
        }
        // Each as `// PW0000 what it says`.
        let told = with(src.clone(), &BTreeSet::new()).0;
        let told = told.iter().filter_map(|t| t.split_once(' '));
        let told: Vec<String> = told.map(|(_, t)| format!("// {}", t.trim_end())).collect();
        let says: Vec<&str> = after.lines().take_while(|l| l.starts_with("// ")).collect();
        (told != says).then(|| format!("{short} is told\n{}", told.join("\n")))
    };
    let differ: Vec<String> = std::thread::scope(|s| {
        let each: Vec<_> = pairs
            .chunks(pairs.len().div_ceil(4))
            .map(|some| {
                let big = std::thread::Builder::new().stack_size(64 << 20);
                let ask = &ask;
                big.spawn_scoped(s, move || some.iter().filter_map(ask).collect::<Vec<_>>())
                    .expect("a thread")
            })
            .collect();
        each.into_iter()
            .flat_map(|t| t.join().expect("a thread's answer"))
            .collect()
    });
    assert!(
        differ.is_empty(),
        "{} differ:\n{}",
        differ.len(),
        differ.join("\n")
    );
}

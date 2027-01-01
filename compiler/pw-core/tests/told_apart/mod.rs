//! **What is built of a program, with each value told as which of its values it is**, and not by
//! its name: a page's first parameter, its second signal, the row of the loop at part 5. Two
//! spellings of one program are built to the same then, and a handler that sets the other signal,
//! a part that reads the other loop's row, or a speculation told to the other answer, is not.
//!
//! A name that this does not know stays as it is spelled, so that the two differ, and
//! `everything_built_is_compared.rs` holds that nothing else is left out. Until 2027-01-01 every
//! word that either spelling had was left out of both, wherever it stood, and what a page's plan
//! read of a row, and what a speculation's module said, was hidden.

use std::collections::{BTreeMap, BTreeSet};

use pw_core::backend::component::Built;
use pw_core::backend::js::{Compiled, HandlerModule};
use pw_core::backend::speculation::Speculation;
use pw_core::backend::wasm::Encoding;
use pw_core::build::Build;
use pw_core::check::Unit;
use pw_core::contract::component_id;
use pw_core::hir::{Body, Decl, Expr, Pattern};
use pw_core::page_values::{PageValues, Planned};
use pw_core::template_ir::{Chunk, Part, Segment, StreamArm, Template, TitlePiece};

/// Which value each name is.
type Names = BTreeMap<String, String>;

/// A span is two numbers, which a longer name moves.
pub fn placeless(text: &str) -> String {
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

/// What is built, without a handler's identity: a hash of its source, 16 digits.
fn unhashed(text: &str) -> String {
    let mut out = String::new();
    for w in text.split_inclusive(|c: char| !c.is_ascii_alphanumeric()) {
        let hash = w.len() >= 16 && w[..16].chars().all(|c| c.is_ascii_hexdigit());
        out.push_str(if hash { "#" } else { w });
    }
    out
}

/// Each thing that is built, as a text. What is refused is told, and has none here.
pub fn made(built: &Build, own: &Own) -> Vec<String> {
    let all = each(built, own);
    all.iter().map(|m| unhashed(&placeless(m))).collect()
}

/// Of each declaration that is drawn, by its path, the values that it gives a name itself.
pub type Own = BTreeMap<String, Names>;

/// What a view's template reads by a name that its plan would say is its own: a view has none.
pub fn own(units: &[Unit]) -> Own {
    let of = |hir: &pw_core::hir::Hir| -> Vec<(String, Names)> {
        let drawn = hir
            .all_decls()
            .filter_map(|(id, d)| Some((id, d, hir.body(d.body?))));
        drawn
            .map(|(id, d, body)| (component_id(hir, id), own_of(d, body)))
            .collect()
    };
    units.iter().flat_map(|u| of(&u.hir)).collect()
}

/// Its parameters, and then each query's answer, each signal, and each that it provides: under the
/// name written, or under `name~own2` where that one is taken.
fn own_of(decl: &Decl, body: &Body) -> Names {
    let params = decl.params.iter().map(|p| p.name.clone());
    let mut all: Names = (params.enumerate())
        .map(|(i, p)| (p, format!("param{i}")))
        .collect();
    let named = |pat| match body.pat(pat) {
        Pattern::Bind { name, .. } => Some(name.clone()),
        _ => None,
    };
    let mut hold = |name: &str, given: &BTreeSet<String>, what: String| {
        let names = (2..).map(|n| format!("{name}~own{n}"));
        let free = std::iter::once(name.to_string()).chain(names);
        let mut free = free.filter(|n| !all.contains_key(n) && !given.contains(n));
        let free = free.next().expect("a name");
        all.insert(free, what);
    };
    let (mut given, mut computed, mut lets) = (BTreeSet::new(), Vec::new(), 0..);
    let stmts: &[_] = match body.expr(body.root) {
        Expr::Block { stmts } => stmts,
        _ => &[],
    };
    for id in body.walk() {
        let Expr::Let { pat, init, .. } = body.expr(id) else {
            continue;
        };
        let (Some(name), Some(init)) = (pat.and_then(named), init) else {
            continue;
        };
        let asked = matches!(body.expr(*init), Expr::Keyword { keyword, .. } if keyword == "query");
        let which = lets.next().expect("a number");
        match asked || body.signals.contains(&id) {
            true => hold(&name, &BTreeSet::new(), format!("own{which}")),
            false if stmts.contains(&id) => computed.push((name.clone(), format!("let{which}"))),
            // Within a handler or a function value, whose own it is.
            false => continue,
        }
        given.insert(name);
    }
    for (i, id) in body.provides.iter().enumerate() {
        if let Expr::Binary { lhs, .. } = body.expr(*id)
            && let Expr::Name(name) = body.expr(*lhs)
        {
            hold(name, &given, format!("provided{i}"));
        }
    }
    // What a view computes, no page shows (PW5020), and its own template names as it is written.
    for (name, what) in computed {
        all.entry(name).or_insert(what);
    }
    all
}

fn each(built: &Build, own: &Own) -> Vec<String> {
    let mut out = Vec::new();
    for (name, c) in &built.components {
        out.push(match c {
            Built::Refused(_) => format!("component {name} refused"),
            _ => format!("component {name} {c:?}"),
        });
    }
    let handlers: BTreeMap<&str, &HandlerModule> = (built.handlers.iter().filter_map(encoded))
        .map(|m| (m.identity.as_str(), m))
        .collect();
    let mut written = BTreeSet::new();
    let mut pages: BTreeMap<&str, Drawn> = BTreeMap::new();
    for t in &built.templates {
        let plan = built.pages.iter().find(|p| p.page == t.path);
        let plan = plan.and_then(|p| p.plan.as_ref().ok());
        // A page is asked with its parameters, each by its place.
        assert!(plan.is_none_or(|p| p.params == t.params), "{}", t.path);
        let held = match plan {
            Some(plan) => held(plan),
            None => own.get(&t.path).cloned().unwrap_or_default(),
        };
        let (text, drawn) = Drawn::of(t, held, &handlers, &mut written);
        out.push(format!("template {text}"));
        let other = pages.insert(&t.path, drawn);
        assert!(other.is_none(), "{} has two templates", t.path);
    }
    for h in &built.handlers {
        out.push(match encoded(h) {
            // Its source is where it is used, with what each name in it is there.
            Some(m) if written.contains(&m.identity) => {
                format!("handler {} {} {:?}", h.declaration, m.name, m.commands)
            }
            Some(m) => format!("handler {} {m:?}", h.declaration),
            None => format!("handler {} refused", h.declaration),
        });
    }
    for Planned { page, plan } in &built.pages {
        out.push(match plan {
            Ok(plan) => {
                let own = own.get(page).expect("its declaration");
                format!("page {page} {}", pages[page.as_str()].plan(plan, own))
            }
            Err(_) => format!("page {page} refused"),
        });
    }
    for c in &built.computed {
        out.push(match &c.module {
            Ok(source) => format!(
                "computed {} {}",
                c.page,
                pages[c.page.as_str()].computed(source)
            ),
            Err(_) => format!("computed {} refused", c.page),
        });
    }
    for s in &built.speculations {
        out.push(match &s.module {
            Encoding::Encoded(m) => {
                format!(
                    "speculation {} {}",
                    s.page,
                    pages[s.page.as_str()].speculation(m)
                )
            }
            _ => format!("speculation {} refused", s.page),
        });
    }
    // What is made of declarations alone: no local is named in any.
    out.extend(built.modules.iter().map(|m| format!("module {m:?}")));
    out.extend(built.contracts.iter().map(|c| format!("contract {c:?}")));
    out.push(format!("wit {}", built.wit));
    out.push(format!("graph {:?}", built.graph));
    out.push(format!("sources {:?}", built.sources));
    out.push(format!("uploads {:?}", built.uploads));
    out.push(format!("predicates {:?}", built.predicates));
    out.push(format!("tables {:?}", built.tables));
    out.push(format!("schema {:?}", built.schema));
    out
}

fn encoded(c: &Compiled) -> Option<&HandlerModule> {
    match &c.module {
        Encoding::Encoded(m) => Some(m),
        _ => None,
    }
}

/// **What a page holds, and the name it holds it under**: its parameters, what its queries
/// answer, and its signals.
fn held(plan: &PageValues) -> Names {
    let mut all = Names::new();
    let mut hold = |name: &String, which: String| {
        let other = all.insert(name.clone(), which.clone());
        assert_eq!(other, None, "a page holds `{name}` as {which} too");
    };
    for (i, p) in plan.params.iter().enumerate() {
        hold(p, format!("param{i}"));
    }
    for (i, b) in plan.bindings.iter().enumerate() {
        hold(&b.binding, format!("answer{i}"));
    }
    for (i, s) in plan.signals.iter().enumerate() {
        hold(&s.name, format!("signal{i}"));
    }
    all
}

/// `shop.open` as `shop` and `.open`.
fn rooted(path: &str) -> (&str, &str) {
    path.split_at(path.find('.').unwrap_or(path.len()))
}

/// `path` by which value its first name is, where `names` has it.
fn told(names: &Names, path: &str) -> String {
    let (root, rest) = rooted(path);
    names
        .get(root)
        .map_or(path.into(), |w| format!("{w}{rest}"))
}

/// One loop of a template: its list and its row's name as the template has them, and each name
/// inside it.
struct List {
    collection: String,
    binding: String,
    names: Names,
}

/// A template that is written, and what each name of it was.
struct Drawn {
    held: Names,
    lists: BTreeMap<u32, List>,
    /// Each path that a part reads, as the template has it, and what it is there.
    reads: BTreeMap<String, BTreeSet<(u32, String)>>,
}

impl Drawn {
    fn of(
        template: &Template,
        held: Names,
        handlers: &BTreeMap<&str, &HandlerModule>,
        written: &mut BTreeSet<String>,
    ) -> (String, Drawn) {
        let mut drawing = Drawing {
            handlers,
            written,
            signals: Names::new(),
            lists: BTreeMap::new(),
            reads: BTreeMap::new(),
            at: 0,
        };
        let chunks = drawing.chunks(&held, &template.chunks);
        let (lists, reads) = (drawing.lists, drawing.reads);
        let of: Vec<String> = template.params.iter().map(|p| told(&held, p)).collect();
        let text = format!("{} {} of {of:?}\n{chunks}", template.path, template.name);
        (text, Drawn { held, lists, reads })
    }

    /// What `path` is where the template reads it: in the part `at`, or in any.
    fn read(&self, path: &str, at: Option<u32>) -> BTreeSet<String> {
        let all = self.reads.get(path).into_iter().flatten();
        let here = |(part, _): &&(u32, String)| at.is_none_or(|a| a == *part);
        let found: BTreeSet<String> = all.filter(here).map(|(_, what)| what.clone()).collect();
        match found.is_empty() {
            true => [told(&self.held, path)].into(),
            false => found,
        }
    }

    fn the_read(&self, path: &str, at: u32) -> String {
        let mut all = self.read(path, Some(at));
        assert_eq!(all.len(), 1, "part {at} reads `{path}` as {all:?}");
        all.pop_first().expect("one")
    }

    /// What `path` is of a row, in each loop of the list `collection` whose row is `binding` and
    /// that reads it: a plan says once what two loops alike read.
    fn of_a_row(&self, collection: &str, binding: &str, path: &str) -> Vec<(u32, String)> {
        let reads = self.read(path, None);
        let found: Vec<(u32, String)> = (self.lists.iter())
            .filter(|(_, l)| l.collection == collection && l.binding == binding)
            .map(|(id, _)| (*id, format!("row{id}{}", rooted(path).1)))
            .filter(|(_, what)| reads.contains(what))
            .collect();
        assert!(
            !found.is_empty(),
            "no loop of `{collection}` reads `{path}`"
        );
        found
    }

    fn plan(&self, plan: &PageValues, by: &Names) -> String {
        // Which of its declarations each name is, where nothing that the page shows may read it: of
        // a view's or a layout's, which of those.
        let names =
            (plan.bindings.iter().map(|b| &b.binding)).chain(plan.signals.iter().map(|s| &s.name));
        let declared = |name: &String| match (by.get(name), name.split_once('~')) {
            (Some(which), _) => which.clone(),
            // A signal that the device keeps is its module's, whatever it is beside.
            (None, Some((signal, whose))) if whose.starts_with("kept") => signal.into(),
            (None, Some((_, whose))) => whose.trim_matches(|c: char| c.is_ascii_digit()).into(),
            (None, None) => name.clone(),
        };
        let names: Vec<String> = names.map(declared).collect();
        let mut plan = plan.clone();
        let own = |name: &mut String| *name = told(&self.held, name);
        for b in &mut plan.bindings {
            own(&mut b.binding);
            b.args.iter_mut().for_each(own);
            b.signals.iter_mut().for_each(own);
        }
        for s in &mut plan.signals {
            own(&mut s.name);
        }
        for s in &mut plan.streams {
            s.args.iter_mut().for_each(own);
        }
        for p in plan.parts.iter_mut().chain(&mut plan.derived) {
            // A host sets it by its path, for the whole page: each part that reads the path is
            // given it, whatever the name is there.
            let given = self.read(&p.path, None);
            p.path = format!("{} {given:?}", self.the_read(&p.path, p.part));
            own(&mut p.binding);
        }
        for l in &mut plan.live {
            own(&mut l.signal);
            l.path = self.the_read(&l.path, l.part);
            for path in &mut l.paths {
                own(path);
            }
            for all in [&mut l.reads, &mut l.owns] {
                all.iter_mut().for_each(own);
                all.sort();
            }
        }
        plan.fragment.iter_mut().for_each(|f| own(&mut f.signal));
        plan.device.iter_mut().for_each(|d| own(&mut d.signal));
        let mut of_lists = BTreeSet::new();
        for path in std::mem::take(&mut plan.collections) {
            let lists = (self.lists.iter()).filter(|(_, l)| l.collection == path);
            let lists: Vec<String> = lists.map(|(id, _)| self.the_read(&path, *id)).collect();
            assert!(!lists.is_empty(), "no loop of `{path}`");
            of_lists.extend(lists.into_iter().map(|l| format!("a list, {l}")));
        }
        for r in std::mem::take(&mut plan.rows) {
            for (_, path) in self.of_a_row(&r.collection, &r.binding, &r.path) {
                of_lists.insert(format!("a row reads {path} {:?}", r.steps));
            }
        }
        for r in std::mem::take(&mut plan.browser_rows) {
            for (id, path) in self.of_a_row(&r.collection, &r.binding, &r.path) {
                let inputs = r.inputs.iter().map(|i| told(&self.lists[&id].names, i));
                let inputs: Vec<String> = inputs.collect();
                of_lists.insert(format!("a row computes {path} {} {inputs:?}", r.derived));
            }
        }
        format!("{names:?} {plan:?} {of_lists:#?}")
    }

    /// What a page computes of its signals: a part's by its number, a row's by the compiler's
    /// own path, and a value that the device keeps by its signal.
    fn computed(&self, source: &str) -> String {
        const KEPT: &str = "export const migrations = {\n";
        let Some((before, kept)) = source.split_once(KEPT) else {
            return source.to_string();
        };
        let lines = kept.lines().map(|l| self.entry(l));
        format!("{before}{KEPT}{}", lines.collect::<Vec<_>>().join("\n"))
    }

    /// `  "shop": ...`, one line of an object of the page's values.
    fn entry(&self, line: &str) -> String {
        match (line.strip_prefix("  \"")).and_then(|l| l.split_once("\": ")) {
            Some((name, rest)) => format!("  {}: {rest}", told(&self.held, name)),
            None => line.to_string(),
        }
    }

    fn speculation(&self, m: &Speculation) -> String {
        let own = |name: &String| told(&self.held, name);
        let bindings = m.bindings.iter().map(|b| {
            let aliases: BTreeSet<String> = b.aliases.iter().map(own).collect();
            let key: Vec<String> = b.key.iter().map(own).collect();
            format!("{} {} {key:?} {aliases:?}", own(&b.binding), b.resource)
        });
        let bindings: BTreeSet<String> = bindings.collect();
        let source = self.speculated(&m.source);
        format!(
            "{} {bindings:?} {:?} {:?}\n{source}",
            m.page, m.commands, m.regions
        )
    }

    /// Its module, with each function where it is used: their numbers are in the order of names.
    fn speculated(&self, source: &str) -> String {
        let starts = source
            .find("\nconst f0 = ")
            .or(source.find("\nexport const "));
        let (before, source) = source.split_at(starts.expect("a module says something"));
        let (mut functions, mut rest) = (Vec::new(), source);
        while let Some((_, after)) = rest.split_once(&format!("const f{} = ", functions.len())) {
            let end = after
                .find("\n\nconst f")
                .or(after.find("\n\nexport const "));
            let (body, next) = after.split_at(end.expect("a function ends"));
            functions.push(body);
            rest = next;
        }
        let mut out = before.to_string();
        for section in rest.split("export const ").skip(1) {
            let (name, lines) = section.split_once(" = {\n").expect("an object");
            let lines = lines.lines().filter(|l| l.starts_with(' '));
            let lines: BTreeSet<String> = (lines.flat_map(|l| self.said_in(name, l)))
                .map(|l| inlined(&l, &functions))
                .collect();
            out += &format!("{name}\n{}\n", Vec::from_iter(lines).join("\n"));
        }
        out
    }

    /// What one line of a section of a speculation's module says.
    fn said_in(&self, section: &str, line: &str) -> Vec<String> {
        let own = |name: &str| told(&self.held, name);
        match section {
            "commands" => vec![quoted(line, |before, name| {
                before.ends_with("binding: ").then(|| own(name))
            })],
            "aliases" => vec![quoted(line, |_, name| Some(own(name)))],
            "regions" => vec![self.regions(&self.entry(line))],
            // Each value that a region computes, by the path the template reads it: each of its
            // own, since two rows of one name share a path.
            "computed" => {
                let line = line.trim_start().trim_start_matches('"');
                let (name, mut rest) = line.split_once("\": { ").expect("an entry");
                let mut out = vec![own(name)];
                while let Some((path, f, after)) = a_function(rest) {
                    let all = self.read(path, None).into_iter();
                    out.extend(all.map(|p| format!("{} {p}: {f}", own(name))));
                    rest = after;
                }
                let whole = quoted(rest, |before, name| before.is_empty().then(|| own(name)));
                out.push(format!("{} {whole}", own(name)));
                out
            }
            _ => vec![self.entry(line)],
        }
    }

    /// `[{ kind: "list", part: 6, binding: "note", collection: "notes", ..`.
    fn regions(&self, line: &str) -> String {
        const KIND: &str = "{ kind: ";
        let mut pieces = line.split(KIND);
        let mut out = pieces.next().unwrap_or_default().to_string();
        for piece in pieces {
            let part = piece.split("part: ").nth(1).expect("a part");
            let part = part.split([',', ' ']).next().expect("a number");
            let id: u32 = part.parse().expect("a number");
            let told = quoted(piece, |before, name| match &before {
                b if b.ends_with("binding: ") => Some(told(&self.lists[&id].names, name)),
                b if b.ends_with("collection: ") => Some(self.the_read(name, id)),
                _ => None,
            });
            out += &format!("{KIND}{told}");
        }
        out
    }
}

/// `"note.total": f3, ..` as its path, its function and what follows.
fn a_function(text: &str) -> Option<(&str, &str, &str)> {
    let (path, rest) = text.strip_prefix('"')?.split_once("\": ")?;
    let number = rest.strip_prefix('f')?;
    let end = number.len()
        - number
            .trim_start_matches(|c: char| c.is_ascii_digit())
            .len();
    (end > 0).then(|| {
        let (f, after) = rest.split_at(end + 1);
        (path, f, after.trim_start_matches([',', ' ']))
    })
}

/// `text` with each text quoted in it as `which` tells it from what is before it.
fn quoted(text: &str, which: impl Fn(&str, &str) -> Option<String>) -> String {
    let (mut out, mut rest) = (String::new(), text);
    while let Some((before, after)) = rest.split_once('"') {
        let (name, after) = after.split_once('"').expect("a text ends");
        out += &format!("{before}\"");
        let told = which(out.trim_end_matches('"'), name);
        out += &format!("{}\"", told.as_deref().unwrap_or(name));
        rest = after;
    }
    out + rest
}

/// `text` with each function in it, `f3`, as what it is.
fn inlined(text: &str, functions: &[&str]) -> String {
    let word = |c: char| c.is_alphanumeric() || c == '_' || c == '"';
    let mut out = String::new();
    for piece in text.split_inclusive(|c: char| !word(c)) {
        let name = piece.trim_end_matches(|c: char| !word(c));
        let number = name.strip_prefix('f').and_then(|n| n.parse::<usize>().ok());
        match number.and_then(|n| functions.get(n)) {
            Some(f) => out += &format!("{f}{}", &piece[name.len()..]),
            None => out += piece,
        }
    }
    out
}

struct Drawing<'a> {
    handlers: &'a BTreeMap<&'a str, &'a HandlerModule>,
    /// The identity of each handler that some part has.
    written: &'a mut BTreeSet<String>,
    /// What the element that is being written says of its handlers' signals: each that it holds
    /// under another name than the handler has for it.
    signals: Names,
    lists: BTreeMap<u32, List>,
    reads: BTreeMap<String, BTreeSet<(u32, String)>>,
    /// The part that is being written.
    at: u32,
}

impl Drawing<'_> {
    fn chunks(&mut self, names: &Names, chunks: &[Chunk]) -> String {
        let mut out = String::new();
        for c in chunks {
            out += &match c {
                Chunk::Static(text) => self.text(text),
                Chunk::Dynamic(part) => self.part(names, part),
            };
            out.push('\n');
        }
        out
    }

    /// Markup as written, without what it says of signals.
    fn text(&mut self, text: &str) -> String {
        const SAYS: &str = " data-pw-signals=\"";
        if text.contains('<') {
            self.signals.clear();
        }
        let Some((before, after)) = text.rsplit_once(SAYS) else {
            return text.to_string();
        };
        let (said, after) = after.split_once('"').expect("an attribute ends");
        if !after.contains('<') {
            let said = said.replace("&quot;", "\"");
            self.signals = serde_json::from_str(&said).expect("names");
        }
        self.text_before(before) + after
    }

    /// Markup of elements that have ended, whose handlers none of it says anything of.
    fn text_before(&mut self, text: &str) -> String {
        let signals = std::mem::take(&mut self.signals);
        let text = self.text(text);
        self.signals = signals;
        text
    }

    /// `shop.open`, by which value `shop` is.
    fn path(&mut self, names: &Names, path: &str) -> String {
        let what = self.path_of(names, path);
        let all = self.reads.entry(path.to_string()).or_default();
        all.insert((self.at, what.clone()));
        what
    }

    /// What is given by none that is known is its module's, and stays as it is written.
    fn path_of(&self, names: &Names, path: &str) -> String {
        let (root, rest) = rooted(path);
        // What a host computes, a call, and a predicate's answer have names of their own.
        if root.starts_with('#') || path.ends_with("()") || root.ends_with("~holds") {
            return path.to_string();
        }
        match names.get(root) {
            Some(which) => format!("{which}{rest}"),
            None => path.to_string(),
        }
    }

    /// `body`, where `bound` are given: each by where it is.
    fn inside(&mut self, names: &Names, bound: Vec<(String, String)>, body: &[Chunk]) -> String {
        let mut names = names.clone();
        names.extend(bound);
        self.chunks(&names, body)
    }

    fn part(&mut self, names: &Names, part: &Part) -> String {
        let mut regions = Vec::new();
        let mut part = part.clone();
        let around = std::mem::replace(&mut self.at, part.id().map_or(u32::MAX, |id| id.0));
        match &mut part {
            Part::Text { value, .. }
            | Part::Attribute { value, .. }
            | Part::BooleanAttribute { value, .. }
            | Part::RawHtml { value, .. } => *value = self.path(names, value),
            Part::Conditional {
                value,
                then,
                otherwise,
                ..
            } => {
                *value = self.path(names, value);
                for region in [then, otherwise] {
                    regions.push(self.inside(names, Vec::new(), &std::mem::take(region)));
                }
            }
            Part::Each {
                id,
                collection,
                binding,
                body,
                ..
            } => {
                let listed = collection.clone();
                *collection = self.path(names, collection);
                let binding = std::mem::take(binding);
                let mut within = names.clone();
                within.insert(binding.clone(), format!("row{}", id.0));
                let list = List {
                    collection: listed,
                    binding,
                    names: within.clone(),
                };
                self.lists.insert(id.0, list);
                regions.push(self.chunks(&within, &std::mem::take(body)));
            }
            Part::Match { id, value, arms } => {
                *value = self.path(names, value);
                for (i, arm) in arms.iter_mut().enumerate() {
                    let whole = (arm.binding.iter_mut()).map(|b| (b, format!("arm{}.{i}", id.0)));
                    let fields = (arm.fields.iter_mut().enumerate())
                        .map(|(n, f)| (f, format!("arm{}.{i}.{n}", id.0)));
                    let bound = (whole.chain(fields))
                        .map(|(name, which)| (std::mem::replace(name, which.clone()), which))
                        .collect();
                    regions.push(self.inside(names, bound, &std::mem::take(&mut arm.body)));
                }
            }
            Part::Stream {
                id,
                args,
                placeholder,
                ready,
                failed,
                ..
            } => {
                for a in args {
                    *a = self.path(names, a);
                }
                regions.push(self.inside(names, Vec::new(), &std::mem::take(placeholder)));
                for (arm, which) in [(ready, "ready"), (failed, "failed")] {
                    let StreamArm { binding, body } = std::mem::take(arm);
                    let bound = binding.map(|b| (b, format!("{which}{}", id.0)));
                    regions.push(self.inside(names, bound.into_iter().collect(), &body));
                }
            }
            Part::InterpolatedAttribute { segments, .. } => {
                for s in segments {
                    if let Segment::Value(v) = s {
                        *v = self.path(names, v);
                    }
                }
            }
            Part::Instance { args, .. } => {
                for (_, path) in args {
                    *path = self.path(names, path);
                }
            }
            Part::Title { pieces, .. } => self.pieces(names, pieces),
            Part::Meta { content, .. } => self.pieces(names, content),
            Part::Canonical { args, .. } => {
                for (_, piece) in args {
                    self.pieces(names, std::slice::from_mut(piece));
                }
            }
            Part::Event {
                handler,
                captures,
                renames,
                fixed,
                ..
            } => {
                let held = |name: &str, by: &Names| {
                    let (root, rest) = rooted(name);
                    by.get(root).map_or(name.into(), |to| format!("{to}{rest}"))
                };
                let given = std::mem::take(captures);
                let reads = given.iter().map(|c| self.path(names, &held(c, renames)));
                let mut reads: Vec<String> = reads.collect();
                reads.sort();
                *captures = reads;
                let module = self.handlers.get(handler.as_str()).copied();
                let source = module.map(|module| {
                    self.written.insert(module.identity.clone());
                    let source = module.source.replace(&module.identity, "");
                    let captured = |name: &str, this: &mut Self| match fixed.get(name) {
                        Some(value) => value.to_string(),
                        None if given.iter().any(|c| rooted(c).0 == rooted(name).0) => {
                            this.path(names, &held(name, renames))
                        }
                        None => format!("{name}, which it is not given"),
                    };
                    let source = self.named(&source, "context.captures[\"", captured);
                    let signal = |name: &str, this: &mut Self| {
                        let name = held(name, &this.signals);
                        this.path(names, &name)
                    };
                    let source = self.named(&source, "context.get(\"", signal);
                    self.named(&source, "context.set(\"", signal)
                });
                handler.clear();
                regions.extend(source);
                renames.clear();
                fixed.clear();
            }
            Part::Blocked { .. } => {}
        }
        self.at = around;
        format!("{part:?}\n{}", regions.join("--\n"))
    }

    fn pieces(&mut self, names: &Names, pieces: &mut [TitlePiece]) {
        for p in pieces {
            if let TitlePiece::Value(v) = p {
                *v = self.path(names, v);
            }
        }
    }

    /// `source` with each name that `before` stands before as `which` tells it.
    fn named(
        &mut self,
        source: &str,
        before: &str,
        which: impl Fn(&str, &mut Self) -> String,
    ) -> String {
        let mut pieces = source.split(before);
        let mut out = pieces.next().unwrap_or_default().to_string();
        for piece in pieces {
            let (name, after) = piece.split_once('"').expect("a name ends");
            out += &format!("{before}{}\"{after}", which(name, self));
        }
        out
    }
}

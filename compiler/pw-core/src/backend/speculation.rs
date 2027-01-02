//! **Optimistic transitions, compiled for the browser** (ADR-0122).
//!
//! ADR-0025 states the meaning:
//!
//! ```text
//! optimistic Cart(current_session()) as cart => Carts.with_line(cart, item, quantity)
//!
//! Cart(current_session())   which resource ENTRY is speculatively updated
//! cart                      a lexical name for its current value
//! Carts.with_line(..)       a PURE transition producing the speculative value
//! ```
//!
//! and until 2026-10-02 nothing executed it: `pw check` checked the clause and
//! no backend emitted anything for it. This module emits, per page, what the
//! browser needs to show a speculation and to abandon one:
//!
//! - `decode`: each speculated binding's value, read from the JSON the server
//!   sends (the page's embedded value, then each `entry_value` frame);
//! - `commands`: for each command a handler on the page calls, its
//!   transitions, as functions of the binding's value and the command's
//!   arguments as the handler sends them;
//! - `parts`: for each speculated binding, each text part that reads it, as a
//!   function of its value, so the page re-renders the speculative value.
//!
//! The runtime holds the authoritative value. A rejected command is undone by
//! restoring it, never by an inverse anyone wrote (ADR-0025).
//!
//! # What is refused, by name
//!
//! - a target whose key is not the page binding's: the page must show the
//!   entry the clause names, and the keys are compared by what they resolve
//!   to, an invocation-context call each (`current_session()`);
//! - a text part reading the binding inside a block (`{#each}`, `{#match}`,
//!   `{#if}`): its address carries a frame this slice does not compute;
//! - an attribute, what a block decides by, or a loop's list, reading the
//!   binding (ADR-0170): this module does not render it again, and the page
//!   would show two values at once;
//! - a part whose value has no text form here (a `Float`, ADR-0074).

use std::collections::{BTreeMap, BTreeSet};

use crate::hir::{DeclId, DeclKind, Expr, ExprId, Hir, Pattern};
use crate::resolve::{DefId, Namespace, Resolution, Workspace};

use super::ir::Lowering;
use super::ir::{Function, Type};
use super::lower::{self, Context};
use super::wasm::Encoding;

/// One page binding the module speculates on.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Binding {
    /// The page's name for it: `cart`.
    pub binding: String,
    /// The resource it reads, as a component id: `store.page.Cart`.
    pub resource: String,
    /// Its key, as the page writes it: `["current_session()"]`, or
    /// `["current_session()", "shown"]` where the speculation's target leaves
    /// one unnamed (ADR-0222). The server finds the store's cart by it; any
    /// other binding's value is the one the document shows (ADR-0222).
    pub key: Vec<String>,
    /// **The other names the page shows this entry by** (ADR-0312): its
    /// layout's, `cart~StoreLayout`. Each is rendered from this binding's
    /// value, and has no value, decoder or transition of its own.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aliases: Vec<String>,
}

/// One page's speculation module.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Speculation {
    /// The page's template path: `store.page.StorePage`.
    pub page: String,
    /// The bindings the module speculates on.
    pub bindings: Vec<Binding>,
    /// The commands it speculates for, by component id.
    pub commands: Vec<String>,
    /// **Each part the browser renders again with a speculation**
    /// (ADR-0172): an attribute, a block or a loop at the top of the page
    /// that reads a speculated value. The document carries each one's
    /// template, which the browser's copy of the renderer renders.
    pub regions: Vec<u32>,
    /// The ES module.
    pub source: String,
}

/// **A part a speculation renders again in the browser** (ADR-0172).
struct Region {
    /// The speculated binding it reads: `cart`.
    binding: String,
    part: u32,
    kind: RegionKind,
}

/// What the browser renders again with a speculation (ADR-0172).
#[derive(Clone, Copy, PartialEq, Eq)]
enum RegionKind {
    Attribute,
    Block,
    List,
    /// What a handler at the top of the page captures (ADR-0217): its
    /// element's captures, written again.
    Captures,
}

/// **A speculated loop's rows** (ADR-0172): what the browser needs to render
/// one, beyond its template.
#[derive(Clone, Default)]
struct Rows {
    /// The loop's part.
    part: u32,
    /// The name a row binds: `line`.
    binding: String,
    /// The list, by its path: `cart.lines`.
    collection: String,
    /// The field a row is keyed by: `item_id`.
    key: String,
}

/// **What is set in a value before it is drawn** (ADR-0449): in each row of a
/// list, however deep the list is, what the page reads of the row through a
/// member. The server sets the same, in the same places (`rows_at`), so what
/// the browser draws of a value is what the server does.
#[derive(Default)]
struct Given {
    /// What each item is given, where this is a list.
    rows: Option<Box<Given>>,
    /// What each field is given, where this is a record.
    fields: BTreeMap<String, Given>,
    /// And what is set in it, each by its path and the function that computes
    /// it: `quantity.count`.
    computed: Vec<(String, usize)>,
}

impl Given {
    /// What is given at `path`, `*` each item of the list there.
    fn at(&mut self, path: &[String]) -> &mut Given {
        path.iter().fold(self, |given, step| match step.as_str() {
            "*" => given.rows.get_or_insert_default(),
            field => given.fields.entry(field.to_string()).or_default(),
        })
    }

    /// The same, to read: nothing where nothing is.
    fn get(&self, path: &[String]) -> Option<&Given> {
        path.iter()
            .try_fold(self, |given, step| match step.as_str() {
                "*" => given.rows.as_deref(),
                field => given.fields.get(field),
            })
    }

    fn is_empty(&self) -> bool {
        self.computed.is_empty()
            && self.fields.values().all(Given::is_empty)
            && self.rows.as_ref().is_none_or(|rows| rows.is_empty())
    }

    /// What is set in the record that `of` says in JavaScript, each by its
    /// path.
    fn set(&self, of: &str) -> Vec<(String, String)> {
        let fields = self.fields.iter().filter(|(_, given)| !given.is_empty());
        fields
            .map(|(name, given)| (json(name), given.js(&format!("{of}[{}]", json(name)))))
            .chain(
                self.computed
                    .iter()
                    .map(|(path, f)| (json(path), format!("f{f}({of})"))),
            )
            .collect()
    }

    /// The same for a row that is drawn alone: each with a function of it.
    fn of_a_row(&self) -> Vec<String> {
        let fields = self.fields.iter().filter(|(_, given)| !given.is_empty());
        fields
            .map(|(name, given)| (json(name), given.js(&format!("row[{}]", json(name)))))
            .map(|(name, js)| format!("{name}: (row) => {js}"))
            .chain(
                self.computed
                    .iter()
                    .map(|(path, f)| format!("{}: f{f}", json(path))),
            )
            .collect()
    }

    /// The value that `of` says, with what it is given.
    fn js(&self, of: &str) -> String {
        if let Some(rows) = self.rows.as_ref().filter(|rows| !rows.is_empty()) {
            return format!("{of}.map((row) => {})", rows.js("row"));
        }
        let set = self.set(of);
        let set: Vec<String> = set.iter().map(|(at, js)| format!("{at}: {js}")).collect();
        format!("({{ ...{of}, {} }})", set.join(", "))
    }
}

/// Each part inside the part `id` of `chunks`, and each name a loop, an arm
/// or a stream's part binds inside it: what a region holds. `None` where no
/// part is `id`.
fn inside(
    chunks: &[crate::template_ir::Chunk],
    id: u32,
) -> Option<(BTreeSet<u32>, BTreeSet<String>)> {
    use crate::template_ir::Chunk;
    fn collect(
        p: &crate::template_ir::Part,
        parts: &mut BTreeSet<u32>,
        names: &mut BTreeSet<String>,
    ) {
        use crate::template_ir::{Chunk, Part};
        match p {
            Part::Each { binding, .. } => {
                names.insert(binding.clone());
            }
            Part::Match { arms, .. } => {
                for arm in arms {
                    names.extend(arm.binding.iter().cloned());
                    names.extend(arm.fields.iter().cloned());
                }
            }
            Part::Stream { ready, failed, .. } => {
                names.extend(ready.binding.iter().cloned());
                names.extend(failed.binding.iter().cloned());
            }
            _ => {}
        }
        for region in p.nested() {
            for c in region {
                if let Chunk::Dynamic(q) = c {
                    if let Some(id) = q.id() {
                        parts.insert(id.0);
                    }
                    collect(q, parts, names);
                }
            }
        }
    }
    for c in chunks {
        let Chunk::Dynamic(p) = c else { continue };
        if p.id().is_some_and(|i| i.0 == id) {
            let (mut parts, mut names) = (BTreeSet::new(), BTreeSet::new());
            collect(p, &mut parts, &mut names);
            return Some((parts, names));
        }
        for region in p.nested() {
            if let Some(found) = inside(region, id) {
                return Some(found);
            }
        }
    }
    None
}

/// **A loop of a page's** (ADR-0449).
struct Loop {
    part: u32,
    /// The name each row binds: `line`.
    binding: String,
    /// The value its list is in, `cart`, and where: `lines`. A list in the
    /// row of a loop around it is in that loop's value, `*` each of its rows.
    root: String,
    path: Vec<String>,
    /// Each part where `binding` is this loop's row.
    parts: BTreeSet<u32>,
}

impl Loop {
    /// Where each of its rows is.
    fn row(&self) -> Vec<String> {
        let each = std::iter::once("*".to_string());
        self.path.iter().cloned().chain(each).collect()
    }
}

/// Each loop in `chunks`, the outer first.
fn loops_of(chunks: &[crate::template_ir::Chunk]) -> Vec<Loop> {
    use crate::template_ir::{Chunk, Part};
    fn walk(chunks: &[Chunk], around: &mut Vec<usize>, out: &mut Vec<Loop>) {
        for chunk in chunks {
            let Chunk::Dynamic(p) = chunk else { continue };
            for &at in around.iter() {
                out[at].parts.extend(p.id().map(|id| id.0));
            }
            let depth = around.len();
            if let Part::Each {
                id,
                binding,
                collection,
                ..
            } = p
            {
                let mut names = collection.split('.').map(str::to_string);
                let first = names.next().unwrap_or_default();
                // No two loops around it bind one name: the template has
                // renamed one of them (ADR-0136).
                let outer = around.iter().find(|&&at| out[at].binding == first);
                let (root, mut path) = match outer {
                    Some(&at) => {
                        let mut path = out[at].path.clone();
                        path.push("*".to_string());
                        (out[at].root.clone(), path)
                    }
                    None => (first, Vec::new()),
                };
                path.extend(names);
                out.push(Loop {
                    part: id.0,
                    binding: binding.clone(),
                    root,
                    path,
                    parts: BTreeSet::new(),
                });
                around.push(out.len() - 1);
            }
            for region in p.nested() {
                walk(region, around, out);
            }
            around.truncate(depth);
        }
    }
    let mut out = Vec::new();
    walk(chunks, &mut Vec::new(), &mut out);
    out
}

/// The part `id` of `chunks`, wherever it is.
fn part_of(chunks: &[crate::template_ir::Chunk], id: u32) -> Option<&crate::template_ir::Part> {
    use crate::template_ir::Chunk;
    for c in chunks {
        let Chunk::Dynamic(p) = c else { continue };
        if p.id().is_some_and(|i| i.0 == id) {
            return Some(p);
        }
        for region in p.nested() {
            if let Some(found) = part_of(region, id) {
                return Some(found);
            }
        }
    }
    None
}

/// The element of the list at `path` in a resource's value: `cart.lines`'s
/// `CartLine` (ADR-0172). `*` is the element of a list on the way.
fn element_at(
    cx: &Context<'_>,
    resource: DefId,
    path: &[String],
) -> Option<crate::resolved::ResolvedType> {
    let element = |ty: &crate::resolved::ResolvedType| {
        (ty.as_builtin() == Some(crate::resolved::Builtin::List))
            .then(|| ty.args().first().cloned())
            .flatten()
    };
    let mut ty = cx.sigs.by_def(resource)?.result()?.clone();
    if ty.as_builtin() == Some(crate::resolved::Builtin::Result) {
        ty = ty.args().first()?.clone();
    }
    for field in path {
        if field == "*" {
            ty = element(&ty)?;
            continue;
        }
        ty = cx
            .sigs
            .type_decl(ty.def_id()?)?
            .record
            .as_ref()?
            .iter()
            .find(|(n, _)| n == field)?
            .1
            .resolved()?
            .clone();
    }
    element(&ty)
}

/// What one page compiled to, or why it did not.
#[derive(Debug, Clone)]
pub struct Compiled {
    pub page: String,
    pub module: Encoding<Speculation>,
}

/// **Every page's speculation module.** A page none of whose handlers calls a
/// command with an optimistic clause has none, and is not listed.
/// **The names the arms in `part` bind**, at any depth: each `{#match}`
/// arm's payload, or the fields of a case of several.
fn arm_names(part: &crate::template_ir::Part) -> BTreeSet<String> {
    use crate::template_ir::{Chunk, Part};
    fn walk(p: &Part, out: &mut BTreeSet<String>) {
        if let Part::Match { arms, .. } = p {
            for arm in arms {
                out.extend(arm.binding.iter().cloned());
                out.extend(arm.fields.iter().cloned());
            }
        }
        for region in p.nested() {
            for c in region {
                if let Chunk::Dynamic(inner) = c {
                    walk(inner, out);
                }
            }
        }
    }
    let mut out = BTreeSet::new();
    walk(part, &mut out);
    out
}

pub fn compile(units: &[crate::check::Unit]) -> Result<Vec<Compiled>, String> {
    crate::program::with_backend(units, compile_checked)
}

pub(crate) fn compile_checked(
    checked: &super::lower::Checked<'_>,
) -> Result<Vec<Compiled>, String> {
    let cx = checked.context();
    let (hirs, ws, sigs) = (cx.hirs, cx.ws, cx.sigs);
    let sources = checked.sources();
    let handlers = super::js::handlers(hirs, &sources, ws, sigs);
    compile_with_handlers(checked, &handlers)
}

pub(crate) fn compile_with_handlers(
    checked: &super::lower::Checked<'_>,
    handlers: &[super::js::Compiled],
) -> Result<Vec<Compiled>, String> {
    let cx = checked.context();
    let (hirs, ws, sigs) = (cx.hirs, cx.ws, cx.sigs);
    let mut out = Vec::new();
    for (unit, hir) in hirs.iter().enumerate() {
        for (id, decl) in hir.all_decls() {
            if decl.kind != DeclKind::Page {
                continue;
            }
            // The handlers in the page's document: its own, and each composed
            // view's (ADR-0136). A view's button that calls an optimistic
            // command is the page's button.
            let mut written = vec![crate::contract::component_id(hir, id)];
            for v in crate::template_ir::lowered(
                hirs,
                ws,
                sigs,
                &crate::template_ir::Handlers::new(),
                unit,
                id,
            )
            .map(|l| l.views)
            .unwrap_or_default()
            {
                written.push(crate::contract::component_id(hirs[v.unit], DeclId(v.decl)));
            }
            let mut commands: Vec<String> = Vec::new();
            for h in handlers.iter().filter(|h| written.contains(&h.declaration)) {
                if let Encoding::Encoded(m) = &h.module {
                    for c in &m.commands {
                        if !commands.contains(c) {
                            commands.push(c.clone());
                        }
                    }
                }
            }
            let speculating: Vec<String> = commands
                .into_iter()
                .filter(|c| {
                    command_decl(hirs, c)
                        .is_some_and(|(u, d)| !hirs[u].decl(d).optimistic_clauses().is_empty())
                })
                .collect();
            if speculating.is_empty() {
                continue;
            }
            let page = template_path(hir, id);
            let module = page_module(cx, unit, id, &page, &speculating);
            // A page that shows none of its commands' targets speculates on
            // nothing (ADR-0238): no module.
            if let Encoding::Encoded(m) = &module
                && m.commands.is_empty()
            {
                continue;
            }
            out.push(Compiled {
                page: page.clone(),
                module,
            });
        }
    }
    Ok(out)
}

fn template_path(hir: &Hir, id: DeclId) -> String {
    crate::contract::component_id(hir, id)
}

/// The command a component id names.
fn command_decl(hirs: &[&Hir], component: &str) -> Option<(usize, DeclId)> {
    hirs.iter().enumerate().find_map(|(u, hir)| {
        hir.all_decls()
            .find(|(id, d)| {
                d.kind == DeclKind::Command && crate::contract::component_id(hir, *id) == component
            })
            .map(|(id, _)| (u, id))
    })
}

/// A path written in `unit`, resolved as a term: a resource, a function.
fn resolve_term(ws: &Workspace, unit: usize, path: &str) -> Option<DefId> {
    let r = match path.contains('.') {
        true => ws.resolve_path(unit, path),
        false => ws.resolve_in(unit, Namespace::Term, path),
    };
    match r {
        Resolution::Local(d) | Resolution::Imported { def: d, .. } => Some(d),
        _ => None,
    }
}

/// A key argument, as what it resolves to: an invocation-context call with
/// no arguments, `current_session()`. Anything else is not compared.
fn context_call(ws: &Workspace, unit: usize, body: &crate::hir::Body, e: ExprId) -> Option<DefId> {
    let Expr::Call { callee, args } = body.expr(e) else {
        return None;
    };
    if !args.is_empty() {
        return None;
    }
    resolve_term(ws, unit, &body.declared_path(*callee)?)
}

/// **One place of a speculation target's key** (ADR-0122, ruling 0122-d):
/// what the page's binding must read there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KeyArg {
    /// `_`: any value (ADR-0222).
    Any,
    /// An invocation-context call, matched to the page's own:
    /// `current_session()`.
    Context(DefId),
    /// The command's parameter at this index (ADR-0236): the page's
    /// parameter its handlers pass it, unchanged.
    Param(usize),
}

/// **The page's parameter a key reads**, by its position: a name that binds
/// to it in the page's body.
fn page_parameter(hir: &Hir, page: DeclId, k: ExprId) -> Option<usize> {
    let body = hir.body(hir.decl(page).body?);
    if !matches!(body.expr(k), Expr::Name(_)) {
        return None;
    }
    match crate::lexical::Lexical::build_in(hir, page)?.binder(k)? {
        crate::lexical::Binder::Param(p) => Some(p),
        _ => None,
    }
}

/// **Whether every handler on the page passes `command` its parameter `i`,
/// unchanged, from the page's parameter `p`** (ADR-0236, ruling 0122-d): in
/// each call the page's body makes, at that position or by that name, the
/// page's parameter by its binding, and at least one call. A call in a view
/// the page composes, which its use may give anything, is not followed: the
/// key is not matched.
fn passes_unchanged(
    cx: &Context<'_>,
    (unit, page): (usize, DeclId),
    command: DefId,
    (i, name): (usize, &str),
    p: usize,
) -> bool {
    let hir = cx.hirs[unit];
    let Some(body) = hir.decl(page).body.map(|b| hir.body(b)) else {
        return false;
    };
    let Some(lexical) = crate::lexical::Lexical::build_in(hir, page) else {
        return false;
    };
    let calls = |unit: usize, body: &crate::hir::Body| -> Vec<Vec<crate::hir::Arg>> {
        body.walk()
            .into_iter()
            .filter_map(|e| match body.expr(e) {
                Expr::Call { callee, args }
                    if body
                        .declared_path(*callee)
                        .and_then(|p| resolve_term(cx.ws, unit, &p))
                        == Some(command) =>
                {
                    Some(args.clone())
                }
                _ => None,
            })
            .collect()
    };
    let views = crate::template_ir::lowered(
        cx.hirs,
        cx.ws,
        cx.sigs,
        &crate::template_ir::Handlers::new(),
        unit,
        page,
    )
    .map(|l| l.views)
    .unwrap_or_default();
    for v in views {
        let vh = cx.hirs[v.unit];
        if let Some(vb) = vh.decl(DeclId(v.decl)).body.map(|b| vh.body(b))
            && !calls(v.unit, vb).is_empty()
        {
            return false;
        }
    }
    let own = calls(unit, body);
    !own.is_empty()
        && own.iter().all(|args| {
            let given = args
                .iter()
                .find(|a| a.name.as_deref() == Some(name))
                .or_else(|| args.iter().filter(|a| a.name.is_none()).nth(i));
            given.is_some_and(|a| {
                matches!(body.expr(a.value), Expr::Name(_))
                    && lexical.binder(a.value) == Some(crate::lexical::Binder::Param(p))
            })
        })
}

/// A page binding `let b = query R(k..)`: the page's own, or its layout's
/// (ADR-0303), whose key is written in the layout's body.
struct PageBinding<'b> {
    name: String,
    resource: DefId,
    key: Vec<ExprId>,
    /// The file and the body its key is written in.
    unit: usize,
    body: &'b crate::hir::Body,
}

fn page_bindings<'b>(
    ws: &Workspace,
    unit: usize,
    decl: &crate::hir::Decl,
    body: &'b crate::hir::Body,
) -> Vec<PageBinding<'b>> {
    // By the name the page holds each under (ADR-0486).
    let names = crate::page_names::Names::of(decl, body);
    let mut out = Vec::new();
    for e in body.walk() {
        let Expr::Let {
            pat: Some(pat),
            init: Some(init),
            ..
        } = body.expr(e)
        else {
            continue;
        };
        let Pattern::Bind { name, .. } = body.pat(*pat) else {
            continue;
        };
        let Expr::Keyword {
            keyword,
            modifiers,
            args,
            ..
        } = body.expr(*init)
        else {
            continue;
        };
        if keyword != "query" {
            continue;
        }
        let Some(resource) = modifiers.first().and_then(|p| resolve_term(ws, unit, p)) else {
            continue;
        };
        out.push(PageBinding {
            name: names.held(e, name),
            resource,
            key: args.clone(),
            unit,
            body,
        });
    }
    out
}

/// **The bindings a page's layout gives it** (ADR-0303), by the names its
/// plan reads them by, `cart~StoreLayout`: a layout's count of the cart is
/// speculated on with the page's, so the two never show two values.
fn layout_bindings<'b>(
    hirs: &[&'b Hir],
    ws: &Workspace,
    unit: usize,
    page: &crate::hir::Decl,
) -> Vec<PageBinding<'b>> {
    let Some(def) = crate::layouts::of(hirs, ws, unit, page) else {
        return Vec::new();
    };
    let hir = hirs[def.unit];
    let decl = hir.decl(DeclId(def.decl));
    let Some(body) = decl.body else {
        return Vec::new();
    };
    page_bindings(ws, def.unit, decl, hir.body(body))
        .into_iter()
        .map(|mut b| {
            b.name = crate::layouts::bound(&decl.name, &b.name);
            b
        })
        .collect()
}

/// The value a resource's entry holds: its result, or `Ok`'s payload.
fn value_type(cx: &Context<'_>, resource: DefId, span: &crate::hir::Span) -> Lowering<Type> {
    let Some(sig) = cx.sigs.by_def(resource) else {
        return Lowering::Blocked {
            why: "a resource with no resolved signature".into(),
            span: span.clone(),
        };
    };
    let Some(result) = sig.result() else {
        return Lowering::Blocked {
            why: "a resource whose result is unresolved".into(),
            span: span.clone(),
        };
    };
    let value = match result.as_builtin() {
        Some(crate::resolved::Builtin::Result) => match result.args().first() {
            Some(t) => t.clone(),
            None => {
                return Lowering::Blocked {
                    why: "a `Result` with no arguments".into(),
                    span: span.clone(),
                };
            }
        },
        _ => result.clone(),
    };
    lower::backend_type(cx, &value, span)
}

/// Lowered, or the reason as an `Encoding`.
macro_rules! lowered {
    ($e:expr) => {
        match $e {
            Lowering::Lowered(x) => x,
            Lowering::Unsupported {
                construct, reason, ..
            } => return Encoding::Unsupported { construct, reason },
            Lowering::Blocked { why, .. } => return Encoding::Blocked { why },
        }
    };
}

/// A value read in the page: its path, where it is written, a computed one's
/// inputs, and whether its view was given it through a member.
type Written = (
    u32,
    String,
    (usize, DeclId),
    crate::template_ir::ReadAt,
    Option<Vec<(String, String)>>,
    bool,
);

/// Each value that `each`'s rows read of their own item, but for the item
/// whole.
fn read_of_a_row(lowered: &crate::template_ir::Lowered, each: &Loop) -> Vec<Written> {
    let holes = lowered.holes.iter().map(|h| {
        let at = crate::template_ir::ReadAt::Expr(h.expr);
        (
            h.part.0,
            h.path.clone(),
            h.origin,
            at,
            h.inputs.clone(),
            h.given,
        )
    });
    let reads = lowered.reads.iter().map(|r| {
        (
            r.part.0,
            r.path.clone(),
            r.origin,
            r.at,
            r.inputs.clone(),
            r.given,
        )
    });
    holes
        .chain(reads)
        .filter(|(part, path, ..)| {
            each.parts.contains(part)
                && path
                    .split_once('.')
                    .is_some_and(|(root, _)| root == each.binding)
        })
        .collect()
}

/// **What `each`'s rows read of their item through a member** (ADR-0172), put
/// in `given`: each by its path in the row, and the function that computes it
/// from the item, an element of the list `resource`'s value has there.
#[allow(clippy::too_many_arguments)]
fn row_members(
    cx: &Context<'_>,
    lowered: &crate::template_ir::Lowered,
    page: &str,
    each: &Loop,
    resource: DefId,
    typed: &mut BTreeMap<(usize, DeclId), crate::values::MemberReads>,
    functions: &mut Vec<Function>,
    given: &mut Given,
) -> Result<(), Encoding<Speculation>> {
    for (_, path, origin, at, inputs, through) in read_of_a_row(lowered, each) {
        let Some((_, rest)) = path.split_once('.') else {
            continue;
        };
        // One from several values the page's plan refuses, and says so.
        let computed = match &inputs {
            Some(inputs) => inputs.len() == 1,
            None => {
                through
                    || crate::page_values::calls_a_member(
                        cx.hirs, cx.ws, cx.sigs, typed, origin, at,
                    )
            }
        };
        if !computed || given.computed.iter().any(|(p, _)| p == rest) {
            continue;
        }
        // The list is another's, or none a query gives: the page's plan
        // refuses what its rows compute.
        let Some(element) = element_at(cx, resource, &each.path) else {
            return Ok(());
        };
        let (unit, decl) = origin;
        let hir = cx.hirs[unit];
        let span = match (at, hir.decl(decl).body) {
            (crate::template_ir::ReadAt::Expr(e), Some(body)) => hir.body(body).expr_span(e),
            _ => hir.decl_span(decl),
        };
        let export = format!("{page}#row{}", each.part);
        let element = lower::backend_type(cx, &element, &span);
        let compiled = match (element, inputs.as_deref(), at) {
            // **A value computed from the row's item** (ADR-0228), whole or
            // a field of it: the function the compiler lifted, compiled here,
            // as a host runs it for each row.
            (Lowering::Lowered(of), Some([(name, read)]), crate::template_ir::ReadAt::Expr(e)) => {
                lower::pure_expr_of(cx, unit, decl, e, (name, read), &of, &export, span)
            }
            (Lowering::Lowered(of), _, _) => {
                lower::pure_read(cx, unit, decl, rest, &of, &export, span)
            }
            (other, ..) => other.map(|_| unreachable!()),
        };
        match compiled {
            Lowering::Lowered(f) => functions.push(f),
            Lowering::Unsupported {
                construct, reason, ..
            } => return Err(Encoding::Unsupported { construct, reason }),
            Lowering::Blocked { why, .. } => return Err(Encoding::Blocked { why }),
        }
        given.computed.push((rest.to_string(), functions.len() - 1));
    }
    Ok(())
}

/// One transition, ready to emit.
struct Transition {
    command: String,
    binding: String,
    function: usize,
    params: Vec<Type>,
}

fn page_module(
    cx: &Context<'_>,
    unit: usize,
    page_id: DeclId,
    page: &str,
    commands: &[String],
) -> Encoding<Speculation> {
    let hir = cx.hirs[unit];
    let Some(body_id) = hir.decl(page_id).body else {
        return Encoding::Blocked {
            why: format!("`{page}` has no body"),
        };
    };
    let body = hir.body(body_id);
    let mut bindings = page_bindings(cx.ws, unit, hir.decl(page_id), body);
    bindings.extend(layout_bindings(cx.hirs, cx.ws, unit, hir.decl(page_id)));

    let mut functions: Vec<Function> = Vec::new();
    let mut transitions: Vec<Transition> = Vec::new();
    // binding name → (resource, its key as written, its value type)
    let mut speculated: Vec<(String, DefId, Vec<String>, Type)> = Vec::new();
    // Each name a binding shows another's entry by → that binding's name
    // (ADR-0312).
    let mut aliases: BTreeMap<String, String> = BTreeMap::new();

    for command in commands {
        let Some((cu, cid)) = command_decl(cx.hirs, command) else {
            return Encoding::Blocked {
                why: format!("no command declares component `{command}`"),
            };
        };
        let chir = cx.hirs[cu];
        let cdecl = chir.decl(cid);
        let Some(cbody_id) = cdecl.body else {
            return Encoding::Blocked {
                why: format!("`{command}` has no body"),
            };
        };
        let cbody = chir.body(cbody_id);
        for (_, target, transition) in cdecl.optimistic_clauses() {
            let span = cbody.expr_span(target.root);
            let Expr::Call { callee, args } = cbody.expr(target.root) else {
                return Encoding::Blocked {
                    why: format!(
                        "`{command}`'s optimistic target is not a resource applied to a key"
                    ),
                };
            };
            let Some(resource) = cbody
                .declared_path(*callee)
                .and_then(|p| resolve_term(cx.ws, cu, &p))
            else {
                return Encoding::Blocked {
                    why: format!("`{command}`'s optimistic target resolves to nothing"),
                };
            };
            // Each key: an invocation-context call, matched to the page's
            // own; `_`, which matches the page's key whatever it is
            // (ADR-0222, ruling 0105-a), the timeline the page shows at the
            // length it shows it; or one of the command's parameters, matched
            // to the page's parameter every handler on the page passes it
            // unchanged (ADR-0236, ruling 0122-d), the thread the page shows.
            let target_key: Vec<Option<KeyArg>> = args
                .iter()
                .map(|a| match cbody.expr(a.value) {
                    Expr::Name(n) if n == "_" => Some(KeyArg::Any),
                    Expr::Name(n) => cdecl
                        .params
                        .iter()
                        .position(|p| p.name == *n)
                        .map(KeyArg::Param),
                    _ => context_call(cx.ws, cu, cbody, a.value).map(KeyArg::Context),
                })
                .collect();
            let command_def = DefId {
                unit: cu,
                decl: cid.0,
            };
            // Every binding that shows the entry: the page's, and its
            // layout's (ADR-0303), each told the speculation.
            let shown: Vec<&PageBinding> = bindings
                .iter()
                .filter(|b| {
                    b.resource == resource
                        && b.key.len() == target_key.len()
                        && b.key.iter().zip(&target_key).all(|(k, t)| match t {
                            Some(KeyArg::Any) => true,
                            Some(KeyArg::Context(call)) => {
                                context_call(cx.ws, b.unit, b.body, *k) == Some(*call)
                            }
                            // A page's parameter: a layout is given none.
                            Some(KeyArg::Param(i)) => {
                                std::ptr::eq(b.body, body)
                                    && page_parameter(hir, page_id, *k).is_some_and(|p| {
                                        passes_unchanged(
                                            cx,
                                            (unit, page_id),
                                            command_def,
                                            (*i, &cdecl.params[*i].name),
                                            p,
                                        )
                                    })
                            }
                            None => false,
                        })
                })
                .collect();
            if shown.is_empty() {
                // **An arm whose target the page does not show** (ADR-0238):
                // not the page's to speculate. The clause's other arms may
                // be, and a page that shows none of its targets waits for the
                // server, as one that calls a command with no clause does.
                // One that shows the resource under another key is refused:
                // the speculation would change an entry it does not show.
                if !bindings.iter().any(|b| b.resource == resource) {
                    continue;
                }
                return Encoding::Unsupported {
                    construct: "a speculation on an entry the page does not show by the same key",
                    reason: format!(
                        "`{command}` speculates on an entry `{page}` reads by no binding whose \
                         key resolves to the same invocation context, or to the page's parameter \
                         each of its handlers passes the command unchanged (ruling 0122-d)"
                    ),
                };
            }
            let value = lowered!(value_type(cx, resource, &span));
            // The command's parameters, typed as its signature declares.
            let Some(def) = cx.sigs.iter().map(|(_, s)| s).find(|s| {
                crate::resolve::declaration(cx.hirs, s.definition)
                    .is_some_and(|d| std::ptr::eq(d, cdecl))
            }) else {
                return Encoding::Blocked {
                    why: format!("`{command}` has no resolved signature"),
                };
            };
            let binder_name = transition
                .binders
                .first()
                .map(|(n, _)| n.clone())
                .unwrap_or_default();
            let mut inputs: Vec<(String, Type)> = vec![(binder_name, value.clone())];
            let mut params = Vec::new();
            for (i, p) in cdecl.params.iter().enumerate() {
                let Some(declared) = def
                    .params
                    .get(i)
                    .and_then(Option::as_ref)
                    .and_then(crate::resolved::TypeResolution::resolved)
                else {
                    return Encoding::Unsupported {
                        construct: "a command parameter with no declared type",
                        reason: format!("`{}` of `{command}`", p.name),
                    };
                };
                let ty = lowered!(lower::backend_type(cx, declared, &p.span));
                inputs.push((p.name.clone(), ty.clone()));
                params.push(ty);
            }
            let f = lowered!(lower::pure_expr(
                cx,
                cu,
                cid,
                transition.root,
                &inputs,
                &format!("{command}#optimistic"),
                cbody.expr_span(transition.root),
            ));
            functions.push(f);
            // **One entry, one value** (ADR-0312): every binding that shows
            // the entry, the page's and its layout's, shows the first's
            // value. The others are its aliases, rendered from it, so a
            // press changes the entry once and the server sends it once.
            let owner = shown[0].name.clone();
            for shown in &shown {
                if shown.name == owner {
                    transitions.push(Transition {
                        command: command.clone(),
                        binding: shown.name.clone(),
                        function: functions.len() - 1,
                        params: params.clone(),
                    });
                } else {
                    aliases.insert(shown.name.clone(), owner.clone());
                }
                if !speculated.iter().any(|(n, ..)| *n == shown.name) {
                    // Each key is an invocation-context call (`context_call`
                    // matched it), written as the server computes it.
                    let key = shown
                        .key
                        .iter()
                        .map(|k| match shown.body.expr(*k) {
                            Expr::Call { callee, .. } => {
                                format!("{}()", crate::infer::path_of(shown.body, *callee))
                            }
                            _ => crate::infer::path_of(shown.body, *k),
                        })
                        .collect();
                    speculated.push((shown.name.clone(), resource, key, value.clone()));
                }
            }
        }
    }

    // With what each handler captures (ADR-0134): a region writes it, so a
    // capture of what the browser does not hold is refused below. Lowered
    // without it, an event part captured nothing, and such a handler built.
    let Some(lowered) = crate::template_ir::lowered(
        cx.hirs,
        cx.ws,
        cx.sigs,
        &crate::resume::capture_map(cx.hirs, cx.sigs),
        unit,
        page_id,
    ) else {
        return Encoding::Blocked {
            why: format!("`{page}` has no template"),
        };
    };
    let speculates = |root: &str| speculated.iter().any(|(n, ..)| n == root);

    // **A value computed from a speculated one** (ADR-0228) is computed
    // here, as the browser renders the speculation: a text part's from the
    // value whole, below, and a row's from its item whole, with its row; a
    // block's subject, and a value inside a region, from the value whole
    // (ADR-0235). An attribute's, or one from a field of the value, would
    // show the server's beside a list that shows the speculation: refused,
    // by name.
    let computed = lowered
        .holes
        .iter()
        .filter_map(|h| Some((h.part.0, h.inputs.as_ref()?, "a value")))
        .chain(lowered.reads.iter().filter_map(|r| {
            let what = match r.kind {
                crate::template_ir::ReadKind::Subject => "a block's subject",
                _ => "an attribute's value",
            };
            Some((r.part.0, r.inputs.as_ref()?, what))
        }));
    for (part, inputs, what) in computed {
        for (name, read) in inputs {
            let root = read.split('.').next().unwrap_or_default();
            if speculates(root) && (what == "an attribute's value" || read != root) {
                return Encoding::Unsupported {
                    construct: "a value computed from a speculated one",
                    reason: format!(
                        "part {part} of `{page}` computes {what} from `{name}`, which the page \
                         speculates on, and the browser computes a text part or a block's \
                         subject from the value whole (ruling 0073-a)"
                    ),
                };
            }
        }
    }

    // Each value computed from a speculated value whole, by the path the
    // template reads it, and the binding it is computed from (ADR-0235).
    let whole: BTreeMap<String, String> = lowered
        .holes
        .iter()
        .filter_map(|h| Some((h.path.clone(), h.inputs.as_deref()?)))
        .chain(
            lowered
                .reads
                .iter()
                .filter_map(|r| Some((r.path.clone(), r.inputs.as_deref()?))),
        )
        .filter_map(|(path, inputs)| match inputs {
            [(_, read)] if speculates(read) => Some((path, read.clone())),
            _ => None,
        })
        .collect();

    // **What the browser renders again with a speculation** (ADR-0172):
    // each attribute, block and loop at the top of the page that reads a
    // speculated value. Until 2026-10-03 one was refused (ADR-0170), and
    // until then it was left as it was, beside a count that moved.
    let mut regions: Vec<Region> = Vec::new();
    for read in &lowered.reads {
        let root = read.path.split('.').next().unwrap_or_default();
        // A handler's part is one for each value it reads that the page speculates on.
        let held = |r: &Region| {
            r.part == read.part.0 && (r.kind != RegionKind::Captures || r.binding == root)
        };
        if read.nested || !speculates(root) || regions.iter().any(held) {
            continue;
        }
        let kind = match read.kind {
            crate::template_ir::ReadKind::Attribute => RegionKind::Attribute,
            crate::template_ir::ReadKind::Subject => RegionKind::Block,
            crate::template_ir::ReadKind::List => RegionKind::List,
            // One for each element and value: its handlers' captures are one attribute.
            crate::template_ir::ReadKind::Captures => {
                let owner =
                    |part: u32| {
                        lowered.template.chunks.iter().find_map(|c| match c {
                            crate::template_ir::Chunk::Dynamic(
                                crate::template_ir::Part::Event { id, owner, .. },
                            ) if id.0 == part => Some(*owner),
                            _ => None,
                        })
                    };
                let mine = owner(read.part.0);
                if mine.is_none()
                    || regions.iter().any(|r| {
                        r.kind == RegionKind::Captures && r.binding == root && owner(r.part) == mine
                    })
                {
                    continue;
                }
                RegionKind::Captures
            }
            // Metadata is written into the head as the page is served, and
            // set again by nothing (ADR-0186): what a press speculates is no
            // metadata's.
            crate::template_ir::ReadKind::Meta => continue,
            // An instance is a region of its own, below (ADR-0234).
            crate::template_ir::ReadKind::Instance => continue,
            // **A title that reads a speculated value** (ADR-0183): the
            // browser renders no title again from a speculation, so the
            // title would say what the value was while the page around it
            // says what it is about to be.
            crate::template_ir::ReadKind::Title => {
                return Encoding::Unsupported {
                    construct: "a title that reads a speculated value",
                    reason: format!(
                        "`{page}`'s title reads `{}`, which a speculation changes before \
                         the server answers, and the browser renders no title again from one",
                        read.path
                    ),
                };
            }
        };
        regions.push(Region {
            binding: root.to_string(),
            part: read.part.0,
            kind,
        });
    }
    // **A block whose subject is computed from a speculated value** whole
    // (ADR-0235), at the top of the page: a region, rendered again as one
    // the value decides by its path is, its subject computed by the module.
    for read in &lowered.reads {
        if read.kind != crate::template_ir::ReadKind::Subject
            || read.nested
            || regions.iter().any(|r| r.part == read.part.0)
        {
            continue;
        }
        if let Some(binding) = whole.get(&read.path) {
            regions.push(Region {
                binding: binding.clone(),
                part: read.part.0,
                kind: RegionKind::Block,
            });
        }
    }
    // **A view's instance given a speculated value** (ADR-0234), at the top
    // of the page: rendered again with it, as a block a speculated value
    // decides is, by the view's template the document carries, as the
    // browser renders an instance a signal gives (ADR-0203). Until
    // 2026-10-06 none was a region: a speculation changed what the page
    // computes from the value, and the instance kept what the server
    // rendered, two values at once.
    let given = |args: &[(String, String)]| {
        args.iter()
            .map(|(_, v)| v.split('.').next().unwrap_or_default().to_string())
            .find(|r| speculates(r))
    };
    for c in &lowered.template.chunks {
        let crate::template_ir::Chunk::Dynamic(crate::template_ir::Part::Instance {
            id, args, ..
        }) = c
        else {
            continue;
        };
        if let Some(root) = given(args)
            && !regions.iter().any(|r| r.part == id.0)
        {
            regions.push(Region {
                binding: root,
                part: id.0,
                kind: RegionKind::Block,
            });
        }
    }
    // What a region holds, the browser renders from what it holds: the
    // speculated value, the page's signals, and the names bound inside it.
    // Anything else it does not hold, as a signal's block does not (ADR-0137).
    let signals: BTreeSet<String> = lowered.instances.iter().map(|i| i.name.clone()).collect();
    // And the page's parameters (ADR-0236), which its document gives the
    // browser: a thread's page reads its `id` where a speculation renders.
    let params: BTreeSet<String> = hir
        .decl(page_id)
        .params
        .iter()
        .map(|p| p.name.clone())
        .collect();
    let mut within: Vec<(u32, BTreeSet<u32>)> = Vec::new();
    for region in &regions {
        let Some((parts, bound)) = inside(&lowered.template.chunks, region.part) else {
            continue;
        };
        let held = |root: &str| {
            root == region.binding
                || bound.contains(root)
                || signals.contains(root)
                || params.contains(root)
                // And what the page asked of its reader (ADR-0307), which
                // its document gives the browser beside its parameters.
                || root.ends_with("~holds")
        };
        // **An attribute is written whole**, with each value beside the speculated one. What a
        // handler captures is too, and its element holds the others (ADR-0217).
        let beside = lowered.reads.iter().find(|r| {
            region.kind == RegionKind::Attribute
                && r.part.0 == region.part
                && !held(r.path.split('.').next().unwrap_or_default())
        });
        if let Some(r) = beside {
            return Encoding::Unsupported {
                construct: "a value a speculated region reads that the browser does not hold",
                reason: format!(
                    "part {} of `{page}` reads `{}` beside `{}` in an attribute, which the \
                     browser writes again with a speculation of it",
                    r.part.0, r.path, region.binding
                ),
            };
        }
        // And a value the module computes from the region's binding whole
        // (ADR-0235), by its whole path.
        let computes = |path: &str| whole.get(path) == Some(&region.binding);
        let paths = lowered
            .holes
            .iter()
            .filter(|h| parts.contains(&h.part.0))
            .map(|h| (h.part.0, h.path.clone()))
            .chain(
                lowered
                    .reads
                    .iter()
                    // A handler's captures are checked below, by name.
                    .filter(|r| {
                        parts.contains(&r.part.0)
                            && r.kind != crate::template_ir::ReadKind::Captures
                    })
                    .map(|r| (r.part.0, r.path.clone())),
            );
        for (part, path) in paths {
            let root = path.split('.').next().unwrap_or_default();
            if !held(root) && !computes(&path) {
                return Encoding::Unsupported {
                    construct: "a value a speculated region reads that the browser does not hold",
                    reason: format!(
                        "part {part} of `{page}` reads `{path}` inside part {}, which the \
                         browser renders again with a speculation of `{}`",
                        region.part, region.binding
                    ),
                };
            }
        }
        // **An arm's binding read through a member** (the integrator's,
        // 2026-10-13): a host computes it into what its block is rendered
        // with; the browser, rendering this region again from a speculation,
        // has no such value. Refused, until this module computes it.
        if let Some(region_part) = part_of(&lowered.template.chunks, region.part) {
            let arms = arm_names(region_part);
            let mut typed = BTreeMap::new();
            let reads_one = lowered
                .holes
                .iter()
                .filter(|h| parts.contains(&h.part.0))
                .map(|h| {
                    (
                        h.part.0,
                        &h.path,
                        h.origin,
                        crate::template_ir::ReadAt::Expr(h.expr),
                        h.given,
                    )
                })
                .chain(
                    lowered
                        .reads
                        .iter()
                        .filter(|r| parts.contains(&r.part.0))
                        .map(|r| (r.part.0, &r.path, r.origin, r.at, r.given)),
                )
                .find(|(_, path, origin, at, given)| {
                    let root = path.split('.').next().unwrap_or_default();
                    path.contains('.')
                        && arms.contains(root)
                        && (*given
                            || crate::page_values::calls_a_member(
                                cx.hirs, cx.ws, cx.sigs, &mut typed, *origin, *at,
                            ))
                });
            if let Some((part, path, ..)) = reads_one {
                return Encoding::Unsupported {
                    construct: "a member read of an arm's binding in a speculated region",
                    reason: format!(
                        "part {part} of `{page}` reads `{path}` through a member of an arm's \
                         binding inside part {}, which the browser renders again with a \
                         speculation of `{}`",
                        region.part, region.binding
                    ),
                };
            }
        }
        // And what an instance is given, which the region renders it with
        // (ADR-0234): the speculated value, a signal, or a name bound around
        // it.
        if let Some(crate::template_ir::Part::Instance { args, .. }) =
            part_of(&lowered.template.chunks, region.part)
        {
            for (_, path) in args {
                let root = path.split('.').next().unwrap_or_default();
                if !held(root) {
                    return Encoding::Unsupported {
                        construct: "a value a speculated region reads that the browser does not hold",
                        reason: format!(
                            "part {} of `{page}` is a view given `{path}` beside `{}`, which the \
                             browser renders again with a speculation of it",
                            region.part, region.binding
                        ),
                    };
                }
            }
        }
        // And what each handler in it captures, which the region writes.
        for part in &parts {
            if let Some(crate::template_ir::Part::Event {
                captures, renames, ..
            }) = part_of(&lowered.template.chunks, *part)
            {
                for path in captures {
                    let root = path.split('.').next().unwrap_or_default();
                    let root = renames
                        .get(root)
                        .map(|to| to.split('.').next().unwrap_or_default().to_string())
                        .unwrap_or_else(|| root.to_string());
                    if !held(&root) {
                        return Encoding::Unsupported {
                            construct: "a value a speculated region reads that the browser does not hold",
                            reason: format!(
                                "part {part} of `{page}` captures `{path}` inside part {}, \
                                 which the browser renders again with a speculation of `{}`",
                                region.part, region.binding
                            ),
                        };
                    }
                }
            }
        }
        within.push((region.part, parts));
    }
    let in_a_region = |part: u32| within.iter().any(|(_, parts)| parts.contains(&part));
    // A speculated value read inside a block no region renders: nothing
    // would render it again.
    for read in &lowered.reads {
        let root = read.path.split('.').next().unwrap_or_default();
        if read.nested && speculates(root) && !in_a_region(read.part.0) {
            return Encoding::Unsupported {
                construct: "a speculated value read where this module does not render it again",
                reason: format!(
                    "part {} of `{page}` reads `{}` inside a block, which a speculation \
                     would not reach",
                    read.part.0, read.path
                ),
            };
        }
    }
    // **What a region computes from a speculated value whole** (ADR-0235):
    // compiled here, and given to the renderer with the region's values, a
    // block's subject and each value inside one. One inside a block no region
    // renders is refused, as a value read there is (ADR-0172). Until
    // 2026-10-06 one was skipped: a count inside a block a query's value
    // decides kept the server's beside one a speculation changed.
    let mut in_regions: Vec<(String, String, usize)> = Vec::new();
    // And a speculated value read through a member (ADR-0323), as the
    // expression that reads it from the value: `cart.line_count`, computed
    // from `cart`, as a host computes it once a change.
    let mut typed_reads = BTreeMap::new();
    let mut through_a_member = |path: &str, origin: (usize, DeclId), expr: ExprId| {
        let root = path.split('.').next().unwrap_or_default();
        (path.contains('.')
            && speculated.iter().any(|(n, ..)| *n == root)
            && crate::page_values::calls_a_member(
                cx.hirs,
                cx.ws,
                cx.sigs,
                &mut typed_reads,
                origin,
                crate::template_ir::ReadAt::Expr(expr),
            ))
        .then(|| vec![(root.to_string(), root.to_string())])
    };
    let mut reads_computed = Vec::new();
    // One read by its path: a handler reads it where it runs (ADR-0217), and a
    // view reads its own name for what the page reads through the member.
    let mut reads_by_path = Vec::new();
    for h in &lowered.holes {
        let inputs = match &h.inputs {
            Some(inputs) => inputs.clone(),
            // One outside a region is refused below, as any read there is.
            None if h.nested && in_a_region(h.part.0) && h.given => {
                reads_by_path.push((h.part.0, &h.path, h.origin));
                continue;
            }
            None if h.nested && in_a_region(h.part.0) => {
                match through_a_member(&h.path, h.origin, h.expr) {
                    Some(inputs) => inputs,
                    None => continue,
                }
            }
            None => continue,
        };
        reads_computed.push((h.part.0, &h.path, h.nested, h.origin, h.expr, inputs));
    }
    for r in &lowered.reads {
        let crate::template_ir::ReadAt::Expr(e) = r.at else {
            continue;
        };
        let inputs = match &r.inputs {
            Some(inputs) => inputs.clone(),
            None if r.given => {
                reads_by_path.push((r.part.0, &r.path, r.origin));
                continue;
            }
            None if r.kind == crate::template_ir::ReadKind::Captures => {
                if through_a_member(&r.path, r.origin, e).is_some() {
                    reads_by_path.push((r.part.0, &r.path, r.origin));
                }
                continue;
            }
            None if matches!(
                r.kind,
                crate::template_ir::ReadKind::Attribute | crate::template_ir::ReadKind::Subject
            ) =>
            {
                match through_a_member(&r.path, r.origin, e) {
                    Some(inputs) => inputs,
                    None => continue,
                }
            }
            None => continue,
        };
        reads_computed.push((r.part.0, &r.path, r.nested, r.origin, e, inputs));
    }
    for (part, path, nested, (at, decl), expr, inputs) in reads_computed {
        let inputs = inputs.as_slice();
        let [(name, read)] = inputs else {
            continue;
        };
        let Some((_, _, _, value)) = speculated.iter().find(|(n, ..)| n == read) else {
            continue;
        };
        let own = regions.iter().any(|r| r.part == part);
        // A text part at the top of the page is set in place (ADR-0228).
        if !nested && !own {
            continue;
        }
        if !own && !in_a_region(part) {
            return Encoding::Unsupported {
                construct: "a speculated value read where this module does not render it again",
                reason: format!(
                    "part {part} of `{page}` computes a value from `{name}` inside a block, \
                     which a speculation would not reach"
                ),
            };
        }
        let Some(written) = cx.hirs[at].decl(decl).body.map(|b| cx.hirs[at].body(b)) else {
            continue;
        };
        let f = lowered!(lower::pure_expr(
            cx,
            at,
            decl,
            expr,
            &[(name.clone(), value.clone())],
            &format!("{page}#part{part}"),
            written.expr_span(expr),
        ));
        functions.push(f);
        in_regions.push((read.clone(), path.clone(), functions.len() - 1));
    }
    for (part, path, (at, decl)) in reads_by_path {
        let (name, rest) = path.split_once('.').unwrap_or((path, ""));
        let Some((name, _, _, value)) = speculated.iter().find(|(n, ..)| n == name) else {
            continue;
        };
        if in_regions.iter().any(|(_, given, _)| given == path) {
            continue;
        }
        let export = format!("{page}#part{part}");
        let span = cx.hirs[at].decl_span(decl);
        let f = lowered!(lower::pure_read(cx, at, decl, rest, value, &export, span));
        functions.push(f);
        in_regions.push((name.clone(), path.clone(), functions.len() - 1));
    }
    // And a view given one there (ADR-0234), whose instance nothing would
    // render again.
    fn instances(chunks: &[crate::template_ir::Chunk], out: &mut Vec<(u32, Vec<String>)>) {
        for c in chunks {
            let crate::template_ir::Chunk::Dynamic(p) = c else {
                continue;
            };
            if let crate::template_ir::Part::Instance { id, args, .. } = p {
                out.push((id.0, args.iter().map(|(_, v)| v.clone()).collect()));
            }
            for region in p.nested() {
                instances(region, out);
            }
        }
    }
    let mut given_one = Vec::new();
    instances(&lowered.template.chunks, &mut given_one);
    for (part, args) in given_one {
        let top = regions.iter().any(|r| r.part == part);
        if let Some(path) = args
            .iter()
            .find(|a| speculates(a.split('.').next().unwrap_or_default()))
            && !top
            && !in_a_region(part)
        {
            return Encoding::Unsupported {
                construct: "a speculated value read where this module does not render it again",
                reason: format!(
                    "part {part} of `{page}` is a view given `{path}` inside a block, which a \
                     speculation would not reach"
                ),
            };
        }
    }

    // **What a speculated row reads of its item through a member** (ADR-0172):
    // computed here, as a host computes it for a row (ADR-0169), and set in
    // the row whole, by its path (ADR-0170). For every list of the value's, in
    // whatever block or row (ADR-0449).
    let mut typed = BTreeMap::new();
    let mut given: BTreeMap<String, Given> = BTreeMap::new();
    let mut rows: Vec<(Rows, Vec<String>)> = Vec::new();
    for each in loops_of(&lowered.template.chunks) {
        let Some((name, resource, _, _)) = speculated.iter().find(|(n, ..)| *n == each.root) else {
            continue;
        };
        let part = part_of(&lowered.template.chunks, each.part);
        if let Some(crate::template_ir::Part::Each {
            collection, key, ..
        }) = part
            && regions
                .iter()
                .any(|r| r.kind == RegionKind::List && r.part == each.part)
        {
            if element_at(cx, *resource, &each.path).is_none() {
                return Encoding::Unsupported {
                    construct: "a speculated loop over what is not a list of records",
                    reason: format!("part {} of `{page}` iterates `{collection}`", each.part),
                };
            }
            let found = Rows {
                part: each.part,
                binding: each.binding.clone(),
                collection: collection.clone(),
                key: key.clone().unwrap_or_default(),
            };
            rows.push((found, each.row()));
        }
        let of = given.entry(name.clone()).or_default().at(&each.row());
        if let Err(refused) = row_members(
            cx,
            &lowered,
            page,
            &each,
            *resource,
            &mut typed,
            &mut functions,
            of,
        ) {
            return refused;
        }
    }

    // Each part reading a speculated binding: the page's own, and a view's
    // composed into it (ADR-0136), by the path the template reads.
    let mut reads: Vec<(String, u32, usize)> = Vec::new();
    for hole in lowered.holes.clone() {
        // **A text part computed from a speculated value** (ADR-0228), whole:
        // its function, compiled here, from the value the page holds now.
        if let Some([(name, read)]) = hole.inputs.as_deref() {
            let Some((_, _, _, value)) = speculated.iter().find(|(n, ..)| n == read) else {
                continue;
            };
            if hole.nested {
                continue;
            }
            let (at, decl) = hole.origin;
            let Some(written) = cx.hirs[at].decl(decl).body.map(|b| cx.hirs[at].body(b)) else {
                continue;
            };
            let f = lowered!(lower::pure_expr(
                cx,
                at,
                decl,
                hole.expr,
                &[(name.clone(), value.clone())],
                &format!("{page}#part{}", hole.part.0),
                written.expr_span(hole.expr),
            ));
            if !matches!(f.ret, Type::Int | Type::Str | Type::Bool) {
                return Encoding::Unsupported {
                    construct: "a speculated part with no text form here",
                    reason: format!("part {} of `{page}` is a {:?}", hole.part.0, f.ret),
                };
            }
            functions.push(f);
            reads.push((read.clone(), hole.part.0, functions.len() - 1));
            continue;
        }
        let root = hole.path.split('.').next().unwrap_or_default();
        let Some((_, _, _, value)) = speculated.iter().find(|(n, ..)| n == root) else {
            continue;
        };
        if hole.nested {
            // Rendered with its region (ADR-0172).
            if in_a_region(hole.part.0) {
                continue;
            }
            return Encoding::Unsupported {
                construct: "a speculated value read inside a block",
                reason: format!(
                    "part {} of `{page}` reads `{root}` inside a block, whose instances \
                     this module does not address",
                    hole.part.0
                ),
            };
        }
        // The expression is compiled in the body it is written in. In a view,
        // its first name is the view's parameter, given the binding whole:
        // the view's path and the template's differ in that name alone.
        let (at, decl) = hole.origin;
        let Some(written) = cx.hirs[at].decl(decl).body.map(|b| cx.hirs[at].body(b)) else {
            continue;
        };
        let Some(own) = crate::template_ir::value_path_typed(
            (cx.sigs, cx.ws),
            (cx.hirs, at, decl),
            written,
            hole.expr,
        ) else {
            continue;
        };
        let tail = |p: &str| p.split_once('.').map(|(_, t)| t.to_string());
        if tail(&own) != tail(&hole.path) {
            return Encoding::Unsupported {
                construct: "a speculated value given to a view in part",
                reason: format!(
                    "part {} of `{page}` reads `{}` through a view given a field of `{root}`, \
                     and a view's part is recomputed from a binding given whole",
                    hole.part.0, hole.path
                ),
            };
        }
        let name = own.split('.').next().unwrap_or_default().to_string();
        let f = lowered!(lower::pure_expr(
            cx,
            at,
            decl,
            hole.expr,
            &[(name, value.clone())],
            &format!("{page}#part{}", hole.part.0),
            written.expr_span(hole.expr),
        ));
        if !matches!(f.ret, Type::Int | Type::Str | Type::Bool) {
            return Encoding::Unsupported {
                construct: "a speculated part with no text form here",
                reason: format!("part {} of `{page}` is a {:?}", hole.part.0, f.ret),
            };
        }
        functions.push(f);
        reads.push((root.to_string(), hole.part.0, functions.len() - 1));
    }

    let program = lower::program_of(cx, functions);
    let mut source = format!(
        "// Generated by pw: optimistic speculation for {page} (ADR-0122). Do not edit.\n\n"
    );
    for (n, f) in program.functions.iter().enumerate() {
        match super::js_pure::isolated(f, &program) {
            Ok(js) => source.push_str(&format!("const f{n} = {js};\n\n")),
            Err(reason) => {
                return Encoding::Unsupported {
                    construct: "a speculation outside the JavaScript backend",
                    reason,
                };
            }
        }
    }
    source.push_str("export const decode = {\n");
    // A value of a type that contains itself as its nodes, which the server
    // writes by its query's type (ADR-0233). Until then the server wrote it
    // nested, knowing no type, and it was refused here (ADR-0205 §5).
    for (name, _, _, value) in speculated.iter().filter(|(n, ..)| !aliases.contains_key(n)) {
        match super::js_pure::decoder_of_nodes(&program, value, "j") {
            Ok(d) => source.push_str(&format!("  {}: (j) => {d},\n", json(name))),
            Err(reason) => {
                return Encoding::Unsupported {
                    construct: "a speculated value the server cannot send",
                    reason,
                };
            }
        }
    }
    // Each alias, by the binding whose value it is rendered from (ADR-0312).
    source.push_str("};\n\nexport const aliases = {\n");
    for (alias, owner) in &aliases {
        source.push_str(&format!("  {}: {},\n", json(alias), json(owner)));
    }
    source.push_str("};\n\nexport const parts = {\n");
    for (name, ..) in &speculated {
        let mine: Vec<String> = reads
            .iter()
            .filter(|(b, ..)| b == name)
            .map(|(_, part, f)| format!("{}: f{f}", json(&part.to_string())))
            .collect();
        source.push_str(&format!("  {}: {{ {} }},\n", json(name), mine.join(", ")));
    }
    // Each value a region computes (ADR-0235), by the path the template
    // reads it: the browser gives it to the renderer with the region's values.
    source.push_str("};\n\nexport const computed = {\n");
    for (name, ..) in &speculated {
        let mut mine: Vec<String> = in_regions
            .iter()
            .filter(|(b, ..)| b == name)
            .map(|(_, path, f)| format!("{}: f{f}", json(path)))
            .collect();
        // And the value itself, as the server draws it, for a region that is
        // drawn from it whole. A list at the top is drawn row by row.
        let whole = |r: &Region| r.binding == *name && r.kind != RegionKind::List;
        if let Some(given) = given.get(name).filter(|g| !g.is_empty())
            && regions.iter().any(whole)
        {
            mine.push(format!("{}: (value) => {}", json(name), given.js("value")));
        }
        source.push_str(&format!("  {}: {{ {} }},\n", json(name), mine.join(", ")));
    }
    // Each region, by the binding it reads (ADR-0172): what the browser
    // renders again from the speculated value, and for a loop, what each row
    // reads through a member.
    source.push_str("};\n\nexport const regions = {\n");
    for (name, ..) in &speculated {
        let mine: Vec<String> = regions
            .iter()
            .filter(|r| r.binding == *name)
            .map(|r| match r.kind {
                RegionKind::Attribute => {
                    format!("{{ kind: \"attribute\", part: {} }}", r.part)
                }
                RegionKind::Block => {
                    format!("{{ kind: \"block\", part: {} }}", r.part)
                }
                RegionKind::Captures => {
                    format!("{{ kind: \"captures\", part: {} }}", r.part)
                }
                RegionKind::List => {
                    let (found, row) = rows
                        .iter()
                        .find(|(rows, _)| rows.part == r.part)
                        .cloned()
                        .unwrap_or_default();
                    let row = given.get(name).and_then(|g| g.get(&row));
                    let reads = row.map(Given::of_a_row).unwrap_or_default();
                    format!(
                        "{{ kind: \"list\", part: {}, binding: {}, collection: {}, key: {}, rows: {{ {} }} }}",
                        r.part,
                        json(&found.binding),
                        json(&found.collection),
                        json(&found.key),
                        reads.join(", ")
                    )
                }
            })
            .collect();
        source.push_str(&format!("  {}: [{}],\n", json(name), mine.join(", ")));
    }
    source.push_str("};\n\nexport const commands = {\n");
    for command in commands {
        let mine: Vec<String> = transitions
            .iter()
            .filter(|t| t.command == *command)
            .map(|t| {
                let args: Vec<String> = t
                    .params
                    .iter()
                    .enumerate()
                    .map(|(i, ty)| super::js_pure::decoder(&program, ty, &format!("args[{i}]")))
                    .collect::<Result<_, _>>()?;
                Ok(format!(
                    "{{ binding: {}, transition: (value, args) => f{}(value, {}) }}",
                    json(&t.binding),
                    t.function,
                    args.join(", ")
                ))
            })
            .collect::<Result<_, String>>()
            .unwrap_or_default();
        if !mine.is_empty() {
            source.push_str(&format!("  {}: [{}],\n", json(command), mine.join(", ")));
        }
    }
    source.push_str("};\n");

    Encoding::Encoded(Speculation {
        page: page.to_string(),
        bindings: speculated
            .iter()
            .filter(|(name, ..)| !aliases.contains_key(name))
            .map(|(name, resource, key, _)| Binding {
                binding: name.clone(),
                resource: crate::resolve::declaration(cx.hirs, *resource)
                    .and_then(|_| {
                        cx.hirs.iter().find_map(|h| {
                            h.all_decls()
                                .find(|(_, d)| {
                                    crate::resolve::declaration(cx.hirs, *resource)
                                        .is_some_and(|r| std::ptr::eq(r, *d))
                                })
                                .map(|(id, _)| crate::contract::component_id(h, id))
                        })
                    })
                    .unwrap_or_default(),
                key: key.clone(),
                aliases: aliases
                    .iter()
                    .filter(|(_, owner)| *owner == name)
                    .map(|(alias, _)| alias.clone())
                    .collect(),
            })
            .collect(),
        commands: transitions
            .iter()
            .map(|t| t.command.clone())
            .fold(Vec::new(), |mut v, c| {
                if !v.contains(&c) {
                    v.push(c);
                }
                v
            }),
        // A handler's that reads two speculated values is one part, written by either.
        regions: (regions.iter().map(|r| r.part).collect::<BTreeSet<_>>())
            .into_iter()
            .collect(),
        source,
    })
}

fn json(s: &str) -> String {
    serde_json::Value::String(s.to_string()).to_string()
}

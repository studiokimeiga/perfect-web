//! Charter §8.5, §7.8 — what a resumable handler may capture.
//!
//! A `resumable(captures = { .. })` handler does not close over the browser's
//! memory; its captures are **serialized into the resume manifest**, which
//! ships with the document. Two things follow, and the corpus writes one
//! fixture for each:
//!
//! - **R-010** captures a live `DatabaseConnection`. Serializing it is not
//!   merely lossy, it is impossible — the value *is* the open socket.
//! - **R-030** captures a `Cart`, which only a `session query` produces.
//!   Anything in the manifest inherits the document's cacheability, so a
//!   session-scoped value in it is served to whoever the shell is served to.
//!
//! Both are read from declarations. A type is unserializable because some
//! function declares `resource.acquire<T>` for it, and a type is
//! session-scoped because the query producing it is declared `session`. There
//! is no list of unserializable types in the compiler, and adding a resource
//! to a library brings both consequences with it.
//!
//! # This module is a POLICY, not an analysis
//!
//! Architect ruling, 2026-08-07:
//!
//! > Remote-capable is not equivalent to resume-serializable. But they are two
//! > policies over the same underlying semantic fact: whether a typed value can
//! > safely cross a boundary. Don't build a second `is_remote_capable_type()`
//! > beside `is_serializable_capture()`.
//!
//! So `boundary.rs` owns [`crate::boundary::TypeFacts`] and
//! [`crate::boundary::can_cross`]; this module supplies
//! `Boundary::Resume` and turns the verdict into the two diagnostics the
//! corpus names. `binding.rs` supplies `Boundary::RemoteCall` over exactly the
//! same facts.
//!
//! The maps `TypeFacts` holds were declared here until 2026-08-07 and moved
//! rather than copied — one analysis, or the two would agree until the day one
//! of them changed.

use std::collections::BTreeMap;

use crate::boundary::{
    Blocked, Boundary, BoundaryContext, Crossing, Direction, Violation, can_cross,
};
use crate::codes;
use crate::diagnostics::{Detector, Diagnostic, Related, Repair, Severity};
use crate::hir::{AttrValue, Decl, DeclId, DeclKind, Expr, ExprId, Hir, Node, Span};
use crate::lexical::{Binder, Lexical};
use crate::privacy::Restriction;
use crate::resolve::{DefId, Resolution, Workspace};
use crate::signatures::Signatures;

/// What a view's handlers take of each of its parameters they capture, by the
/// view and the parameter's name.
pub type Captured = BTreeMap<DefId, BTreeMap<String, Taken>>;

/// What handlers take of one parameter into the document: the parts of it
/// they read ([`capture_paths`]).
#[derive(Debug, Clone, Default)]
pub struct Taken {
    /// What is in those parts.
    holds: crate::privacy::Label,
    /// The view does not say of what type one of them is.
    unsaid: bool,
}

/// **The parameters of each view whose value a handler captures**
/// (ADR-0136): a handler written in the view, or in a view it uses, that
/// captures the parameter or a value read from it. A view composed into a
/// page writes what its handlers capture into the page's document, so the
/// page checks each such value where it gives it ([`captured_props`]).
pub fn captured_params(
    hirs: &[&Hir],
    sigs: &Signatures,
    summaries: &crate::labels::Summaries,
) -> Captured {
    let mut out = BTreeMap::new();
    for (unit, hir) in hirs.iter().enumerate() {
        for (id, decl) in hir.all_decls() {
            if decl.kind == DeclKind::View {
                let def = DefId { unit, decl: id.0 };
                captured_by(hirs, sigs, summaries, def, &mut out, &mut Vec::new());
            }
        }
    }
    out
}

fn captured_by(
    hirs: &[&Hir],
    sigs: &Signatures,
    summaries: &crate::labels::Summaries,
    def: DefId,
    memo: &mut Captured,
    within: &mut Vec<DefId>,
) -> BTreeMap<String, Taken> {
    if let Some(found) = memo.get(&def) {
        return found.clone();
    }
    // A view that contains itself is refused (PW5020), and not followed.
    if within.contains(&def) {
        return BTreeMap::new();
    }
    let hir = hirs[def.unit];
    let decl = hir.decl(DeclId(def.decl));
    let Some(body) = decl.body.map(|b| hir.body(b)) else {
        return BTreeMap::new();
    };
    within.push(def);
    let lexical = Lexical::build(decl, body);
    let param = |e: ExprId| {
        param_of(&lexical, body, e).and_then(|i| decl.params.get(i).map(|p| p.name.clone()))
    };
    let mut found: BTreeMap<String, Taken> = BTreeMap::new();
    let handlers = handlers_in(body);
    if !handlers.is_empty() {
        let id = DeclId(def.decl);
        let imports = crate::labels::imported_modules(hir);
        let labels = crate::labels::Labels::of_decl(sigs, hir, id, body, &imports, Some(summaries));
        for lambda in handlers {
            let reads = capture_reads(body, &lexical, lambda);
            for (name, _, e) in captures_of(body, &lexical, lambda) {
                let Some(param) = param(e) else { continue };
                let taken = found.entry(param).or_default();
                for (_, read) in reads.iter().filter(|(path, _)| covers(&name, path)) {
                    taken.holds = taken.holds.join(&labels.all_of(body, *read));
                    taken.unsaid |= labels.known(body, *read).key().is_none();
                }
            }
        }
    }
    for (e, used, _, given) in props_in(body, sigs.workspace(), def.unit) {
        if let Some(more) = captured_by(hirs, sigs, summaries, used, memo, within).get(&given)
            && let Some(param) = param(e)
        {
            let taken = found.entry(param).or_default();
            taken.holds = taken.holds.join(&more.holds);
            taken.unsaid |= more.unsaid;
        }
    }
    within.pop();
    memo.insert(def, found.clone());
    found
}

/// **What each handler in the program captures, by where it is written**
/// (ADR-0134): the paths a template's event part carries, derived as the
/// resume artifacts derive them, without the identities those derive from
/// source. What a plan needs to know what a document holds (ADR-0137).
pub fn capture_map(hirs: &[&Hir], sigs: &Signatures) -> crate::template_ir::Handlers {
    let mut out = crate::template_ir::Handlers::new();
    for (unit, hir) in hirs.iter().enumerate() {
        for (id, decl) in hir.all_decls() {
            let Some(body) = decl.body.map(|b| hir.body(b)) else {
                continue;
            };
            let lambdas = handlers_in(body);
            if lambdas.is_empty() {
                continue;
            }
            let types = crate::infer::Types::of_decl(sigs, hir, id, body);
            for lambda in lambdas {
                out.insert(
                    (unit, id, lambda),
                    (String::new(), capture_paths(body, types.lexical(), lambda)),
                );
            }
        }
    }
    out
}

/// Each prop a view is given in `body`: its value, the view and its name as
/// written, and the parameter.
fn props_in(
    body: &crate::hir::Body,
    ws: &Workspace,
    at: usize,
) -> Vec<(ExprId, DefId, String, String)> {
    let mut roots = Vec::new();
    for e in body.walk() {
        if let Expr::Template { roots: r, .. } = body.expr(e) {
            roots.extend(r.iter().copied());
        }
    }
    let mut out = Vec::new();
    for n in body.walk_markup(&roots) {
        let Node::Element { tag, attrs, .. } = body.node(n) else {
            continue;
        };
        if !tag.starts_with(|c: char| c.is_ascii_uppercase()) {
            continue;
        }
        let ui = crate::resolve::Namespace::Ui;
        let (Resolution::Local(def) | Resolution::Imported { def, .. }) =
            ws.resolve_in(at, ui, tag)
        else {
            continue;
        };
        for a in attrs {
            if let AttrValue::Expr(e) = &a.value {
                out.push((*e, def, tag.clone(), a.name.clone()));
            }
        }
    }
    out
}

/// **The props in `body` whose value a composed view's handler captures**
/// (ADR-0136): each one's expression, the view's name, the parameter it
/// gives, and what the handler takes of it.
pub(crate) fn captured_props(
    body: &crate::hir::Body,
    ws: &Workspace,
    at: usize,
    captured: &Captured,
) -> Vec<(ExprId, String, String, Taken)> {
    props_in(body, ws, at)
        .into_iter()
        .filter_map(|(e, def, tag, given)| {
            let taken = captured.get(&def)?.get(&given)?.clone();
            Some((e, tag, given, taken))
        })
        .collect()
}

/// The parameter a value in `body` is read from, through the markup's
/// bindings: `item` for `item.id`, and for `tag.name` inside `{#each
/// item.tags as tag}`.
fn param_of(lexical: &Lexical, body: &crate::hir::Body, e: ExprId) -> Option<usize> {
    let mut root = e;
    while let Expr::Field { base, .. } = body.expr(root) {
        root = *base;
    }
    param_of_binder(lexical, body, lexical.binder(root)?)
}

fn param_of_binder(lexical: &Lexical, body: &crate::hir::Body, b: Binder) -> Option<usize> {
    match b {
        Binder::Param(i) => Some(i),
        Binder::Each(node) => lexical
            .each_blocks()
            .find(|(n, ..)| *n == node)
            .and_then(|(_, _, head)| head)
            .and_then(|head| param_of_binder(lexical, body, head)),
        Binder::Arm(node, _) => lexical
            .template_arms()
            .find(|(n, _)| *n == node)
            .and_then(|(_, subject)| param_of(lexical, body, subject)),
        _ => None,
    }
}

/// The captures with their spans, for a diagnostic that points at one.
fn captures_with_spans(
    body: &crate::hir::Body,
    types: &crate::infer::Types<'_>,
    lambda: ExprId,
) -> Vec<(String, Span, Option<crate::resolved::ResolvedType>)> {
    captures_of(body, types.lexical(), lambda)
        .into_iter()
        .map(|(name, span, expr)| (name, span, types.of(body, expr)))
        .collect()
}

/// **Is `e`, an `on:` attribute's value, a handler?** A lambda (ADR-0134),
/// or a declaration named by its path, `on:submit={save}`, which is
/// `(e) => save(e)` (ADR-0199, ADR-0195's ruling 12). A name that is no
/// declaration's is no handler: the build refuses its event part.
pub(crate) fn is_handler_value(body: &crate::hir::Body, e: ExprId) -> bool {
    matches!(
        body.expr(e),
        Expr::Lambda { .. } | Expr::Name(_) | Expr::Field { .. }
    )
}

/// **The name an `on:` value is read through**: `save`, or `forms` in
/// `forms.save` (ADR-0199). Where a local binds it, the value is the local's,
/// which is no handler, and the checker refuses it (`annotations.rs`).
pub(crate) fn root_name(body: &crate::hir::Body, e: ExprId) -> Option<ExprId> {
    let mut root = e;
    while let Expr::Field { base, .. } = body.expr(root) {
        root = *base;
    }
    matches!(body.expr(root), Expr::Name(_)).then_some(root)
}

/// **Each `on:` attribute's value that is a handler** (ADR-0134): a lambda,
/// written `resumable(..)` or not, or a declaration's name (ADR-0199).
pub(crate) fn handler_lambdas(body: &crate::hir::Body) -> std::collections::BTreeSet<ExprId> {
    let mut out = std::collections::BTreeSet::new();
    for id in body.walk() {
        let Expr::Template { roots, .. } = body.expr(id) else {
            continue;
        };
        for n in body.walk_markup(roots) {
            let crate::hir::Node::Element { attrs, .. } = body.node(n) else {
                continue;
            };
            for a in attrs {
                if let (Some(("on", _)), crate::hir::AttrValue::Expr(e)) = (a.namespace(), &a.value)
                    && is_handler_value(body, *e)
                {
                    out.insert(*e);
                }
            }
        }
    }
    out
}

/// **Each `on:` attribute's lambda, with its event** (ADR-0138): `input` for
/// `on:input|prevent={(e) => ..}`.
pub(crate) fn handler_events(body: &crate::hir::Body) -> Vec<(String, ExprId)> {
    let mut roots = Vec::new();
    for e in body.walk() {
        if let Expr::Template { roots: r, .. } = body.expr(e) {
            roots.extend(r.iter().copied());
        }
    }
    let mut out = Vec::new();
    for n in body.walk_markup(&roots) {
        let Node::Element { attrs, .. } = body.node(n) else {
            continue;
        };
        for a in attrs {
            if let (Some((event, _)), AttrValue::Expr(e)) = (a.event(), &a.value)
                && is_handler_value(body, *e)
            {
                out.push((event.to_string(), *e));
            }
        }
    }
    out
}

/// **Each command a page's or a view's handler calls** (ADR-0154), with
/// where each call is written: what a browser sends, and can send twice.
pub fn sent_commands(
    hirs: &[&Hir],
    sigs: &Signatures,
) -> BTreeMap<DefId, Vec<(usize, crate::hir::Span)>> {
    let mut out: BTreeMap<DefId, Vec<(usize, crate::hir::Span)>> = BTreeMap::new();
    for (unit, hir) in hirs.iter().enumerate() {
        for (_, decl) in hir.all_decls() {
            let Some(b) = decl.body else { continue };
            let body = hir.body(b);
            let handlers = handlers_in(body);
            if handlers.is_empty() {
                continue;
            }
            let lexical = crate::lexical::Lexical::build(decl, body);
            for handler in handlers {
                for e in body.walk_from(handler) {
                    // A command named as the handler, `on:press={clear}`, is
                    // sent as a call of it is (ADR-0199); a local's value is
                    // not.
                    let callee = match body.expr(e) {
                        Expr::Call { callee, .. } => callee,
                        Expr::Name(_) | Expr::Field { .. }
                            if e == handler
                                && !root_name(body, e)
                                    .is_some_and(|r| lexical.binder(r).is_some()) =>
                        {
                            &handler
                        }
                        _ => continue,
                    };
                    let path = crate::infer::path_of(body, *callee);
                    let Some(def) = crate::page_values::resolve_term(sigs.workspace(), unit, &path)
                    else {
                        continue;
                    };
                    if sigs.kind_of(def) == Some(crate::hir::DeclKind::Command) {
                        // With its unit: a page in another file than the
                        // command's calls it (ADR-0321).
                        out.entry(def).or_default().push((unit, body.expr_span(e)));
                    }
                }
            }
        }
    }
    out
}

/// **Every handler in a body, in the order it is written** (ADR-0134): each
/// `on:` lambda, and each lambda written `resumable(..)`. Until 2026-10-02 only
/// the second was a handler, and an `on:press={() => ..}` built into a button
/// with no code behind it.
pub(crate) fn handlers_in(body: &crate::hir::Body) -> Vec<ExprId> {
    let on = handler_lambdas(body);
    body.walk()
        .into_iter()
        .filter(|e| match body.expr(*e) {
            Expr::Lambda {
                descriptor: Some(d),
                ..
            } if is_resumable(body, *d) => true,
            Expr::Lambda { .. } | Expr::Name(_) | Expr::Field { .. } => on.contains(e),
            _ => false,
        })
        .collect()
}

/// **What a handler captures** (ADR-0134), each with where it is written and
/// the expression its binding is resolved at.
///
/// A handler that lists its captures, `resumable(captures = { item })`,
/// captures what it lists, and PW5025 holds it to reading nothing else. One
/// that lists nothing captures what it reads that the body around it binds:
/// a parameter, a binding, a loop's item, an arm's name. That is exactly the
/// list it would have had to write. Not what it binds itself, not a
/// declaration (its code is compiled, not carried), and not a signal (the
/// browser holds it, and the handler reaches it through its context).
pub(crate) fn captures_of(
    body: &crate::hir::Body,
    lexical: &crate::lexical::Lexical,
    lambda: ExprId,
) -> Vec<(String, Span, ExprId)> {
    let Expr::Lambda {
        descriptor,
        body: inner,
        ..
    } = body.expr(lambda)
    else {
        return Vec::new();
    };
    if let Some(d) = descriptor
        && is_resumable(body, *d)
    {
        return captures(body, *d);
    }
    // What `bind:value` wrote reads its event and sets its signal, and
    // captures nothing (ADR-0142); a binding of anything else is PW5304's.
    if body.bound.contains(&lambda) {
        return Vec::new();
    }
    let own = crate::resolve::local_bindings_from(body, lambda);
    let signal = |b: crate::lexical::Binder| {
        body.signals.iter().any(|s| {
            matches!(body.expr(*s), Expr::Let { pat: Some(p), .. }
                if b == crate::lexical::Binder::Pattern(*p))
        })
    };
    let mut out: Vec<(String, Span, ExprId)> = Vec::new();
    for e in body.walk_from(*inner) {
        let Expr::Name(n) = body.expr(e) else {
            continue;
        };
        let Some(b) = lexical.binder(e) else {
            continue;
        };
        if own.contains(n) || signal(b) || out.iter().any(|(m, ..)| m == n) {
            continue;
        }
        out.push((n.clone(), body.expr_span(e), e));
    }
    out
}

/// The capture schema a handler declares: (name, type) per capture.
///
/// E7V's build-time half. The runtime compares content hashes ACROSS
/// deployments; within one build there is no version skew, so the question is
/// narrower — does every capture have a type the manifest can name? A capture
/// whose type this build cannot determine yields a schema hash derived from a
/// guess, and a guessed hash matches nothing, so every resume would fail after
/// deployment for a reason nobody could diagnose from the deployment.
/// Is this descriptor a `resumable(..)` call at all?
///
/// Separate from "does it capture anything". The two were one test — an empty
/// capture list meant no resume artifact — and that silently denied an identity
/// to `resumable() => clear_cart()`, a handler that legitimately needs nothing
/// from the document. Without an identity it cannot be authorised, so the
/// button rendered, existed, and could never work; nothing said so.
pub(crate) fn is_resumable(body: &crate::hir::Body, descriptor: ExprId) -> bool {
    let Expr::Call { callee, .. } = body.expr(descriptor) else {
        return false;
    };
    matches!(body.expr(*callee), Expr::Name(n) if n == "resumable")
}

pub(crate) fn capture_names_and_types(
    body: &crate::hir::Body,
    types: &crate::infer::Types<'_>,
    lambda: ExprId,
) -> Vec<(String, Option<crate::resolved::ResolvedType>)> {
    captures_of(body, types.lexical(), lambda)
        .into_iter()
        .map(|(name, _, expr)| (name, types.of(body, expr)))
        .collect()
}

/// **What the resume manifest for this declaration may hold.**
///
/// Architect ruling, 2026-08-08, correcting the first version of the boundary
/// model:
///
/// > A resume manifest *does* have a privacy destination: the privacy
/// > scope/partition of the document or resumable region containing it. […] We
/// > explicitly wanted private resumable regions to be possible. Otherwise any
/// > session-private UI state becomes inherently non-resumable.
///
/// So a `session view`'s manifest may hold a `Session<SessionId>` value, and a
/// `Public` one may not — the difference being the enclosing declaration's own
/// scope, which is where it was already written.
///
/// **Derived from what already decides the question**, and from nothing new: a
/// declaration's `visibility` is what `check.rs::label_of` reads and what
/// `TypeFacts` reads to scope a produced type. `cache private` says the same
/// thing about a page whose entries are per-session, so it is read too — a page
/// that is cached per session is a document served to one session.
///
/// Unmarked is `Public`, which is R-030's case: a `view` with no visibility
/// renders into the shared shell, and a session value in that shell is served
/// to whoever the shell is served to.
/// **A page's scope, as its documents' resume manifest says it**
/// (ADR-0300): `public`, or the principal its documents are partitioned by
/// (`session:`, `user:`, `organization:`), or `private:` where it is cached
/// privately and names none. Read from [`manifest_scope`], so the two cannot
/// say different things; the browser's decision holds a capture to it.
pub fn page_scope(hir: &Hir, decl: &Decl) -> &'static str {
    let Some(label) = manifest_scope(hir, decl) else {
        return "private:";
    };
    match label.restrictions().next() {
        None => "public",
        Some(Restriction::Session(_)) => "session:",
        Some(Restriction::User(_)) => "user:",
        Some(Restriction::Organization(_)) => "organization:",
        // A page is no device's and holds no capability's secret.
        Some(Restriction::Device | Restriction::Secret(_) | Restriction::Argument(_)) => "private:",
    }
}

pub(crate) fn manifest_scope(hir: &Hir, decl: &Decl) -> Option<crate::privacy::Label> {
    // A declared principal. `session`, `user` and `organization` each name WHO
    // the scope belongs to, which is what a flow relation needs.
    let by_visibility = match decl.visibility.as_deref() {
        Some("session") => Some(Restriction::Session("SessionId".into())),
        Some("user") => Some(Restriction::User("UserId".into())),
        Some("organization") => Some(Restriction::Organization("OrganizationId".into())),
        _ => None,
    };

    // **`cache private` names no principal, so it cannot supply one.**
    //
    // This mapped `private` to `Session<SessionId>` for one commit. Architect
    // ruling, 2026-08-08:
    //
    // > That's too specific. `private` = not globally shareable;
    // > `Session<A>` = shareable specifically within session A; `User<U>` =
    // > shareable specifically with user U. A generic `private` flag doesn't
    // > contain enough information to invent a principal. […] If only "private"
    // > is known but no principal/partition can be established, the privacy
    // > decision should be Blocked, not guessed.
    //
    // Inventing `Session` there would have let a user-partitioned document
    // accept a session value and a session-partitioned one accept a user value,
    // in both directions, silently.
    //
    // Read through `check.rs::declared_cache` because a `query` writes the
    // policy in its block and a `page` writes it inside its body.
    let privately_cached =
        crate::check::declared_cache(hir, decl).is_some_and(|(v, _)| v == "private");

    match (by_visibility, privately_cached) {
        // A principal is declared. `cache private` beside it adds nothing: it
        // says the same thing less precisely.
        (Some(r), _) => Some(crate::privacy::Label::of(r)),
        // Private, and nothing says to whom. **Not public** — that would let a
        // session value into a document the author marked private — and not a
        // guessed principal. No answer.
        (None, true) => None,
        // Nothing private about it: the shared shell. R-030's case.
        (None, false) => Some(crate::privacy::Label::public()),
    }
}

/// **A capture of what the device keeps is written where the device is**
/// (track `device-store`, ADR-0366): such a value exists only in the
/// browser, which renders the parts that read it, and writes their handlers'
/// captures into the document it holds, on the device. The server writes a
/// capture of one only at its declared default, a constant of the program's
/// own text. So `Device` is no restriction on the document a capture lands
/// in; every other one is, as before.
fn written_by_its_device(label: crate::privacy::Label) -> crate::privacy::Label {
    label
        .restrictions()
        .filter(|r| **r != crate::privacy::Restriction::Device)
        .fold(crate::privacy::Label::public(), |l, r| {
            l.join(&crate::privacy::Label::of(r.clone()))
        })
}

pub fn check(
    hir: &Hir,
    sigs: &Signatures,
    summaries: &crate::labels::Summaries,
    facts: &crate::boundary::TypeFacts,
    // Which parameters each view's handlers capture, and which file this is
    // (ADR-0136).
    captured: &Captured,
    unit: usize,
    out: &mut Vec<Diagnostic>,
) {
    for (id, decl) in hir.all_decls() {
        let Some(body_id) = decl.body else { continue };
        let body = hir.body(body_id);
        // A declaration with no handler of its own can still supply a
        // value captured by a composed view's handler (ADR-0136).
        let handlers = handlers_in(body);
        let props = captured_props(body, sigs.workspace(), unit, captured);
        if handlers.is_empty() && props.is_empty() {
            continue;
        }
        let at = hir.decl_span(id);

        // The two questions are answered from two different facts, because they
        // are different questions and a value can pass one and fail the other:
        //
        //   can this value be serialized?      -> its TYPE (is it a resource)
        //   may it cross this boundary?        -> its LABEL (is it private)
        //
        // Both are now `boundary::can_cross`'s, and the split above is the
        // reason `TransferProfile` is per-type while the label travels in the
        // `BoundaryContext`.
        //
        // Reading a capture's type from the declaration's parameter list was
        // the narrow version: it saw `connection: DatabaseConnection` and
        // nothing else. `Types` follows a chain and `Labels` follows a value,
        // so a capture that is a field, a rebinding or a branch is answered
        // the same way as a bare parameter.
        let types = crate::infer::Types::of_decl(sigs, hir, id, body);
        let imports = crate::labels::imported_modules(hir);
        let labels = crate::labels::Labels::of_decl(sigs, hir, id, body, &imports, Some(summaries));
        // **Where the manifest lands.** A resume manifest ships with its
        // document, so what it may hold is what that document may hold.
        let destination = manifest_scope(hir, decl);

        for lambda in handlers {
            // Build-time artifact agreement: every capture must have a type
            // the manifest can name.
            //
            // `Crossing::Blocked` is exactly this — the analysis has no basis
            // to decide — and asking for it rather than testing `ty.is_some()`
            // keeps one definition of "this build could not determine the
            // type". The diagnostic stays here because what a BLOCKED crossing
            // means for a resume manifest (a schema hash derived from a guess)
            // is this policy's to say.
            for (name, span, ty) in captures_with_spans(body, &types, lambda) {
                if !matches!(
                    can_cross(
                        &facts.profile(ty.as_ref()),
                        &BoundaryContext {
                            boundary: Boundary::Resume,
                            direction: Direction::Outbound,
                            // Public and a public destination, so the only
                            // verdict this loop can see is the schema one. The
                            // privacy question is asked once, below, with the
                            // real label and the real destination.
                            label: crate::privacy::Label::public(),
                            destination: Some(crate::privacy::Label::public()),
                        },
                    ),
                    Crossing::Blocked(Blocked::UndeterminedSchema)
                ) {
                    continue;
                }
                out.push(Diagnostic {
                    code: codes::RESUME_CAPTURE_SCHEMA_UNNAMEABLE.id,
                    invariant: codes::RESUME_CAPTURE_SCHEMA_UNNAMEABLE.invariant,
                    reason: "capture_has_no_nameable_type",
                    detector: Detector::PatternMatrix,
                    severity: Severity::Error,
                    message: format!("`{name}` has no type the resume manifest can name"),
                    primary_span: span,
                    related: vec![Related::new(
                        at.clone(),
                        format!("`{}` declares the handler", decl.name),
                    )],
                    explanation: Some(format!(
                        "A resume manifest carries a schema hash derived from what a \
                         handler captures, and the running code compares it against \
                         the schema its own build produced. A capture whose type this \
                         build cannot determine yields a hash derived from a guess, \
                         which matches nothing — so every resume of `{}` would fail \
                         after deployment, for a reason nobody could diagnose from the \
                         deployment. Name the type here, where it is still a compile \
                         error.",
                        decl.name
                    )),
                    repairs: vec![Repair {
                        description: format!(
                            "annotate `{name}`, or capture a value whose type is declared"
                        ),
                        replacement: None,
                    }],
                });
            }

            // **One call, two diagnostics.** The union of label and producer
            // scope, the resource check and their ordering all live in
            // `boundary.rs` now; what is left here is which message each
            // verdict earns, which is what makes this a policy rather than a
            // second analysis.
            let reads = capture_reads(body, types.lexical(), lambda);
            for (name, span, expr) in captures_of(body, types.lexical(), lambda) {
                let ty = types.of(body, expr);
                // What it reads of it is written there, and what is in that.
                let read = reads.iter().filter(|(path, _)| covers(&name, path));
                let read: Vec<_> = read
                    .map(|(path, e)| (path, labels.all_of(body, *e), labels.known(body, *e)))
                    .collect();
                let own = labels.label(body, expr);
                let held = read
                    .iter()
                    .fold(own.clone(), |l, (_, held, _)| l.join(held));
                let verdict = can_cross(
                    &facts.profile(ty.as_ref()),
                    &BoundaryContext {
                        boundary: Boundary::Resume,
                        direction: Direction::Outbound,
                        label: written_by_its_device(held),
                        destination: destination.clone(),
                    },
                );
                // Where in it that is.
                let within = |r: &Restriction| {
                    let path = read.iter().find_map(|(path, held, ty)| {
                        let inside = sigs.found_in(ty, r);
                        let of = held.restrictions().any(|h| h == r);
                        of.then(|| [vec![path.to_string()], inside].concat().join("."))
                    });
                    path.filter(|_| !own.restrictions().any(|o| o == r))
                        .unwrap_or_else(|| name.clone())
                };
                match verdict {
                    Crossing::Violation(Violation::Resource { ty, producer }) => {
                        out.push(unserializable(decl, &name, &ty, &producer, span, &at));
                    }
                    Crossing::Violation(Violation::Private { restriction }) => {
                        let name = within(&restriction);
                        out.push(private_value(decl, &name, &restriction, span, &at));
                    }
                    Crossing::Violation(Violation::Function { ty }) => {
                        out.push(captured_function(decl, &name, &ty, span, &at));
                    }
                    // The region is private and names no principal, so there
                    // is no destination to check against. Reported rather than
                    // waved through: a manifest whose scope nobody can state is
                    // one nobody can say is safe.
                    Crossing::Blocked(Blocked::UnknownDestination { carries }) => {
                        out.push(unknown_destination(decl, &name, &carries, span, &at));
                    }
                    // Reported above, against the capture's own span, with the
                    // schema-hash explanation this boundary needs.
                    Crossing::Blocked(Blocked::UndeterminedSchema) | Crossing::Proven => {}
                }
            }
        }

        // **What a composed view's handler captures, given here** (ADR-0136).
        // The value a prop gives is written into this declaration's document,
        // as its own handler's capture would be, and crosses the same
        // boundary. Its type is the view's to check, where its handler is
        // written; whose value it is, and so whether this document may hold
        // it, is decided here, where it is given.
        for (e, tag, given, taken) in props {
            let ty = types.of(body, e);
            let mut held = labels.label(body, e).join(&taken.holds);
            if taken.unsaid {
                held = held.join(&labels.inside(body, e));
            }
            let verdict = can_cross(
                &facts.profile(ty.as_ref()),
                &BoundaryContext {
                    boundary: Boundary::Resume,
                    direction: Direction::Outbound,
                    label: held,
                    destination: destination.clone(),
                },
            );
            let name = crate::infer::path_of(body, e);
            let span = body.expr_span(e);
            let mut d = match verdict {
                Crossing::Violation(Violation::Private { restriction }) => {
                    private_value(decl, &name, &restriction, span, &at)
                }
                Crossing::Blocked(Blocked::UnknownDestination { carries }) => {
                    unknown_destination(decl, &name, &carries, span, &at)
                }
                _ => continue,
            };
            for r in &mut d.related {
                r.label = format!(
                    "`{}` gives it to `<{tag}>`, whose handler captures `{given}`",
                    decl.name
                );
            }
            out.push(d);
        }
    }
}

/// **What a handler reads of its captures**, as field paths: `item.id` in
/// `resumable(captures = { item }) => add_to_cart(item.id, PositiveInt(1))`.
///
/// One derivation with two readers. The renderer serializes exactly these onto
/// the element (`template_ir::Part::Event::captures`), nested by segment from
/// the rendering environment's root, and the compiled handler reads exactly
/// these (`backend::js`). A read through a capture is its longest field chain;
/// a capture used whole is its own path; a capture the body never reads is not
/// listed. The document carries what the handler needs, and the capture SCHEMA,
/// which `decide` compares, still names every capture.
///
/// Carrying less than the whole value is also what keeps it from going stale
/// in the common case: the store's handler reads `item.id`, the key of the
/// keyed loop it is rendered in, which a keyed patch never changes. Any other
/// field can change under a patch that does not re-render the element
/// (KNOWN_LIMITATIONS: captures are not a patched part).
///
/// Conservative where a name could mean something else. A capture whose root
/// the handler rebinds, through its parameters or any pattern inside it, is
/// carried whole: a field path taken through the wrong binding could name a
/// field the capture does not have, and the page would fail to render.
pub(crate) fn capture_paths(
    body: &crate::hir::Body,
    lexical: &crate::lexical::Lexical,
    lambda: ExprId,
) -> Vec<String> {
    let reads = capture_reads(body, lexical, lambda).into_iter();
    reads.map(|(path, _)| path).collect()
}

/// [`capture_paths`], each with the expression that reads it, or the capture's
/// own where it is carried whole.
fn capture_reads(
    body: &crate::hir::Body,
    lexical: &crate::lexical::Lexical,
    lambda: ExprId,
) -> Vec<(String, ExprId)> {
    let Expr::Lambda {
        params,
        body: inner,
        ..
    } = body.expr(lambda)
    else {
        return Vec::new();
    };
    let captured = captures_of(body, lexical, lambda);
    let mut rebound: std::collections::BTreeSet<String> = params
        .iter()
        .flat_map(|p| crate::labels::bound_names(body, *p))
        .map(|(n, _)| n)
        .collect();
    for e in body.walk_from(*inner) {
        let pats = match body.expr(e) {
            Expr::Let { pat: Some(p), .. } | Expr::For { pat: Some(p), .. } => vec![*p],
            Expr::Match { arms, .. } => arms.iter().map(|a| a.pat).collect(),
            Expr::Lambda { params, .. } => params.clone(),
            _ => Vec::new(),
        };
        rebound.extend(
            pats.into_iter()
                .flat_map(|p| crate::labels::bound_names(body, p))
                .map(|(n, _)| n),
        );
    }

    let mut read = BTreeMap::new();
    let mut inner_links = std::collections::BTreeSet::new();
    for e in body.walk_from(*inner) {
        if inner_links.contains(&e) {
            continue;
        }
        // `item.describe()` calls a method; it does not read a field named
        // `describe`. The receiver below it is still visited.
        if let Expr::Call { callee, .. } = body.expr(e)
            && matches!(body.expr(*callee), Expr::Field { .. })
        {
            inner_links.insert(*callee);
            continue;
        }
        let Some(path) = field_chain(body, e) else {
            continue;
        };
        let Some((capture, _, whole)) = captured.iter().find(|(c, ..)| covers(c, &path)) else {
            continue;
        };
        let mut link = e;
        while let Expr::Field { base, .. } = body.expr(link) {
            inner_links.insert(*base);
            link = *base;
        }
        let root = capture.split('.').next().unwrap_or(capture);
        let (path, at) = match rebound.contains(root) {
            true => (capture.clone(), *whole),
            false => (path, e),
        };
        read.insert(path, at);
    }
    // A path under another one is already carried by it.
    read.iter()
        .filter(|(p, _)| !read.keys().any(|q| q != *p && covers(q, p)))
        .map(|(p, e)| (p.clone(), *e))
        .collect()
}

/// **Where each capture's root is written in the descriptor**: `item` in
/// `resumable(captures = { item })`, by its name. The expression is the use
/// the root's binding is resolved at (ADR-0063), so a capture is typed by
/// the binding its name means there, not by another binding of the name.
pub(crate) fn capture_roots(
    body: &crate::hir::Body,
    lexical: &crate::lexical::Lexical,
    lambda: ExprId,
) -> std::collections::BTreeMap<String, ExprId> {
    let mut out = std::collections::BTreeMap::new();
    for (_, _, mut e) in captures_of(body, lexical, lambda) {
        while let Expr::Field { base, .. } = body.expr(e) {
            e = *base;
        }
        if let Expr::Name(n) = body.expr(e) {
            out.entry(n.clone()).or_insert(e);
        }
    }
    out
}

/// `item.id` for `Field { Name(item), id }`; nothing for any other shape.
pub(crate) fn field_chain(body: &crate::hir::Body, e: ExprId) -> Option<String> {
    match body.expr(e) {
        Expr::Name(n) => Some(n.clone()),
        Expr::Field { base, name } => field_chain(body, *base).map(|b| format!("{b}.{name}")),
        _ => None,
    }
}

/// Is `path` the value `capture` names, or a field inside it?
pub(crate) fn covers(capture: &str, path: &str) -> bool {
    path == capture
        || path
            .strip_prefix(capture)
            .is_some_and(|rest| rest.starts_with('.'))
}

fn captures(body: &crate::hir::Body, descriptor: ExprId) -> Vec<(String, Span, ExprId)> {
    let Expr::Call { callee, args } = body.expr(descriptor) else {
        return Vec::new();
    };
    if !matches!(body.expr(*callee), Expr::Name(n) if n == "resumable") {
        return Vec::new();
    }
    let mut out = Vec::new();
    for a in args
        .iter()
        .filter(|a| a.name.as_deref() == Some("captures"))
    {
        let Expr::Block { stmts } = body.expr(a.value) else {
            continue;
        };
        for s in stmts {
            let name = match body.expr(*s) {
                Expr::Name(n) => n.clone(),
                Expr::Field { .. } => crate::infer::path_of(body, *s),
                _ => continue,
            };
            out.push((name, body.expr_span(*s), *s));
        }
    }
    out
}

fn unserializable(
    decl: &Decl,
    name: &str,
    ty: &str,
    producer: &str,
    span: Span,
    at: &Span,
) -> Diagnostic {
    Diagnostic {
        code: codes::UNSERIALIZABLE_CAPTURE.id,
        invariant: codes::UNSERIALIZABLE_CAPTURE.invariant,
        reason: "resumable_handler_captures_a_resource",
        detector: Detector::PatternMatrix,
        severity: Severity::Error,
        message: format!("handler captures `{name}: {ty}`, which is not serializable"),
        primary_span: span,
        related: vec![Related::new(
            at.clone(),
            format!("`{}` declares the handler", decl.name),
        )],
        explanation: Some(format!(
            "A resumable handler may capture only serializable immutable values and \
             resource keys. `{ty}` is a resource — `{producer}` declares \
             `resource.acquire<{ty}>` — so the value IS the thing held open, not a \
             description of it. Serializing it cannot fail informatively at runtime; \
             it produces a manifest that is simply wrong."
        )),
        repairs: vec![Repair {
            description: format!(
                "capture the key that identifies what `{name}` points at, and acquire \
                 the resource again on the other side"
            ),
            replacement: None,
        }],
    }
}

/// A resumable handler that captures a function (ADR-0086).
fn captured_function(decl: &Decl, name: &str, ty: &str, span: Span, at: &Span) -> Diagnostic {
    Diagnostic {
        code: codes::UNSERIALIZABLE_CAPTURE.id,
        invariant: codes::UNSERIALIZABLE_CAPTURE.invariant,
        reason: "resumable_handler_captures_a_function",
        detector: Detector::PatternMatrix,
        severity: Severity::Error,
        message: format!("handler captures `{name}: {ty}`, which is not serializable"),
        primary_span: span,
        related: vec![Related::new(
            at.clone(),
            format!("`{}` declares the handler", decl.name),
        )],
        explanation: Some(
            "A resumable handler's captures are written onto the element as data, and \
             read back when the handler runs. A function is code, not data: nothing \
             encodes it, and the handler would have nothing to call."
                .to_string(),
        ),
        repairs: vec![Repair {
            description: format!(
                "call the function the handler needs by its name, and capture the data \
                 `{name}` would have been given"
            ),
            replacement: None,
        }],
    }
}

/// A private region that names no principal, holding a restricted value.
///
/// Architect ruling, 2026-08-08: *"If only 'private' is known but no
/// principal/partition can be established, the privacy decision should be
/// Blocked, not guessed."* The repair is to say which principal — which is
/// information the author has and the compiler does not.
fn unknown_destination(
    decl: &Decl,
    name: &str,
    carries: &[Restriction],
    span: Span,
    at: &Span,
) -> Diagnostic {
    let written = carries
        .iter()
        .map(|r| r.to_string())
        .collect::<Vec<_>>()
        .join(" and ");
    Diagnostic {
        code: codes::RESUME_DESTINATION_UNKNOWN.id,
        invariant: codes::RESUME_DESTINATION_UNKNOWN.invariant,
        reason: "private_region_names_no_principal",
        detector: Detector::PatternMatrix,
        severity: Severity::Error,
        message: format!(
            "`{}` is private but does not say to whom, so `{name}` cannot be \
             checked against it",
            decl.name
        ),
        primary_span: span,
        related: vec![Related::new(
            at.clone(),
            format!("`{}` declares the handler", decl.name),
        )],
        explanation: Some(format!(
            "`{name}` carries {written}, and a resume manifest may hold a \
             restricted value only when the region it ships with carries the \
             same restriction. `cache private` says this is not globally \
             shareable; it does not say WHICH session, user or organization it \
             is shareable within — and those are different destinations that \
             admit different values. Guessing one would let a user-partitioned \
             document accept a session value, and the reverse, with nothing \
             said."
        )),
        repairs: vec![Repair {
            description: format!(
                "declare the principal — `session {}`, `user {}` — so the \
                 manifest's destination is stated rather than inferred",
                decl.name, decl.name
            ),
            replacement: None,
        }],
    }
}

fn private_value(decl: &Decl, name: &str, r: &Restriction, span: Span, at: &Span) -> Diagnostic {
    let written = match r {
        Restriction::Session(s) => format!("Session<{s}>"),
        Restriction::User(u) => format!("User<{u}>"),
        Restriction::Organization(o) => format!("Organization<{o}>"),
        Restriction::Secret(c) => format!("Secret<{c}>"),
        Restriction::Device => "Device".to_string(),
        Restriction::Argument(_) => r.to_string(),
    };
    Diagnostic {
        code: codes::PRIVATE_IN_RESUME_MANIFEST.id,
        invariant: codes::PRIVATE_IN_RESUME_MANIFEST.invariant,
        reason: "resumable_handler_captures_a_private_value",
        detector: Detector::PatternMatrix,
        severity: Severity::Error,
        message: format!(
            "resume manifest for `{}` would contain a `{written}` value",
            decl.name
        ),
        primary_span: span,
        related: vec![Related::new(
            at.clone(),
            format!("`{}` declares the handler", decl.name),
        )],
        explanation: Some(format!(
            "The resume manifest is served with the public shell and may contain only \
             `Public` values. `{name}` is `{written}`, and anything in the manifest \
             inherits the document's cacheability — so this is not a question of who \
             reads the page, it is a question of what a cache is allowed to keep."
        )),
        repairs: vec![Repair {
            description: format!(
                "capture an identifier and re-read `{name}` on the server when the \
                 handler runs"
            ),
            replacement: None,
        }],
    }
}

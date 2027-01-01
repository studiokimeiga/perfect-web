//! **The name a page holds each of its values under** (ADR-0486).
//!
//! A page's document holds what its queries answer, and its signals, by name: the plan, the
//! template, a handler's captures and the browser all say `shop`. Nothing in the language keeps
//! two of them from being spelled alike, or from being spelled like the page's parameter, the
//! signal a view in it reads, or a predicate it asks:
//!
//! ```text
//! signal shop: String = "none"
//! let shop = query ShopOf("one")
//! view { <p>{shop}</p> }
//! ```
//!
//! Until 2027-01-01 that page showed the signal. So each value is held under a name of its own.
//! It is the name written, as long as nothing else of the page is held under that one, and
//! otherwise one no source can write, as a view's signal (ADR-0144) and a layout's query
//! (ADR-0303) are: `shop~own2`.

use std::collections::{BTreeMap, BTreeSet};

use crate::diagnostics::{Detector, Diagnostic, Related, Repair, Severity};
use crate::hir::{Body, Decl, DeclKind, Expr, ExprId, Hir, NodeId, Pattern};
use crate::lexical::{Binder, Lexical};

/// What one body holds, and what its view means by each name.
#[derive(Debug, Clone, Default)]
pub(crate) struct Names {
    /// By the `let` of a query's answer or a signal, or the `provide`.
    held: BTreeMap<ExprId, String>,
    /// Each name it gives something, from the statement at which place: its parameters before the
    /// first. What one is given to, its markup reads from there on, until the next.
    given: Vec<(usize, String, Read)>,
    /// The place of the statement that each piece of its markup is in.
    stands: BTreeMap<NodeId, usize>,
    /// Each name something is held under.
    taken: BTreeSet<String>,
}

/// `let shop = query ShopOf(slug)`.
pub(crate) fn is_a_query(body: &Body, init: ExprId) -> bool {
    matches!(body.expr(init), Expr::Keyword { keyword, .. } if keyword == "query")
}

/// What markup reads a name as.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Read {
    /// The `let` that gives it something, or none for a parameter.
    pub at: Option<ExprId>,
    pub is_a_signal: bool,
}

impl Names {
    pub(crate) fn of(decl: &Decl, body: &Body) -> Names {
        let params: BTreeSet<String> = decl.params.iter().map(|p| p.name.clone()).collect();
        let a_parameter = Read {
            at: None,
            is_a_signal: false,
        };
        // Its own statements: what a handler's body or a function value's declares is its own.
        let statements: Vec<ExprId> = match body.expr(body.root) {
            Expr::Block { stmts } => stmts.clone(),
            _ => vec![body.root],
        };
        let place = |at: ExprId| statements.iter().position(|s| *s == at).map(|i| i + 1);
        let mut names = Names {
            given: (params.iter().map(|p| (0, p.clone(), a_parameter))).collect(),
            stands: (statements.iter().enumerate())
                .flat_map(|(i, s)| roots_in(body, *s).map(move |r| (r, i + 1)))
                .collect(),
            ..Names::default()
        };
        for id in body.walk() {
            let Expr::Let {
                pat: Some(pat),
                init: Some(init),
                ..
            } = body.expr(id)
            else {
                continue;
            };
            let Pattern::Bind { name, .. } = body.pat(*pat) else {
                continue;
            };
            // Under no parameter's name either: a host looks for what it asks a query and a stream
            // with among the page's parameters, and `<stream query={Orders(who)}>` after
            // `let who = query Me(..)` is asked with the answer.
            let is_a_signal = body.signals.contains(&id);
            if is_a_signal || is_a_query(body, *init) {
                names.hold(id, name, |n| params.contains(n));
            }
            // What is computed nothing holds, and a page's markup reads none of it yet (PW5058).
            if let Some(place) = place(id) {
                let read = Read {
                    at: Some(id),
                    is_a_signal,
                };
                names.given.push((place, name.clone(), read));
            }
        }
        for id in &body.provides {
            let Expr::Binary { lhs, .. } = body.expr(*id) else {
                continue;
            };
            let Expr::Name(name) = body.expr(*lhs) else {
                continue;
            };
            let own: BTreeSet<String> = (names.given.iter()).map(|(_, n, _)| n.clone()).collect();
            names.hold(*id, name, |n| own.contains(n));
        }
        names
    }

    fn hold(&mut self, at: ExprId, name: &str, beside: impl Fn(&str) -> bool) {
        let held = free(name, "own", |n| self.taken.contains(n) || beside(n));
        self.taken.insert(held.clone());
        self.held.insert(at, held);
    }

    /// The name the page holds what `at` declares under.
    pub(crate) fn held(&self, at: ExprId, written: &str) -> String {
        self.held
            .get(&at)
            .cloned()
            .unwrap_or_else(|| written.to_string())
    }

    /// Each signal that the body declares, by its `let`.
    pub(crate) fn signals(&self) -> impl Iterator<Item = (&str, ExprId)> + '_ {
        (self.given.iter())
            .filter(|(.., read)| read.is_a_signal)
            .filter_map(|(_, name, read)| Some((name.as_str(), read.at?)))
    }

    /// The name the page holds the signal under that `binder` is.
    pub(crate) fn by(&self, binder: Option<Binder>, body: &Body) -> Option<String> {
        let Some(Binder::Pattern(p)) = binder else {
            return None;
        };
        (self.held.iter())
            .find(|(at, _)| matches!(body.expr(**at), Expr::Let { pat: Some(q), .. } if *q == p))
            .map(|(_, held)| held.clone())
    }

    /// The name a value that the page holds for the views in it is held under: a signal the
    /// device keeps, declared `name`.
    pub(crate) fn beside(&self, name: &str, others: &BTreeSet<String>) -> String {
        free(name, "kept", |n| {
            self.gives(n) || self.taken.contains(n) || others.contains(n)
        })
    }

    /// Does the body give `name` something itself?
    fn gives(&self, name: &str) -> bool {
        self.given.iter().any(|(_, n, _)| n == name)
    }

    /// The place among the body's statements that `root`, of its markup, is at.
    pub(crate) fn place(&self, root: NodeId) -> usize {
        self.stands.get(&root).copied().unwrap_or(usize::MAX)
    }

    /// Each place that the body has markup at.
    pub(crate) fn places(&self) -> BTreeSet<usize> {
        self.stands.values().copied().collect()
    }

    /// What markup at `place` reads each name as that the body gave something before it. Of any
    /// other name it reads its module's.
    pub(crate) fn read_from(&self, place: usize) -> BTreeMap<&str, Read> {
        (self.given.iter())
            .filter(|(at, ..)| *at < place)
            .map(|(_, name, read)| (name.as_str(), *read))
            .collect()
    }
}

/// Each piece of markup in the statement `s`.
fn roots_in(body: &Body, s: ExprId) -> impl Iterator<Item = NodeId> + '_ {
    let roots = |e| match body.expr(e) {
        Expr::Template { roots, .. } => roots.as_slice(),
        _ => &[],
    };
    body.walk_from(s)
        .into_iter()
        .flat_map(move |e| roots(e).iter().copied())
}

/// `name`, or the first `name~of2`, `name~of3` that is not taken. `~` is in no identifier, and
/// no other name the compiler makes is a word and a number.
fn free(name: &str, of: &str, taken: impl Fn(&str) -> bool) -> String {
    std::iter::once(name.to_string())
        .chain((2..).map(|n| format!("{name}~{of}{n}")))
        .find(|n| !taken(n))
        .unwrap_or_default()
}

/// **A page's view reads no value that the page computes with a `let`** (PW5058).
///
/// `let tada = "{shop}!"` in a page is computed by nothing: a host runs the page's queries, and
/// each value its markup computes in place from one of them (ADR-0226). Until 2027-01-01 a page
/// whose view read `tada` checked, built, and answered 404 to every request, unless it was read
/// as a text alone, which was refused without a place. And one whose `let` had the name of a
/// parameter, a query or a signal of the page showed that one instead.
///
/// A function value is not told here: no handler captures one (PW5008), and a value that the
/// markup computes with one is refused for what it reads.
///
/// **This is the build's to tell**, as what the other backends refuse is (`program.rs`): such a page
/// means something, and every rule of the language is asked of it first. Only the value's way to the
/// view is not built.
pub(crate) fn unheld(hirs: &[&Hir]) -> Vec<(usize, Diagnostic)> {
    let of = |(at, hir): (usize, &&Hir)| {
        let mut out = Vec::new();
        computed_for_a_view(hir, &mut out);
        out.into_iter().map(move |d| (at, d))
    };
    hirs.iter().enumerate().flat_map(of).collect()
}

fn computed_for_a_view(hir: &Hir, out: &mut Vec<Diagnostic>) {
    for (id, decl) in hir.all_decls() {
        if !matches!(decl.kind, DeclKind::Page | DeclKind::Layout) {
            continue;
        }
        let Some(body) = decl.body.map(|b| hir.body(b)) else {
            continue;
        };
        let Expr::Block { stmts } = body.expr(body.root) else {
            continue;
        };
        let lexical = Lexical::build_in(hir, id).unwrap_or_default();
        let computed: BTreeMap<Binder, ExprId> = (stmts.iter())
            .filter(|s| !body.signals.contains(s))
            .filter_map(|s| match body.expr(*s) {
                Expr::Let {
                    pat: Some(p),
                    init: Some(init),
                    ..
                } => (!is_a_query(body, *init)).then_some((Binder::Pattern(*p), *s)),
                // A `use`, or a statement that binds nothing, which no name means.
                _ => Some((Binder::Use(*s), *s)),
            })
            .collect();
        if computed.is_empty() {
            continue;
        }
        let mut told = BTreeSet::new();
        for root in body.walk() {
            if !matches!(body.expr(root), Expr::Template { .. }) {
                continue;
            }
            for e in body.walk_from(root) {
                let Expr::Name(name) = body.expr(e) else {
                    continue;
                };
                let Some(declared) = lexical.binder(e).and_then(|b| computed.get(&b)) else {
                    continue;
                };
                if told.insert(e) {
                    out.push(computed_in_a_let(body, e, name, decl, *declared));
                }
            }
        }
    }
}

fn computed_in_a_let(
    body: &Body,
    at: ExprId,
    name: &str,
    decl: &Decl,
    declared: ExprId,
) -> Diagnostic {
    let code = crate::codes::COMPUTED_IN_A_LET;
    let what = match decl.kind {
        DeclKind::Layout => "layout",
        _ => "page",
    };
    let (by, a_function) = match body.expr(declared) {
        Expr::Let { init, .. } => (
            "let",
            init.is_some_and(|i| matches!(body.expr(i), Expr::Lambda { .. })),
        ),
        _ => ("use", false),
    };
    let instead = match a_function {
        true => format!("declare `{name}` as a function of the module, `fn {name}(..)`"),
        false => format!(
            "write what `{name}` is where the view reads it, or compute it in a `query` and read \
             what that answers, `let {name} = query ..`"
        ),
    };
    Diagnostic {
        code: code.id,
        invariant: code.invariant,
        reason: "computed_in_a_let",
        detector: Detector::DeclarationRule,
        severity: Severity::Error,
        message: format!(
            "the view of `{}` reads `{name}`, which the {what} computes with a `{by}`",
            decl.name
        ),
        primary_span: body.expr_span(at),
        related: vec![Related::new(
            body.expr_span(declared),
            format!("`{name}` is computed here"),
        )],
        explanation: Some(format!(
            "A {what}'s view reads what the {what} is given, what its queries answer, and its \
             signals, and it computes a value from one of those where it shows it, \
             `{{String.trim(shop.name)}}`. What a `{by}` of the {what} computes is held by no one: \
             the host would have no value to put here (ADR-0486)."
        )),
        repairs: vec![Repair {
            description: instead,
            replacement: None,
        }],
    }
}

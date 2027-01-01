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
use crate::hir::{Body, Decl, DeclKind, Expr, ExprId, Hir, Pattern};
use crate::lexical::{Binder, Lexical};

/// What one body holds, and what its view means by each name.
#[derive(Debug, Clone, Default)]
pub(crate) struct Names {
    /// By the `let` of a query's answer or a signal, or the `provide`.
    held: BTreeMap<ExprId, String>,
    /// What the body's own view reads each name it gives something as: the last it gives it to.
    in_view: BTreeMap<String, Read>,
    /// Each name something is held under.
    taken: BTreeSet<String>,
}

/// `let shop = query ShopOf(slug)`.
pub(crate) fn is_a_query(body: &Body, init: ExprId) -> bool {
    matches!(body.expr(init), Expr::Keyword { keyword, .. } if keyword == "query")
}

/// What a view reads a name as.
#[derive(Debug, Clone)]
struct Read {
    held: String,
    is_a_signal: bool,
}

impl Names {
    pub(crate) fn of(decl: &Decl, body: &Body) -> Names {
        let params: BTreeSet<String> = decl.params.iter().map(|p| p.name.clone()).collect();
        let itself = |name: &String| Read {
            held: name.clone(),
            is_a_signal: false,
        };
        let mut names = Names {
            in_view: params.iter().map(|p| (p.clone(), itself(p))).collect(),
            ..Names::default()
        };
        // Its own statements: what a handler's body or a function value's declares is its own.
        let statements: BTreeSet<ExprId> = match body.expr(body.root) {
            Expr::Block { stmts } => stmts.iter().copied().collect(),
            _ => BTreeSet::new(),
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
            // What a query is asked with is found among the page's parameters first, so its
            // answer may share the name of the one it takes the place of.
            let is_a_signal = body.signals.contains(&id);
            let held = if is_a_query(body, *init) {
                names.hold(id, name, |_| false)
            } else if is_a_signal {
                names.hold(id, name, |n| params.contains(n))
            } else if statements.contains(&id) {
                // Computed, which nothing holds and a page's view reads none of yet (PW5058).
                name.clone()
            } else {
                continue;
            };
            names
                .in_view
                .insert(name.clone(), Read { held, is_a_signal });
        }
        for id in &body.provides {
            let Expr::Binary { lhs, .. } = body.expr(*id) else {
                continue;
            };
            let Expr::Name(name) = body.expr(*lhs) else {
                continue;
            };
            let own: BTreeSet<String> = names.in_view.keys().cloned().collect();
            names.hold(*id, name, |n| own.contains(n));
        }
        names
    }

    fn hold(&mut self, at: ExprId, name: &str, beside: impl Fn(&str) -> bool) -> String {
        let held = free(name, "own", |n| self.taken.contains(n) || beside(n));
        self.taken.insert(held.clone());
        self.held.insert(at, held.clone());
        held
    }

    /// The name the page holds what `at` declares under.
    pub(crate) fn held(&self, at: ExprId, written: &str) -> String {
        self.held
            .get(&at)
            .cloned()
            .unwrap_or_else(|| written.to_string())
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

    /// Does the body give `name` something itself, so that its view reads nothing of its
    /// module's under it?
    pub(crate) fn gives(&self, name: &str) -> bool {
        self.in_view.contains_key(name)
    }

    /// Is `name` a signal where the body's own view reads it, its own or a module's?
    pub(crate) fn is_a_signal(&self, name: &str) -> bool {
        self.in_view.get(name).is_none_or(|r| r.is_a_signal)
    }

    /// What the body's own view reads each name that the body gives something as.
    pub(crate) fn in_view(&self) -> impl Iterator<Item = (&String, &String)> {
        self.in_view.iter().map(|(n, r)| (n, &r.held))
    }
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
        let computed: BTreeMap<Binder, ExprId> = stmts
            .iter()
            .filter(|s| !body.signals.contains(s))
            .filter_map(|s| match body.expr(*s) {
                Expr::Let {
                    pat: Some(p),
                    init: Some(init),
                    ..
                } if !is_a_query(body, *init)
                    && !matches!(body.expr(*init), Expr::Lambda { .. }) =>
                {
                    Some((Binder::Pattern(*p), *s))
                }
                _ => None,
            })
            .collect();
        if computed.is_empty() {
            continue;
        }
        let lexical = Lexical::build_in(hir, id).unwrap_or_default();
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
    Diagnostic {
        code: code.id,
        invariant: code.invariant,
        reason: "computed_in_a_let",
        detector: Detector::DeclarationRule,
        severity: Severity::Error,
        message: format!(
            "the view of `{}` reads `{name}`, which the {what} computes with a `let`",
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
             `{{String.trim(shop.name)}}`. What a `let` of the {what} computes is held by no one: \
             the host would have no value to put here (ADR-0486)."
        )),
        repairs: vec![Repair {
            description: format!(
                "write what `{name}` is where the view reads it, or compute it in a `query` and \
                 read what that answers, `let {name} = query ..`"
            ),
            replacement: None,
        }],
    }
}

//! **What is declared inside a declaration is seen inside it alone** (ADR-0066).
//!
//! A module's names are kept flat, so each of them is one declaration's (PW0024). Until
//! 2027-01-01 one written inside `k` was seen in the whole of its module, and by any other that
//! imported it. So a function that `f` imported was not the one that it called, where another
//! function of the file had declared its own of that name inside itself.

use std::collections::BTreeSet;

use crate::diagnostics::{Detector, Diagnostic, Related, Repair, Severity};
use crate::hir::{DeclId, Expr, ExprId, Hir, Span};
use crate::resolve::{DefId, Namespace, Resolution, Workspace};

/// Each use in `unit` of a function or a resource that another declaration has inside it.
pub(crate) fn named_from_outside(ws: &Workspace, hirs: &[&Hir], unit: usize) -> Vec<Diagnostic> {
    let Some(module) = ws.module_of(unit).filter(|m| !m.inside.is_empty()) else {
        return Vec::new();
    };
    let hir = hirs[unit];
    let mut out = Vec::new();
    for (id, _) in hir.all_decls() {
        let within: Vec<DefId> = std::iter::successors(Some(DefId { unit, decl: id.0 }), |d| {
            module.inside.get(d).copied()
        })
        .collect();
        for (name, at) in terms_named(hir, id) {
            let Resolution::Local(def) = ws.resolve_in(unit, Namespace::Term, name) else {
                continue;
            };
            let Some(around) = module.inside.get(&def) else {
                continue;
            };
            // By its name: two of one name, each inside its own, are told where the second is
            // declared (PW0024).
            let its_own = within.iter().any(|d| {
                let mut inner = hir.decl(DeclId(d.decl)).children.iter();
                inner.any(|c| hir.decl(*c).name == name)
            });
            if !its_own {
                out.push(named_outside(hir, name, at, (def, *around)));
            }
        }
    }
    out
}

/// Every term that the declaration names alone: `g` in `g(1)` and in `List.map(xs, g)`.
fn terms_named(hir: &Hir, id: DeclId) -> Vec<(&str, Span)> {
    let Some(body) = hir.decl(id).terms_body().map(|b| hir.body(b)) else {
        return Vec::new();
    };
    // `Shape` in `Shape.Circle` is a type or a module.
    let qualifies: BTreeSet<ExprId> = body
        .exprs()
        .filter_map(|(_, x, _)| match x {
            Expr::Field { base, .. } => Some(*base),
            _ => None,
        })
        .collect();
    let named = body.exprs().filter_map(|(e, x, at)| match x {
        Expr::Name(n) if !body.is_local(e) && !qualifies.contains(&e) => Some((n.as_str(), at)),
        _ => None,
    });
    named.map(|(n, at)| (n, at.clone())).collect()
}

/// PW0021, at `at`, which names `def` from outside the declaration `around` it.
fn named_outside(hir: &Hir, name: &str, at: Span, (def, around): (DefId, DefId)) -> Diagnostic {
    let around = &hir.decl(DeclId(around.decl)).name;
    Diagnostic {
        code: crate::codes::UNRESOLVED_NAME.id,
        invariant: crate::codes::UNRESOLVED_NAME.invariant,
        reason: "declared_inside_another",
        detector: Detector::DeclarationRule,
        severity: Severity::Error,
        message: format!("`{name}` is declared inside `{around}`, and nothing outside it names it"),
        primary_span: at,
        related: vec![Related::new(
            hir.decl_span(DeclId(def.decl)),
            format!("`{name}` is declared here, inside `{around}`"),
        )],
        explanation: Some(format!(
            "A declaration inside another sees the names around it, and is seen there alone \
             (ADR-0066). A file's names are each one declaration's, so what this file imports \
             as `{name}` cannot be named beside it either."
        )),
        repairs: vec![Repair {
            description: format!(
                "declare `{name}` outside `{around}`, or give it a name that nothing else here \
                 uses"
            ),
            replacement: None,
        }],
    }
}

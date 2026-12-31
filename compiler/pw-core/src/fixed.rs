//! **A value the source fixes** (ADR-0482): text, a whole number, `true` or `false`,
//! written where a template reads a value or given to a view as a prop.
//!
//! It is the same on every request, so the template holds it as itself. A text hole is
//! its text, an attribute is written or left out, and an `{#if}` is the branch it
//! chooses. Nothing reads it when the page runs.

use std::collections::{BTreeMap, BTreeSet};

use crate::hir::{AttrValue, Body, DeclId, DeclKind, Expr, ExprId, Hir, Literal, Node, UnOp};
use crate::lexical::{Binder, Lexical};
use crate::resolve::{DefId, Namespace, Resolution, Workspace};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Fixed {
    Text(String),
    Int(i64),
    Bool(bool),
}

impl Fixed {
    /// The value `e` is, as it is written. A name is one where it is `true` or `false`.
    pub(crate) fn written(body: &Body, e: ExprId) -> Option<Fixed> {
        match body.expr(e) {
            Expr::Literal(l @ Literal::Str(_)) => l.string_value().map(Fixed::Text),
            Expr::Literal(Literal::Int(n)) => whole(n).map(Fixed::Int),
            Expr::Unary {
                op: UnOp::Neg,
                operand,
            } => match body.expr(*operand) {
                Expr::Literal(Literal::Int(n)) => whole(&format!("-{n}")).map(Fixed::Int),
                _ => None,
            },
            Expr::Name(n) if n == "true" => Some(Fixed::Bool(true)),
            Expr::Name(n) if n == "false" => Some(Fixed::Bool(false)),
            _ => None,
        }
    }

    /// The value an attribute gives a prop: `label="Add"` is its text, and `wide` alone is
    /// `true`, as an element's own attributes are written.
    pub(crate) fn of_attribute(body: &Body, value: &AttrValue) -> Option<Fixed> {
        match value {
            AttrValue::None => Some(Fixed::Bool(true)),
            AttrValue::Static(_) => {
                let text = value.text()?;
                (!text.contains('{')).then(|| Fixed::Text(text.to_string()))
            }
            AttrValue::Expr(e) => Fixed::written(body, *e),
        }
    }

    /// As the renderer writes a value of its type.
    pub(crate) fn text(&self) -> String {
        match self {
            Fixed::Text(s) => s.clone(),
            Fixed::Int(n) => n.to_string(),
            Fixed::Bool(b) => b.to_string(),
        }
    }

    /// As an `{#if}` reads it (ADR-0071): text is tested for being there.
    pub(crate) fn truth(&self) -> bool {
        match self {
            Fixed::Text(s) => !s.is_empty(),
            // A number has no truth, and is no condition (PW0609).
            Fixed::Int(_) => true,
            Fixed::Bool(b) => *b,
        }
    }

    /// As the backend makes it, with its type.
    pub(crate) fn constant(&self) -> (crate::backend::ir::Const, crate::backend::ir::Type) {
        use crate::backend::ir::{Const, Type};
        match self {
            Fixed::Text(s) => (Const::Str(s.clone()), Type::Str),
            Fixed::Int(n) => (Const::Int(*n), Type::Int),
            Fixed::Bool(b) => (Const::Bool(*b), Type::Bool),
        }
    }

    /// As a document carries it to a handler that captures it.
    pub(crate) fn json(&self) -> serde_json::Value {
        match self {
            Fixed::Text(s) => s.clone().into(),
            Fixed::Int(n) => (*n).into(),
            Fixed::Bool(b) => (*b).into(),
        }
    }
}

/// Whether `e` is a whole number that a browser does not hold exactly, as written.
pub(crate) fn is_past_whole(body: &Body, e: ExprId) -> bool {
    let e = match body.expr(e) {
        Expr::Unary {
            op: UnOp::Neg,
            operand,
        } => *operand,
        _ => e,
    };
    matches!(body.expr(e), Expr::Literal(Literal::Int(n)) if whole(n).is_none())
}

/// A whole number a browser holds exactly (ADR-0033).
fn whole(digits: &str) -> Option<i64> {
    let n: i64 = digits.replace('_', "").parse().ok()?;
    (n.unsigned_abs() <= 1 << 53).then_some(n)
}

/// **The parameters no fixed value can be given for yet**, by view, each with why: the
/// markup computes with it, or gives it to a view that does.
pub(crate) type Refused = BTreeMap<DefId, BTreeMap<String, String>>;

/// [`Refused`], over the whole program: a view's own markup, then each view it gives a
/// parameter to, until nothing changes.
pub(crate) fn refused(hirs: &[&Hir], ws: &Workspace) -> Refused {
    let mut out = Refused::new();
    // Each parameter given on: the view and its parameter, and the view and prop it is.
    let mut given: Vec<((DefId, String), (DefId, String))> = Vec::new();
    for (unit, hir) in hirs.iter().enumerate() {
        for (id, decl) in hir.all_decls() {
            if decl.kind != DeclKind::View || decl.params.is_empty() {
                continue;
            }
            let def = DefId { unit, decl: id.0 };
            for (param, use_) in uses(hir, id, unit, ws) {
                match use_ {
                    Use::Computed(why) => {
                        out.entry(def).or_default().entry(param).or_insert(why);
                    }
                    Use::Given(view, prop) => given.push(((def, param), (view, prop))),
                }
            }
        }
    }
    loop {
        let before: usize = out.values().map(BTreeMap::len).sum();
        for ((def, param), (view, prop)) in &given {
            let Some(why) = out.get(view).and_then(|p| p.get(prop)).cloned() else {
                continue;
            };
            out.entry(*def)
                .or_default()
                .entry(param.clone())
                .or_insert(why);
        }
        if out.values().map(BTreeMap::len).sum::<usize>() == before {
            return out;
        }
    }
}

/// What a view's markup does with a parameter, other than to write it.
enum Use {
    Computed(String),
    Given(DefId, String),
}

fn uses(hir: &Hir, id: DeclId, unit: usize, ws: &Workspace) -> Vec<(String, Use)> {
    let decl = hir.decl(id);
    let (Some(body), Some(lexical)) = (decl.body.map(|b| hir.body(b)), Lexical::build_in(hir, id))
    else {
        return Vec::new();
    };
    let mut out = Vec::new();
    // The parameters an expression reads, but where it is one's name and no more.
    let param = |e: ExprId| match lexical.binder(e)? {
        Binder::Param(i) => decl.params.get(i).map(|p| p.name.clone()),
        _ => None,
    };
    let mut read = |e: ExprId, whole: bool, why: &str| {
        if whole && matches!(body.expr(e), Expr::Name(_)) {
            return;
        }
        let names: BTreeSet<String> = body.walk_from(e).into_iter().filter_map(param).collect();
        for name in names {
            out.push((name, Use::Computed(why.to_string())));
        }
    };
    let mut roots = Vec::new();
    for e in body.walk() {
        if let Expr::Template { roots: r, .. } = body.expr(e) {
            roots.extend(r.iter().copied());
        }
    }
    const COMPUTES: &str = "computes with it";
    let mut nested = Vec::new();
    for n in body.walk_markup(&roots) {
        match body.node(n) {
            Node::Text(_) => {}
            Node::Interpolation(e) => read(*e, true, COMPUTES),
            Node::Branch { condition, .. } => {
                if let Some(c) = condition {
                    read(*c, true, COMPUTES);
                }
            }
            Node::Block { each, subject, .. } => {
                if let Some(each) = each {
                    read(each.list, false, COMPUTES);
                }
                if let Some(s) = subject {
                    read(*s, true, COMPUTES);
                }
            }
            Node::Element { tag, attrs, .. } => {
                let view = match ws.resolve_in(unit, Namespace::Ui, tag) {
                    Resolution::Local(d) | Resolution::Imported { def: d, .. }
                        if tag.starts_with(|c: char| c.is_ascii_uppercase()) =>
                    {
                        Some(d)
                    }
                    _ => None,
                };
                for a in attrs.iter().filter(|a| a.event().is_none()) {
                    let AttrValue::Expr(e) = &a.value else {
                        continue;
                    };
                    match (view, body.expr(*e)) {
                        (Some(view), Expr::Name(_)) => nested.push((*e, view, a.name.clone())),
                        (None, Expr::Interpolated { parts, .. }) => {
                            for p in parts {
                                read(*p, true, COMPUTES);
                            }
                        }
                        _ if tag == "stream" => read(*e, false, "asks a query with it"),
                        _ => read(*e, true, COMPUTES),
                    }
                }
            }
        }
    }
    for (e, view, prop) in nested {
        if let Some(name) = param(e) {
            out.push((name, Use::Given(view, prop)));
        }
    }
    out
}

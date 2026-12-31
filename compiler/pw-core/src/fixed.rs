//! **A value the source fixes** (ADR-0482): text, a whole number, `true` or `false`,
//! written where a template reads a value or given to a view as a prop.
//!
//! It is the same on every request, so the template holds it as itself. A text hole is
//! its text, an attribute is written or left out, and an `{#if}` is the branch it
//! chooses. Nothing reads it when the page runs.

use std::collections::{BTreeMap, BTreeSet};

use crate::hir::{
    Attr, AttrValue, Body, BodyId, DeclId, DeclKind, Expr, ExprId, Hir, Literal, Node, NodeId, UnOp,
};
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

/// A view and a parameter of it.
type Prop = (DefId, String);

/// **What each view's markup does with a parameter**, over the whole program: its own
/// markup, and each view it gives the parameter on to.
#[derive(Default)]
pub(crate) struct Props {
    /// Those no fixed value can be given for yet, each with why: the markup computes with
    /// it, or gives it to a view that does or that contains itself.
    refused: BTreeMap<Prop, String>,
    /// The address attributes that are one, and no more: each by its element, in the view
    /// that writes it.
    addresses: BTreeMap<Prop, BTreeSet<(DefId, NodeId, String)>>,
}

impl Props {
    /// Why `prop` of `view` is given no fixed value yet.
    pub(crate) fn refused(&self, view: DefId, prop: &str) -> Option<&str> {
        let why = self.refused.get(&(view, prop.to_string()));
        why.map(String::as_str)
    }
}

pub(crate) fn props(hirs: &[&Hir], ws: &Workspace) -> Props {
    let mut out = Props::default();
    // Each parameter given on: the view and its parameter, and the view and prop it is.
    let mut given: Vec<(Prop, Prop)> = Vec::new();
    for (unit, hir) in hirs.iter().enumerate() {
        for (id, decl) in hir.all_decls() {
            if decl.kind != DeclKind::View || decl.params.is_empty() {
                continue;
            }
            let def = DefId { unit, decl: id.0 };
            for (param, use_) in uses(hir, id, unit, ws) {
                match use_ {
                    Use::Computed(why) => {
                        out.refused.entry((def, param)).or_insert(why);
                    }
                    Use::Address(n, name) => {
                        let written = out.addresses.entry((def, param)).or_default();
                        written.insert((def, n, name));
                    }
                    Use::Given(view, prop) => {
                        let named = crate::resolve::declaration(hirs, view).map(|d| &d.name);
                        if let Some(named) = named
                            && crate::template_ir::contains_itself(ws, hirs, view)
                        {
                            let why = format!("gives it to `<{named}>`, which contains itself");
                            out.refused.entry((def, param.clone())).or_insert(why);
                        }
                        given.push(((def, param), (view, prop)));
                    }
                }
            }
        }
    }
    loop {
        let size = |p: &Props| {
            (
                p.refused.len(),
                p.addresses.values().map(BTreeSet::len).sum(),
            )
        };
        let before: (usize, usize) = size(&out);
        for (from, to) in &given {
            if let Some(why) = out.refused.get(to).cloned() {
                out.refused.entry(from.clone()).or_insert(why);
            }
            if let Some(written) = out.addresses.get(to).cloned() {
                let own = out.addresses.entry(from.clone()).or_default();
                own.extend(written);
            }
        }
        if size(&out) == before {
            return out;
        }
    }
}

/// The view a capitalised tag names, from the file it is written in.
fn view_named(ws: &Workspace, unit: usize, tag: &str) -> Option<DefId> {
    if !tag.starts_with(|c: char| c.is_ascii_uppercase()) {
        return None;
    }
    match ws.resolve_in(unit, Namespace::Ui, tag) {
        Resolution::Local(d) | Resolution::Imported { def: d, .. } => Some(d),
        _ => None,
    }
}

/// **The addresses a file's declarations give the views they use**, each as the element
/// the view writes it in, with the address as its text and the span it is given at. Each
/// rule on an address reads a program, and this is the program with it written
/// (ADR-0482).
pub(crate) fn addresses_given(
    hirs: &[&Hir],
    ws: &Workspace,
    unit: usize,
    props: &dyn std::ops::Deref<Target = Props>,
) -> Hir {
    let hir = hirs[unit];
    let mut out = Hir::default();
    for (id, decl) in hir.all_decls() {
        let Some(body) = decl.body.map(|b| hir.body(b)) else {
            continue;
        };
        let owner = DeclId(out.decls.len() as u32);
        let mut written = Body::empty(owner);
        let mut roots = Vec::new();
        for n in body.walk_markup(&markup(body)) {
            let Node::Element { tag, attrs, .. } = body.node(n) else {
                continue;
            };
            let Some(view) = view_named(ws, unit, tag) else {
                continue;
            };
            for a in attrs {
                let Some(Fixed::Text(text)) = Fixed::of_attribute(body, &a.value) else {
                    continue;
                };
                let value = format!("\"{text}\"");
                let to = props.addresses.get(&(view, a.name.clone()));
                for (at, element, name) in to.into_iter().flatten() {
                    let within = hirs[at.unit];
                    let within = within.decl(DeclId(at.decl)).body.map(|b| within.body(b));
                    let element = within.and_then(|b| with_address(b, *element, name, &value, a));
                    if let Some((element, children)) = element {
                        let mut place = |n| NodeId(written.nodes.alloc(n, a.span.clone()));
                        let children = children.into_iter().map(&mut place).collect();
                        roots.push(place(match element {
                            Node::Element { tag, attrs, .. } => Node::Element {
                                tag,
                                attrs,
                                children,
                                self_closing: false,
                            },
                            other => other,
                        }));
                    }
                }
            }
        }
        if roots.is_empty() {
            continue;
        }
        let template = Expr::Template {
            parts: Vec::new(),
            roots,
        };
        written.root = ExprId(written.exprs.alloc(template, hir.decl_span(id)));
        let body = BodyId(out.bodies.alloc(written, hir.decl_span(id)));
        let mut decl = decl.clone();
        decl.body = Some(body);
        decl.children = Vec::new();
        out.decls.alloc(decl, hir.decl_span(id));
    }
    out
}

/// The element `n` of `body` with `name` given `value` at `given`, and its fields, which a
/// rule on a form's address reads. Of the other attributes, those such a rule reads.
fn with_address(
    body: &Body,
    n: NodeId,
    name: &str,
    value: &str,
    given: &Attr,
) -> Option<(Node, Vec<Node>)> {
    let Node::Element {
        tag,
        attrs,
        children,
        ..
    } = body.node(n)
    else {
        return None;
    };
    let read = |attrs: &[Attr], names: &[&str]| -> Vec<Attr> {
        let read = attrs.iter().filter(|a| names.contains(&a.name.as_str()));
        let span = || given.span.clone();
        read.map(|a| Attr {
            span: span(),
            ..a.clone()
        })
        .collect()
    };
    let element = |tag: &str, attrs| Node::Element {
        tag: tag.to_string(),
        attrs,
        children: Vec::new(),
        self_closing: false,
    };
    let fields = body.walk_markup(children).into_iter();
    let fields = fields.filter_map(|c| match body.node(c) {
        Node::Element { tag, attrs, .. } => Some(element(tag, read(attrs, &["type", "name"]))),
        _ => None,
    });
    let mut all = read(attrs, &["rel", "itemprop", "method", "enctype"]);
    all.push(Attr {
        name: name.to_string(),
        value: AttrValue::Static(value.to_string()),
        span: given.span.clone(),
    });
    Some((element(tag, all), fields.collect()))
}

/// The markup a body writes, by its roots.
fn markup(body: &Body) -> Vec<NodeId> {
    let mut roots = Vec::new();
    for e in body.walk() {
        if let Expr::Template { roots: r, .. } = body.expr(e) {
            roots.extend(r.iter().copied());
        }
    }
    roots
}

/// What a view's markup does with a parameter, other than to write it as text.
enum Use {
    Computed(String),
    /// An element's attribute that holds an address, and this is the whole of it.
    Address(NodeId, String),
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
    const COMPUTES: &str = "computes with it";
    let mut nested = Vec::new();
    for n in body.walk_markup(&markup(body)) {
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
                let view = view_named(ws, unit, tag);
                for a in attrs.iter().filter(|a| a.event().is_none()) {
                    let AttrValue::Expr(e) = &a.value else {
                        continue;
                    };
                    match (view, body.expr(*e)) {
                        (_, Expr::Name(_)) if view.is_some() || is_address(&a.name) => {
                            nested.push((*e, view.ok_or(n), a.name.clone()));
                        }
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
    for (e, to, given) in nested {
        if let Some(name) = param(e) {
            out.push((
                name,
                match to {
                    Ok(view) => Use::Given(view, given),
                    Err(element) => Use::Address(element, given),
                },
            ));
        }
    }
    out
}

/// Whether an attribute holds an address.
fn is_address(name: &str) -> bool {
    use crate::template_ir::Context;
    Context::of_attribute(name) == Context::Url
}

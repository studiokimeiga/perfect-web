//! **A value the source fixes** (ADR-0482): text, a whole number, `true` or `false`,
//! written where a template reads a value or given to a view as a prop.
//!
//! It is the same on every request, so the template holds it as itself. A text hole is
//! its text, an attribute is written or left out, and an `{#if}` is the branch it
//! chooses. Nothing reads it when the page runs.

use std::collections::{BTreeMap, BTreeSet};

use crate::hir::{
    Attr, AttrValue, Body, BodyId, DeclId, DeclKind, Expr, ExprId, Hir, Literal, Node, NodeId,
    Span, UnOp,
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
        let before = out.refused.len();
        for (from, to) in &given {
            if let Some(why) = out.refused.get(to).cloned() {
                out.refused.entry(from.clone()).or_insert(why);
            }
        }
        if out.refused.len() == before {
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

/// **The addresses a file's declarations write in braces and give the views they use**, each
/// as the element that holds it, with the address as its text and the span it is given at.
/// Each rule on an address reads a program, and this is the program with it written
/// (ADR-0482).
pub(crate) fn addresses_given(hirs: &[&Hir], ws: &Workspace, unit: usize) -> Addresses {
    let hir = hirs[unit];
    let uploads = crate::uploads::routes(hirs);
    let mut out = Addresses::default();
    for (id, _) in hir.all_decls() {
        let mut asked = Asked {
            hirs,
            ws,
            uploads: &uploads,
            within: Vec::new(),
            given: Written::new(),
            known: Written::new(),
        };
        asked.markup(DefId { unit, decl: id.0 }, None);
        asked.given.end(hir, id, &mut out.given);
        asked.known.end(hir, id, &mut out.known);
    }
    out
}

/// A file's [`addresses_given`], as programs.
#[derive(Default)]
pub(crate) struct Addresses {
    /// Each with all that its use gives.
    pub given: Hir,
    /// Each that its view writes, as the view alone knows it: what is told of one here is
    /// told in the view.
    pub known: Hir,
}

/// A value the source fixes, and where the file that is asked writes it: nowhere, for one
/// that a view it uses writes.
type Told = (Fixed, Option<Span>);

/// The markup of the declaration that is asked, or of a view it uses, with what each
/// parameter of that is given there.
struct Markup<'a> {
    body: &'a Body,
    lexical: Lexical,
    given: Option<BTreeMap<String, Told>>,
}

impl Markup<'_> {
    /// The value that the source fixes `e` to, `alone` in the file of its markup.
    fn as_known(&self, e: ExprId, at: &Span, alone: bool) -> Option<Fixed> {
        let (value, given) = self.fixed(e, at)?;
        (!alone || given.is_none()).then_some(value)
    }

    /// The value that the source fixes `e` to.
    fn fixed(&self, e: ExprId, at: &Span) -> Option<Told> {
        if let (Some(given), Expr::Name(n)) = (&self.given, self.body.expr(e))
            && let Some(Binder::Param(_)) = self.lexical.binder(e)
        {
            return given.get(n).cloned();
        }
        Some((Fixed::written(self.body, e)?, self.here(at)))
    }

    /// The value that the source fixes an attribute to.
    fn of(&self, a: &Attr) -> Option<Told> {
        match a.value {
            AttrValue::Expr(e) => self.fixed(e, &a.span),
            _ => Some((
                Fixed::of_attribute(self.body, &a.value)?,
                self.here(&a.span),
            )),
        }
    }

    /// Where the file that is asked gives what a view's form sends or how, to an address that
    /// the view writes: which of the two is wrong is known there alone.
    fn sent_as_given(&self, tag: &str, attrs: &[Attr], children: &[NodeId]) -> Option<Span> {
        if tag != "form" {
            return None;
        }
        let of = |attrs: &[Attr], names: &[&str]| {
            let mut read = attrs.iter().filter(|a| names.contains(&a.name.as_str()));
            read.find_map(|a| self.of(a)?.1)
        };
        let of_a_field = |n: NodeId| match self.body.node(n) {
            Node::Element { attrs, .. } => of(attrs, &OF_A_FIELD),
            _ => None,
        };
        let fields = self.body.walk_markup(children);
        of(attrs, &OF_AN_ADDRESS).or_else(|| fields.into_iter().find_map(of_a_field))
    }

    /// `at`, where this is markup of the file that is asked.
    fn here(&self, at: &Span) -> Option<Span> {
        self.given.is_none().then(|| at.clone())
    }
}

/// What a rule on an address reads beside it: of its own element, and of a form's fields.
const OF_AN_ADDRESS: [&str; 4] = ["rel", "itemprop", "method", "enctype"];
const OF_A_FIELD: [&str; 2] = ["type", "name"];

/// One declaration's addresses, as it gives them and as the views they are in know them.
struct Asked<'a> {
    hirs: &'a [&'a Hir],
    ws: &'a Workspace,
    /// The routes that uploads declare.
    uploads: &'a [String],
    /// The declaration, and each view inside it that is walked.
    within: Vec<DefId>,
    given: Written,
    known: Written,
}

impl<'a> Asked<'a> {
    /// Each address in the markup of `def`, a view's where it is `given` something.
    fn markup(&mut self, def: DefId, given: Option<BTreeMap<String, Told>>) {
        let hir: &'a Hir = self.hirs[def.unit];
        let id = DeclId(def.decl);
        let (Some(body), Some(lexical)) = (
            hir.decl(id).body.map(|b| hir.body(b)),
            Lexical::build_in(hir, id),
        ) else {
            return;
        };
        let inside = Markup {
            body,
            lexical,
            given,
        };
        self.within.push(def);
        for n in body.walk_markup(&markup(body)) {
            let Node::Element {
                tag,
                attrs,
                children,
                ..
            } = body.node(n)
            else {
                continue;
            };
            let Some(view) = view_named(self.ws, def.unit, tag) else {
                // One in quotes, in the file that is asked, was asked where it is.
                let unasked = |a: &&Attr| {
                    let in_quotes = matches!(a.value, AttrValue::Static(_));
                    is_address(&a.name) && !(in_quotes && inside.given.is_none())
                };
                for a in attrs.iter().filter(unasked) {
                    let Some((Fixed::Text(text), given)) = inside.of(a) else {
                        continue;
                    };
                    let is_the_views = given.is_none();
                    let by_use = || inside.sent_as_given(tag, attrs, children);
                    // A form that sends a file is told in its view, if any of it is given.
                    let is_told = tag == "form"
                        && crate::uploads::sends_a_file(body, attrs, children, self.uploads);
                    let Some(at) = given.or_else(by_use).filter(|_| !is_told) else {
                        continue;
                    };
                    let address = (a.name.as_str(), text.as_str(), &at);
                    self.given.element(&inside, n, address, false);
                    if is_the_views {
                        self.known.element(&inside, n, address, true);
                    }
                }
                continue;
            };
            let given: BTreeMap<String, Told> = (attrs.iter())
                .filter_map(|a| Some((a.name.clone(), inside.of(a)?)))
                .collect();
            // Only a text that the file asked gives is an address to ask it of.
            let is_one = |v: &Told| matches!(v, (Fixed::Text(_), Some(_)));
            if given.values().any(is_one) && !self.within.contains(&view) {
                self.markup(view, Some(given));
            }
        }
        self.within.pop();
    }
}

/// Elements that hold an address, in a body of their own.
struct Written {
    body: Body,
    roots: Vec<NodeId>,
}

impl Written {
    fn new() -> Written {
        Written {
            body: Body::empty(DeclId(0)),
            roots: Vec::new(),
        }
    }

    /// The body of `out`'s next declaration, which is `id` of `hir` but for it.
    fn end(mut self, hir: &Hir, id: DeclId, out: &mut Hir) {
        if self.roots.is_empty() {
            return;
        }
        let at = hir.decl_span(id);
        let template = Expr::Template {
            parts: Vec::new(),
            roots: self.roots,
        };
        self.body.owner = DeclId(out.decls.len() as u32);
        self.body.root = ExprId(self.body.exprs.alloc(template, at.clone()));
        let body = BodyId(out.bodies.alloc(self.body, at.clone()));
        let mut decl = hir.decl(id).clone();
        decl.body = Some(body);
        decl.children = Vec::new();
        out.decls.alloc(decl, at);
    }

    /// The element `n` with the address `text` as its `name`, given `at`; and its fields,
    /// which a rule on a form's address reads. Of the other attributes, those such a rule
    /// reads: `alone`, what its view says of them.
    fn element(&mut self, inside: &Markup, n: NodeId, address: (&str, &str, &Span), alone: bool) {
        let (name, text, at) = address;
        let Node::Element {
            tag,
            attrs,
            children,
            ..
        } = inside.body.node(n)
        else {
            return;
        };
        let mut fields = Vec::new();
        for c in inside.body.walk_markup(children) {
            if let Node::Element { tag, attrs, .. } = inside.body.node(c) {
                let read = self.read(inside, attrs, &OF_A_FIELD, (at, alone));
                fields.push(self.place(tag, read, Vec::new(), at));
            }
        }
        let mut all = self.read(inside, attrs, &OF_AN_ADDRESS, (at, alone));
        all.push(Attr {
            name: name.to_string(),
            value: AttrValue::Static(format!("\"{text}\"")),
            span: at.clone(),
        });
        let element = self.place(tag, all, fields, at);
        self.roots.push(element);
    }

    /// Those of `attrs` that `names` names, each as the text that the use gives it. One
    /// that only the page knows is a name there, as it is in the markup.
    fn read(
        &mut self,
        inside: &Markup,
        attrs: &[Attr],
        names: &[&str],
        (at, alone): (&Span, bool),
    ) -> Vec<Attr> {
        let mut out = Vec::new();
        for a in attrs.iter().filter(|a| names.contains(&a.name.as_str())) {
            let value = match a.value {
                AttrValue::Expr(e) => match inside.as_known(e, at, alone) {
                    Some(value) => AttrValue::Static(format!("\"{}\"", value.text())),
                    None => {
                        let unread = Expr::Name(a.name.clone());
                        AttrValue::Expr(ExprId(self.body.exprs.alloc(unread, at.clone())))
                    }
                },
                _ => a.value.clone(),
            };
            out.push(Attr {
                name: a.name.clone(),
                value,
                span: at.clone(),
            });
        }
        out
    }

    fn place(&mut self, tag: &str, attrs: Vec<Attr>, children: Vec<NodeId>, at: &Span) -> NodeId {
        let element = Node::Element {
            tag: tag.to_string(),
            attrs,
            children,
            self_closing: false,
        };
        NodeId(self.body.nodes.alloc(element, at.clone()))
    }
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

/// Whether an attribute holds an address.
fn is_address(name: &str) -> bool {
    use crate::template_ir::Context;
    Context::of_attribute(name) == Context::Url
}

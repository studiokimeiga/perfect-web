//! **Which binding each local name means** (ADR-0063).
//!
//! A body binds names in scopes:
//! - a declaration's parameters, for its whole body;
//! - a `let` or a `use`, for the statements after it in its block;
//! - a lambda's parameters, a match arm's names and a `for` loop's, for the
//!   body they head;
//! - a template's `{#each xs as x}`, for the block's children;
//! - a `{:Some(x)}` arm, for the children up to the next marker;
//! - a policy term's binders, for its own tree;
//! - a stream's `<ready as={x}>` and `<failed as={e}>`, for the part's
//!   children, and a clause's `release(h) { .. }`, for its block;
//! - and around a nested declaration, a `fn` inside a `fn` or a `component`,
//!   the enclosing declaration's parameters and the bindings in scope where
//!   it is written (ADR-0066).
//!
//! Until 2026-09-26 the value relations kept one flat environment per body,
//! and a name bound at two sites was unknown wherever it was used. So `x + 1`
//! over an `Option<String>`'s `Some(x)` passed `pw check` wherever another
//! arm, lambda or `let` also bound an `x`. [`Lexical`] gives each use the one
//! binding it means, by the scopes the backend lowers it with
//! (`backend::lower`), so the binding the checker typed is the binding that
//! runs.
//!
//! A name no binding in scope has is not a local: it is resolved as the
//! program's own, as before.

use std::collections::{BTreeMap, BTreeSet};

use crate::hir::{
    AttrValue, Body, BodyId, Decl, DeclId, ExecutionContext, Expr, ExprId, Hir, Node, NodeId,
    Pattern, PatternId, Span,
};

/// **Where a local name is bound.**
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Binder {
    /// The declaration's parameter, by position.
    Param(usize),
    /// A name in a pattern: a `let`'s, a lambda's parameter, a match arm's,
    /// a `for` loop's.
    Pattern(PatternId),
    /// `use x = e`: the statement.
    Use(ExprId),
    /// `{#each xs as x}`: the block.
    Each(NodeId),
    /// The `i`th name a `{#match}` arm binds, by its marker: `w` and `h` in
    /// `{:Rect(w, h)}`.
    Arm(NodeId, usize),
    /// A policy term's `j`th binder, by the term's position among the
    /// declaration's term roots: `cart` in `optimistic .. as cart => ..`.
    Term(usize, usize),
    /// A binding around a nested declaration, by its place in
    /// [`Lexical::outer_bindings`]: the enclosing declaration's parameter, or
    /// a binding of its body in scope where the nested one is written
    /// (ADR-0066).
    Outer(u32),
    /// `<ready as={x}>` or `<failed as={e}>`: a stream's part, by its
    /// element.
    Stream(NodeId),
    /// `release(h) { .. }`: the clause's `i`th name, by the call that names
    /// it.
    Clause(ExprId, usize),
}

/// **The binding each use of a local name means, in one body.**
#[derive(Debug, Default, Clone)]
pub struct Lexical {
    /// Each `Expr::Name` that names a local, and the binding it names.
    uses: BTreeMap<ExprId, Binder>,
    /// `{#each xs as x}`: the list, an expression in the body (ADR-0345),
    /// and the binding its first name means where the list is a path from a
    /// local's value.
    each: BTreeMap<NodeId, (ExprId, Option<Binder>)>,
    /// A `{#match}` arm's marker, and the expression its block matches.
    arm_subject: BTreeMap<NodeId, ExprId>,
    /// A nested declaration's bindings around it: the declaration that binds
    /// each, and its binder there (ADR-0066).
    outer: Vec<(DeclId, Binder)>,
    /// What each of those is called.
    outer_names: Vec<String>,
    /// The names in scope where each declaration nested in this one is
    /// written.
    nested: BTreeMap<DeclId, Scope>,
    /// Each stream part's element: the stream's query, and whether the part
    /// is its success (`ready`) or its failure (`failed`).
    streams: BTreeMap<NodeId, (ExprId, bool)>,
    /// The name a `release(h) { .. }` clause gives what its resource acquired, where it is
    /// written, and the `acquire { .. }` whose value it is.
    released: Vec<(Binder, Span, ExprId)>,
    /// The `h` of each `release(h)`, which gives a value that name and reads nothing.
    given: BTreeSet<ExprId>,
}

/// The names in scope, innermost last.
type Scope = Vec<(String, Binder)>;

impl Lexical {
    /// Resolve every local name in `decl`'s body. A pattern's name binds
    /// where the parser made it a binding, by its capital (ADR-0197): no
    /// type is read to tell a case from a binding.
    pub fn build(decl: &Decl, body: &Body) -> Lexical {
        Lexical::of(decl, body)
    }

    /// **The same, for the declaration `id` of `hir`, where it may be nested
    /// in another** (ADR-0066). A nested declaration sees the enclosing
    /// declaration's parameters and the bindings in scope where it is
    /// written, each resolved in the enclosing declaration, as the enclosing
    /// one's own were. Interface terms use their canonical arena too
    /// (ADR-0351); `None` where neither a body nor terms exist.
    pub fn build_in(hir: &Hir, id: DeclId) -> Option<Lexical> {
        let decl = hir.decl(id);
        let body = hir.body(decl.terms_body()?);
        let outer: Vec<(String, DeclId, Binder)> = match enclosing(hir, id) {
            Some(parent) => Lexical::build_in(hir, parent)?
                .nested
                .remove(&id)
                .unwrap_or_default()
                .into_iter()
                .map(|(name, b)| (name, parent, b))
                .collect(),
            None => Vec::new(),
        };
        let children: Vec<(DeclId, usize)> = decl
            .children
            .iter()
            .map(|c| (*c, hir.decl_span(*c).start))
            .collect();
        Some(Lexical::with(decl, body, &children, outer))
    }

    /// Resolve every local name in `decl`'s body and policy terms.
    pub fn of(decl: &Decl, body: &Body) -> Lexical {
        Lexical::with(decl, body, &[], Vec::new())
    }

    /// The resolution, where `outer` are the bindings around the declaration,
    /// outermost first, and `children` the declarations nested in it, by
    /// where each is written.
    fn with(
        decl: &Decl,
        body: &Body,
        children: &[(DeclId, usize)],
        outer: Vec<(String, DeclId, Binder)>,
    ) -> Lexical {
        let mut out = Lexical::default();
        let mut params: Scope = Vec::new();
        for (name, d, b) in outer {
            params.push((name.clone(), Binder::Outer(out.outer.len() as u32)));
            out.outer_names.push(name);
            out.outer.push((d, b));
        }
        params.extend(
            decl.params
                .iter()
                .enumerate()
                .map(|(i, p)| (p.name.clone(), Binder::Param(i))),
        );
        let mut walk = Walk {
            body,
            children,
            out: &mut out,
        };
        walk.expr(body.root, &mut params.clone());
        // A declaration nested where the body is not a block, or after its
        // last statement, sees what the body's end does: its parameters.
        for (child, _) in children {
            walk.out
                .nested
                .entry(*child)
                .or_insert_with(|| params.clone());
        }
        // A term root is its own tree, reached from no statement: it sees the
        // declaration's parameters and its own binders, and nothing the body
        // binds.
        for (i, (_, root)) in decl.term_roots().enumerate() {
            // A declared resource's two clauses, as a component's `resource` has them.
            if root.context == ExecutionContext::Release
                && let (Some(acquired), Some((_, at))) = (decl.acquired(), root.binders.first())
            {
                let h = Binder::Term(i, 0);
                walk.out.released.push((h, at.clone(), acquired));
            }
            let mut scope = params.clone();
            scope.extend(
                root.binders
                    .iter()
                    .enumerate()
                    .map(|(j, (name, _))| (name.clone(), Binder::Term(i, j))),
            );
            walk.expr(root.root, &mut scope);
        }
        out
    }

    /// The binding a name means where `use_` writes it, or `None` where no
    /// binding in scope has the name.
    pub fn binder(&self, use_: ExprId) -> Option<Binder> {
        self.uses.get(&use_).copied()
    }

    /// Every `{#each}` block: its list, an expression in the body
    /// (ADR-0345), and the binding the list's first name means where the
    /// list is a path from a local's value, `cart` in `cart.lines`. `None`
    /// for a list computed by a call, or one read from a declaration.
    pub fn each_blocks(&self) -> impl Iterator<Item = (NodeId, ExprId, Option<Binder>)> + '_ {
        self.each.iter().map(|(n, (list, head))| (*n, *list, *head))
    }

    /// Every `{#match}` arm's marker, and the expression its block matches.
    pub fn template_arms(&self) -> impl Iterator<Item = (NodeId, ExprId)> + '_ {
        self.arm_subject.iter().map(|(n, s)| (*n, *s))
    }

    /// The bindings around a nested declaration, in the order its
    /// [`Binder::Outer`]s number them: the declaration that binds each, and
    /// its binder there.
    pub fn outer_bindings(&self) -> impl Iterator<Item = (DeclId, Binder)> + '_ {
        self.outer.iter().copied()
    }

    /// The names of the bindings around a nested declaration, where it is written.
    pub(crate) fn outer_names(&self) -> impl Iterator<Item = &str> + '_ {
        self.outer_names.iter().map(String::as_str)
    }

    /// Every `release(h) { .. }` clause whose resource has an `acquire { .. }`, a
    /// declared one's or a component's: `h`, where it is written, and the block whose value
    /// it is.
    pub fn released(&self) -> impl Iterator<Item = (Binder, Span, ExprId)> + '_ {
        self.released.iter().map(|(h, at, a)| (*h, at.clone(), *a))
    }

    /// Every stream part that binds a name: its element, the stream's query,
    /// and whether it is the success.
    pub fn stream_parts(&self) -> impl Iterator<Item = (NodeId, ExprId, bool)> + '_ {
        self.streams.iter().map(|(n, (q, ok))| (*n, *q, *ok))
    }
}

/// **Tell each body which of its names are locals** ([`Body::locals`]), once its file is
/// lowered.
pub(crate) fn mark_locals(hir: &mut Hir) {
    let found: Vec<(BodyId, BTreeSet<ExprId>)> = hir
        .all_decls()
        .filter_map(|(id, d)| {
            let Lexical { uses, given, .. } = Lexical::build_in(hir, id)?;
            Some((d.terms_body()?, uses.into_keys().chain(given).collect()))
        })
        .collect();
    for (body, locals) in found {
        if let Some(b) = hir.bodies.get_mut(body.index()) {
            b.locals = locals;
        }
    }
}

/// The binding in `home` that `binder` is in the declaration `id` nested there, or `None` where
/// it is one between the two.
fn bound_in(hir: &Hir, home: DeclId, id: DeclId, binder: Binder) -> Option<Binder> {
    let Binder::Outer(i) = binder else {
        return None;
    };
    let (parent, around) = Lexical::build_in(hir, id)?
        .outer_bindings()
        .nth(i as usize)?;
    match parent == home {
        true => Some(around),
        false => bound_in(hir, home, parent, around),
    }
}

/// **Is `name`, read in the declaration `id`, what `binder` binds in `home`**, around it? What a
/// declaration between the two binds by that name hides it, and one that is not nested in `home`
/// sees nothing of it.
pub(crate) fn sees(hir: &Hir, id: DeclId, name: &str, (home, binder): (DeclId, Binder)) -> bool {
    let Some(around) = Lexical::build_in(hir, id) else {
        return false;
    };
    let nearest = around.outer_names().collect::<Vec<_>>();
    let nearest = nearest.iter().rposition(|n| *n == name);
    nearest.is_some_and(|i| bound_in(hir, home, id, Binder::Outer(i as u32)) == Some(binder))
}

/// **What the handler `e` of `home` reads there** (ADR-0486): each name, with what binds it, that
/// its own code reads, or a function that is nested in `home` and that it calls, as `f(v)` or as
/// `v.f`. Where two are spelled alike, the one its own code reads. `types` are `home`'s.
pub(crate) fn reached(
    sigs: &crate::signatures::Signatures,
    hir: &Hir,
    home: DeclId,
    types: &crate::infer::Types<'_>,
    e: ExprId,
) -> BTreeMap<String, Binder> {
    let Some(body) = hir.decl(home).body.map(|b| hir.body(b)) else {
        return BTreeMap::new();
    };
    let nested = nested_in(hir, home);
    let own = made_in(body, e);
    let mut out = BTreeMap::new();
    let mut called: Vec<String> = Vec::new();
    for x in body.walk_from(e) {
        match names(types, body, x) {
            Some((n, Some(b))) if !own.contains(&b) => {
                out.entry(n).or_insert(b);
            }
            Some((n, None)) => called.push(n),
            _ => {}
        }
    }
    let mut seen = BTreeSet::new();
    while let Some(name) = called.pop() {
        for d in nested.iter().filter(|d| hir.decl(**d).name == name) {
            let Some(body) = hir.decl(*d).body.filter(|_| seen.insert(*d)) else {
                continue;
            };
            let body = hir.body(body);
            let types = crate::infer::Types::of_decl(sigs, hir, *d, body);
            for (n, by) in body.exprs().filter_map(|(x, ..)| names(&types, body, x)) {
                match by.map(|b| bound_in(hir, home, *d, b)) {
                    Some(Some(b)) => {
                        out.entry(n).or_insert(b);
                    }
                    Some(None) => {}
                    None => called.push(n),
                }
            }
        }
    }
    out
}

/// What `x` names, with what binds it, or nothing where it is a declaration's: `f` of `f(v)`, and
/// of `v.f`, which calls it, where `f` is no field.
fn names(
    types: &crate::infer::Types<'_>,
    body: &Body,
    x: ExprId,
) -> Option<(String, Option<Binder>)> {
    match body.expr(x) {
        Expr::Name(n) => Some((n.clone(), types.lexical().binder(x))),
        Expr::Field { name, .. } if types.runs_a_member(body, x) => Some((name.clone(), None)),
        _ => None,
    }
}

/// Every declaration nested in `id`, at any depth.
fn nested_in(hir: &Hir, id: DeclId) -> Vec<DeclId> {
    let own = &hir.decl(id).children;
    own.iter()
        .flat_map(|c| std::iter::once(*c).chain(nested_in(hir, *c)))
        .collect()
}

/// The declaration `id` is nested in, if any.
pub fn enclosing(hir: &Hir, id: DeclId) -> Option<DeclId> {
    hir.all_decls()
        .find(|(_, d)| d.children.contains(&id))
        .map(|(p, _)| p)
}

struct Walk<'a> {
    body: &'a Body,
    /// The declarations nested in this one, by where each is written.
    children: &'a [(DeclId, usize)],
    out: &'a mut Lexical,
}

fn find(scope: &Scope, name: &str) -> Option<Binder> {
    scope.iter().rev().find(|(n, _)| n == name).map(|(_, b)| *b)
}

impl Walk<'_> {
    fn expr(&mut self, id: ExprId, scope: &mut Scope) {
        match self.body.expr(id) {
            Expr::Name(n) => {
                if let Some(b) = find(scope, n) {
                    self.out.uses.insert(id, b);
                }
            }
            // `provide theme = theme` gives the module's signal the value of the body's own
            // `theme` (ADR-0486): the first is no local, whatever the body calls one.
            Expr::Binary { lhs, rhs, .. }
                if self.body.provides.contains(&id)
                    && matches!(self.body.expr(*lhs), Expr::Name(_)) =>
            {
                self.expr(*rhs, scope);
            }
            Expr::Block { stmts } => {
                let depth = scope.len();
                let root = id == self.body.root;
                let mut i = 0;
                // The block of its `acquire`, for a `release` before it or after.
                let is_acquire = |s| matches!(self.body.expr(s), Expr::Name(n) if n == "acquire");
                let is_block = |s| matches!(self.body.expr(s), Expr::Block { .. });
                let acquired = stmts
                    .windows(2)
                    .find(|w| is_acquire(w[0]) && is_block(w[1]));
                let acquired = acquired.map(|w| w[1]);
                while let Some(&s) = stmts.get(i) {
                    // A declaration nested before this statement sees what
                    // is in scope here (ADR-0066).
                    if root {
                        let at = self.body.expr_span(s).start;
                        for (child, written) in self.children {
                            if *written < at && !self.out.nested.contains_key(child) {
                                self.out.nested.insert(*child, scope.clone());
                            }
                        }
                    }
                    // `release(h) { .. }`: the call's names bind in the block
                    // after it, a clause written as a statement (ADR-0047).
                    if let Some(&next) = stmts.get(i + 1)
                        && let Some(names) = self.clause_names(id, s, next)
                    {
                        if let Some(a) = acquired {
                            let (h, at) = (Binder::Clause(s, 0), self.body.expr_span(s));
                            self.out.released.push((h, at, a));
                        }
                        let inner = scope.len();
                        for (k, (name, at)) in names.into_iter().enumerate() {
                            scope.push((name, Binder::Clause(s, k)));
                            self.out.given.insert(at);
                        }
                        self.expr(next, scope);
                        scope.truncate(inner);
                        i += 2;
                        continue;
                    }
                    self.statement(s, scope);
                    i += 1;
                }
                if root {
                    for (child, _) in self.children {
                        if !self.out.nested.contains_key(child) {
                            self.out.nested.insert(*child, scope.clone());
                        }
                    }
                }
                scope.truncate(depth);
            }
            // A `let` outside a block binds for nothing after it.
            Expr::Let { init, .. } => {
                if let Some(init) = init {
                    self.expr(*init, scope);
                }
            }
            Expr::Lambda {
                descriptor,
                params,
                body,
            } => {
                // `resumable(captures = { item })` names what is around the
                // lambda, not its parameters.
                if let Some(d) = descriptor {
                    self.expr(*d, scope);
                }
                let depth = scope.len();
                for p in params {
                    self.pattern(*p, scope);
                }
                self.expr(*body, scope);
                scope.truncate(depth);
            }
            Expr::Match { scrutinee, arms } => {
                self.expr(*scrutinee, scope);
                for arm in arms {
                    let depth = scope.len();
                    self.pattern(arm.pat, scope);
                    self.expr(arm.body, scope);
                    scope.truncate(depth);
                }
            }
            Expr::For {
                pat,
                iterable,
                body,
            } => {
                self.expr(*iterable, scope);
                let depth = scope.len();
                if let Some(p) = pat {
                    self.pattern(*p, scope);
                }
                self.expr(*body, scope);
                scope.truncate(depth);
            }
            // The markup, not the flat list of its parts: a name a block or
            // an arm binds is in scope in its own children only.
            Expr::Template { roots, .. } => {
                let roots = roots.clone();
                self.markup(&roots, None, None, scope);
            }
            _ => {
                for c in self.body.children(id) {
                    self.expr(c, scope);
                }
            }
        }
    }

    /// `release(h) { .. }`: a clause of the body's own domain, applied to
    /// names and followed by a block. The names it binds there, where `s` and
    /// `next` are such a pair in the block `within`. Its other arguments are walked as
    /// uses. In a block whose statement reads no such clause it is a call of whatever has the
    /// name, a `let`, a parameter or a function, as the name check has it (ADR-0480).
    fn clause_names(
        &self,
        within: ExprId,
        s: ExprId,
        next: ExprId,
    ) -> Option<Vec<(String, ExprId)>> {
        let Expr::Call { callee, args } = self.body.expr(s) else {
            return None;
        };
        let Expr::Name(head) = self.body.expr(*callee) else {
            return None;
        };
        if !matches!(
            crate::policy::domain_of(head),
            Some(crate::policy::Domain::Body)
        ) || !matches!(self.body.expr(next), Expr::Block { .. })
        {
            return None;
        }
        let reads = |e: &Expr| {
            matches!(e, Expr::Keyword { keyword, block: Some(b), .. }
                if *b == within && crate::policy::read_in(keyword).contains(&head.as_str()))
        };
        if !self.body.exprs().any(|(_, e, _)| reads(e)) {
            return None;
        }
        let mut names = Vec::new();
        for a in args {
            match self.body.expr(a.value) {
                Expr::Name(n) => names.push((n.clone(), a.value)),
                _ => return None,
            }
        }
        Some(names)
    }

    /// One statement of a block: a `let` or a `use` binds for the rest of it.
    fn statement(&mut self, id: ExprId, scope: &mut Scope) {
        match self.body.expr(id) {
            Expr::Let { pat, init, .. } => {
                if let Some(init) = init {
                    self.expr(*init, scope);
                }
                if let Some(p) = pat {
                    self.pattern(*p, scope);
                }
            }
            Expr::Keyword {
                keyword,
                modifiers,
                args,
                block,
                ..
            } if keyword == "use" => {
                for a in args {
                    self.expr(*a, scope);
                }
                if let Some(b) = block {
                    self.expr(*b, scope);
                }
                if let Some(name) = modifiers.first() {
                    scope.push((name.clone(), Binder::Use(id)));
                }
            }
            _ => self.expr(id, scope),
        }
    }

    /// The names a pattern binds, pushed in order. A case is a test, and a
    /// constructor pattern since ADR-0197, so it binds nothing. An
    /// or-pattern binds its first alternative's names, which every
    /// alternative must bind alike.
    fn pattern(&mut self, p: PatternId, scope: &mut Scope) {
        match self.body.pat(p) {
            Pattern::Bind { name, .. } => {
                scope.push((name.clone(), Binder::Pattern(p)));
            }
            Pattern::Ctor { args, .. } => {
                for a in args.clone() {
                    self.pattern(a, scope);
                }
            }
            Pattern::Or(alternatives) => {
                if let Some(first) = alternatives.first().copied() {
                    self.pattern(first, scope);
                }
            }
            Pattern::Wild | Pattern::Literal(_) | Pattern::Error => {}
        }
    }

    /// A sequence of sibling nodes. Inside a block, `subject` is the
    /// expression the block matches, and a `{:..}` marker ends the previous
    /// arm's names and begins its own.
    ///
    /// `stream` is the query of the `<stream>` the nodes are inside, if any,
    /// whose `<ready>` and `<failed>` parts bind its answer.
    fn markup(
        &mut self,
        nodes: &[NodeId],
        subject: Option<ExprId>,
        stream: Option<ExprId>,
        scope: &mut Scope,
    ) {
        let depth = scope.len();
        for n in nodes {
            match self.body.node(*n) {
                Node::Element {
                    tag,
                    attrs,
                    children,
                    ..
                } => {
                    // `<ready as={items}>` and `<failed as={e}>`, a stream's
                    // parts, bind the name for their children.
                    let part = matches!(tag.as_str(), "ready" | "failed");
                    let element = *n;
                    let mut bound = None;
                    for a in attrs {
                        let AttrValue::Expr(e) = a.value else {
                            continue;
                        };
                        if part
                            && a.name == "as"
                            && let Expr::Name(n) = self.body.expr(e)
                        {
                            bound = Some(n.clone());
                            // The name where it is bound means the binding
                            // too (W8's finding, 2026-10-09): until then it
                            // meant nothing here, and an analysis that asked
                            // took it for a module's member of that name.
                            self.out.uses.insert(e, Binder::Stream(element));
                            continue;
                        }
                        self.expr(e, scope);
                    }
                    // A stream's query, for the parts inside it.
                    let query = (tag == "stream")
                        .then(|| {
                            attrs.iter().find_map(|a| match a.value {
                                AttrValue::Expr(e) if a.name == "query" => Some(e),
                                _ => None,
                            })
                        })
                        .flatten();
                    let children = children.clone();
                    let inner = scope.len();
                    if let Some(name) = bound {
                        if let Some(q) = stream {
                            self.out.streams.insert(*n, (q, tag == "ready"));
                        }
                        scope.push((name, Binder::Stream(*n)));
                    }
                    self.markup(&children, None, query.or(stream), scope);
                    scope.truncate(inner);
                }
                Node::Interpolation(e) => self.expr(*e, scope),
                Node::Text(_) => {}
                Node::Block {
                    each,
                    children,
                    subject: own,
                    ..
                } => {
                    if let Some(s) = own {
                        self.expr(*s, scope);
                    }
                    let inner = scope.len();
                    if let Some(each) = each {
                        // The list, in the scope around the block; the key,
                        // in the row's, where `item` in `(item.id)` is the
                        // row (ADR-0345).
                        self.expr(each.list, scope);
                        let head = path_root(self.body, each.list)
                            .and_then(|root| self.out.uses.get(&root).copied());
                        self.out.each.insert(*n, (each.list, head));
                        scope.push((each.binder.clone(), Binder::Each(*n)));
                        if let Some(key) = each.key {
                            self.expr(key, scope);
                        }
                    }
                    let (children, own) = (children.clone(), *own);
                    self.markup(&children, own, stream, scope);
                    scope.truncate(inner);
                }
                Node::Branch { condition, arm, .. } => {
                    scope.truncate(depth);
                    if let Some(c) = condition {
                        self.expr(*c, scope);
                    }
                    if let Some(arm) = arm {
                        if let Some(s) = subject {
                            self.out.arm_subject.insert(*n, s);
                        }
                        for (i, name) in arm.bindings.iter().enumerate() {
                            scope.push((name.clone(), Binder::Arm(*n, i)));
                        }
                    }
                }
            }
        }
        scope.truncate(depth);
    }
}

/// **Every binding made inside `root`**: a handler's own, as against those around it that it
/// captures. By where each is bound and not by its name, since `let item = item.open` reads one
/// `item` and makes another.
pub fn made_in(body: &Body, root: ExprId) -> BTreeSet<Binder> {
    fn pattern(body: &Body, p: PatternId, out: &mut BTreeSet<Binder>) {
        out.insert(Binder::Pattern(p));
        if let Pattern::Ctor { args: inner, .. } | Pattern::Or(inner) = body.pat(p) {
            inner.iter().for_each(|i| pattern(body, *i, out));
        }
    }
    let mut out = BTreeSet::new();
    for e in body.walk_from(root) {
        match body.expr(e) {
            Expr::Let { pat: Some(p), .. } | Expr::For { pat: Some(p), .. } => {
                pattern(body, *p, &mut out);
            }
            Expr::Lambda { params, .. } => {
                params.iter().for_each(|p| pattern(body, *p, &mut out));
            }
            Expr::Match { arms, .. } => {
                arms.iter().for_each(|a| pattern(body, a.pat, &mut out));
            }
            Expr::Keyword { .. } => {
                out.insert(Binder::Use(e));
            }
            _ => {}
        }
    }
    out
}

/// Whether `b` is a signal of `body`'s own: its `signal x = e` binds it.
pub(crate) fn is_a_signals(body: &Body, b: Binder) -> bool {
    body.signals.iter().any(
        |s| matches!(body.expr(*s), Expr::Let { pat: Some(p), .. } if b == Binder::Pattern(*p)),
    )
}

/// Where `within` first reads the `name` that it is given from around it, and not one of its
/// own that is spelled alike: `shop` in `List.fold(xs, 0, (shop, x) => shop + x) + shop.count`
/// is read last.
pub(crate) fn read_from_around(
    body: &Body,
    lexical: &Lexical,
    within: ExprId,
    name: &str,
) -> Option<ExprId> {
    let own = made_in(body, within);
    let mut all = body.walk_from(within).into_iter();
    all.find(|e| {
        matches!(body.expr(*e), Expr::Name(n) if n == name)
            && lexical.binder(*e).is_none_or(|b| !own.contains(&b))
    })
}

/// **The name a path starts from**: `cart` in `cart.lines`, the name itself
/// for a name, and `None` for anything computed.
pub fn path_root(body: &Body, e: ExprId) -> Option<ExprId> {
    match body.expr(e) {
        Expr::Name(_) => Some(e),
        Expr::Field { base, .. } => path_root(body, *base),
        _ => None,
    }
}

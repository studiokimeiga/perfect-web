//! **Every name resolves** (ADR-0047).
//!
//! `PW0021` was reported for a call whose callee resolves to nothing, for a
//! qualified call whose head is a module, and for a name inside a policy
//! term. A name used as a value was not examined: `let x = nothing` and
//! `{nothing.here}` in a template passed `pw check`, and every analysis read
//! the name as unknown, which each of them treats as "nothing to report".
//!
//! This walk follows lexical scope, in order:
//! - a `let` binds its names for the statements after it in its block, not
//!   for its own initialiser and not before it;
//! - a lambda's parameters, a loop's pattern and a match arm's pattern bind
//!   for their bodies only;
//! - in a template, `{#each xs as x}` binds `x` for the block's children, and
//!   `{:Some(x)}` binds `x` for its own arm.
//!
//! A name no scope binds must name a declaration this module can see (local,
//! imported or from a prelude), a constructor of a type it can see, or one of
//! the language's own values (`true`, `None`, `self`). A field path's head is
//! held to the same rule, and a path through a module to that module's
//! members. Names in call position keep their existing rule
//! (`check::unresolved_uses`), which knows the call-shaped owners: policy
//! operators, CSS value functions, privacy labels.
//!
//! # Clauses the grammar keeps as names
//!
//! A declaration's own clauses are its policies, on whatever line of its block
//! they are (ADR-0473). In a block of its own, a `resource` statement's or a
//! page's `view { .. }`, a clause is written as statements: `scope component` is
//! two names, `acquire { .. }` a name and a block, `release(h) { .. }` a call and
//! a block. So is a page's `view { .. }` itself, a name and a block, and an
//! `unsafe` statement's hook, `on_mount { .. }`. The analyses that give them
//! meaning read them in that shape (`check::block_scope`), and the policy table
//! says what each clause's value is (`policy::domain_of`). So:
//! - a statement naming a clause, followed by its value on the same line or
//!   by a block, is syntax and not a use;
//! - its value is a word of the clause's domain (`component`, from `scope`'s
//!   closed set), or code where the table says the clause carries terms;
//! - a block after it is code, and `release(h)` binds `h` in its block;
//! - what it holds is judged by its domain, as a policy heading a
//!   declaration is (ADR-0247): the walk returns each clause it reads, and
//!   `check::policy_values` judges it.
//!
//! What a name refers to past its head is not this walk's question: `box.x`
//! on a type with no `x` is the member relation's (ADR-0048).

use std::collections::{BTreeMap, BTreeSet};

use crate::diagnostics::{Detector, Diagnostic, Related, Repair, Severity};
use crate::hir::{
    AttrValue, Body, Decl, DeclId, DeclKind, Expr, ExprId, Hir, Node, NodeId, Pattern, Span,
};
use crate::resolve::{DefId, Namespace, Resolution, UnitId, Workspace};

/// Names the language gives a meaning to wherever the program has not
/// declared one: its literals, its own variants, and the statement word
/// `return`, which the grammar keeps as a name.
const LANGUAGE_VALUES: &[&str] = &["true", "false", "return"];

/// Heads of the platform's effect paths, as `check::unresolved_uses` reads
/// them in a call: `clock.now()`, `secrets.payments`. The path's resolution
/// is that rule's; a value path with one of these heads is left to it.
const EFFECT_HEADS: &[&str] = &["secrets", "style", "clock", "log", "database", "dom"];

/// The structured-concurrency forms, which the scope graph reads by path
/// (`check::scope_violations`): `task.spawn(detached) { .. }`,
/// `task.spawn(scope = component) { .. }`. A bare word among their arguments
/// is the form's (`detached`, a scope's name), not a use.
const SPAWN_FORMS: &[&str] = &["task.spawn", "durable.spawn"];

/// **A clause written in a block**, as the walk reads it (ADR-0247): its
/// head, its value as written, and where, head to value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Clause {
    /// The declaration whose body writes it.
    pub decl: DeclId,
    pub head: String,
    /// What follows the head on its line, its layout removed; empty where a
    /// block follows it instead.
    pub value: String,
    pub span: Span,
    /// The block it stands in, where that is not the declaration's own: `view`, a
    /// statement's `resource`, or empty, for one that no word opens (ADR-0480).
    pub block: Option<String>,
    /// And which block that is: two `resource`s have a `scope` each.
    pub within: Option<ExprId>,
    /// Is it written as a clause is, on a line that is hidden by one above it
    /// that is not (ADR-0473)? Or is a `,` after it?
    pub right: bool,
    pub comma: bool,
}

/// What the walk finds: each name that resolves to nothing, and each clause
/// it read.
pub struct Names {
    pub diagnostics: Vec<Diagnostic>,
    pub clauses: Vec<Clause>,
    /// Each line of a declaration's own block that begins with a clause's word,
    /// names nothing, and is no clause: `route("/x")` (ADR-0473).
    pub miswritten: Vec<Clause>,
}

/// Every use of a name that resolves to nothing, in `unit`, and every clause
/// its bodies write.
pub fn check(workspace: &Workspace, hirs: &[&Hir], unit: UnitId, src: &str) -> Names {
    let hir = hirs[unit];
    let constructors = visible_constructors(workspace, hirs, unit);
    // A declaration nested in another (`fn load()` inside a component) sees
    // the enclosing declarations' parameters and bindings, and any
    // declaration of this file is visible by name, as a call to it is.
    let mut parent = std::collections::BTreeMap::new();
    for (id, decl) in hir.all_decls() {
        for c in &decl.children {
            parent.insert(*c, id);
        }
    }
    // An `import` is a declaration too, and binds nothing by its name: a
    // module path through it is resolved below, member by member.
    //
    // **A name is a value's** (ADR-0467): of this file's declarations, only
    // the terms are bound to one. A type, a view or a table named alone was
    // bound as they are until 2026-12-27, and `h(Dog)` checked.
    let mut declared: BTreeSet<String> = BTreeSet::new();
    let mut no_values: BTreeMap<String, DefId> = BTreeMap::new();
    for (id, d) in hir.all_decls() {
        match Namespace::of(d.kind) {
            Some(Namespace::Term) => {
                declared.insert(d.name.clone());
            }
            None if d.kind == DeclKind::Other => {
                declared.insert(d.name.clone());
            }
            None if matches!(d.kind, DeclKind::Import | DeclKind::Prelude) => {}
            _ => {
                let def = DefId { unit, decl: id.0 };
                no_values.entry(d.name.clone()).or_insert(def);
            }
        }
    }
    // A module-level `let mut` may be assigned from a body (ADR-0051). A
    // module's signal is assigned by handlers, and given by `provide`, in any
    // module that imports it (ADR-0144): an imported one is declared here
    // for that, as this module's own are.
    let mut module_mutable: BTreeSet<String> = hir
        .all_decls()
        .filter(|(_, d)| d.mutable)
        .map(|(_, d)| d.name.clone())
        .collect();
    for (_, d) in hir.all_decls() {
        for name in &d.imports {
            if let Resolution::Imported { def, .. } = workspace.resolve(unit, name)
                && crate::resolve::declaration(hirs, def)
                    .is_some_and(|s| s.kind == crate::hir::DeclKind::Signal)
            {
                declared.insert(name.clone());
                module_mutable.insert(name.clone());
            }
        }
    }
    let mut out = Vec::new();
    let (mut clauses, mut miswritten) = (Vec::new(), Vec::new());
    for (id, decl) in hir.all_decls() {
        // An interface's terms too, in their own arena (ADR-0240).
        let Some(body_id) = decl.terms_body() else {
            continue;
        };
        let body = hir.body(body_id);
        let (mut outer, mut assignable) = (declared.clone(), module_mutable.clone());
        // What is in scope where a nested declaration is written, and nothing that an inner
        // block of the one around it binds.
        if parent.contains_key(&id)
            && let Some(lexical) = crate::lexical::Lexical::build_in(hir, id)
        {
            for name in lexical.outer_names() {
                outer.insert(name.to_string());
                assignable.remove(name);
            }
        }
        let mut walk = Walk {
            hirs,
            no_values: &no_values,
            body,
            src,
            workspace,
            unit,
            kind: decl.kind,
            constructors: &constructors,
            scopes: vec![outer, decl.params.iter().map(|p| p.name.clone()).collect()],
            mutable: vec![assignable, BTreeSet::new()],
            immutable: Vec::new(),
            visited: BTreeSet::new(),
            found: Vec::new(),
            no_value: Vec::new(),
            unseparated: Vec::new(),
            clauses: Vec::new(),
            miswritten: Vec::new(),
            of_a_statement: None,
            wildcards: Vec::new(),
            opens: None,
            block: None,
        };
        walk.expr(body.root);
        // And the code of its clauses, which no statement reaches, by the same
        // rules. Each sees what the declaration takes and what its own header
        // binds, and nothing the body does, as `lexical` scopes it.
        let mut in_a_block = Vec::new();
        for (policy, root) in decl.term_roots() {
            let from = walk.found.len();
            walk.term(&policy.name, root);
            if matches!(body.expr(root.root), Expr::Block { .. }) {
                in_a_block.push(from..walk.found.len());
            }
        }
        let let_by_the_body = crate::resolve::local_bindings_from(body, body.root);
        for (i, (span, name)) in walk.found.into_iter().enumerate() {
            let mut told = diagnostic(hir, id, decl, span, &name);
            if in_a_block.iter().any(|b| b.contains(&i)) && let_by_the_body.contains(&name) {
                told.explanation = Some(format!(
                    "`{0}`'s body binds `{name}`, and a clause's code is no part of the \
                     body: it sees what `{0}` takes, what the clause's own header binds, \
                     and nothing that the body does.",
                    decl.name
                ));
                told.repairs[0].description = format!("bind `{name}` inside the clause");
            }
            out.push(told);
        }
        for (span, name, def) in walk.no_value {
            out.push(no_value(hirs, hir, id, decl, span, &name, def));
        }
        for (head, second) in walk.unseparated {
            out.push(unseparated(head, second, src));
        }
        let clause = |(head, value, span): Line, of: Option<Opened>| Clause {
            decl: id,
            head,
            value,
            comma: (src.get(span.end..)).is_some_and(|t| t.trim_start().starts_with(',')),
            span,
            within: of.as_ref().map(|(_, block)| *block),
            block: of.map(|(word, _)| word),
            right: false,
        };
        clauses.extend(walk.clauses.into_iter().map(|(c, of)| clause(c, of)));
        miswritten.extend(walk.miswritten.into_iter().map(|(written, how)| Clause {
            right: how == Read::Right,
            ..match how {
                Read::Nested(word, block) => clause(written, Some((word, block))),
                _ => clause(written, None),
            }
        }));
        for (span, name) in walk.immutable {
            // What `bind:value` wrote is PW5304's to refuse (ADR-0142), and
            // what a `provide` names, PW5306's (ADR-0144).
            if body.bound.iter().any(|l| body.expr_span(*l) == span)
                || body.provides.iter().any(|p| {
                    matches!(body.expr(*p), Expr::Binary { lhs, .. } if body.expr_span(*lhs) == span)
                })
            {
                continue;
            }
            out.push(immutable_target(hir, id, decl, span, &name));
        }
    }
    Names {
        diagnostics: out,
        clauses,
        miswritten,
    }
}

/// The constructors of every sum type `unit` can see: its own, and those of
/// the types it imports, each with the types that declare it, by identity.
fn visible_constructors(
    workspace: &Workspace,
    hirs: &[&Hir],
    unit: UnitId,
) -> BTreeMap<String, BTreeMap<DefId, String>> {
    let mut out: BTreeMap<String, BTreeMap<DefId, String>> = BTreeMap::new();
    for def in workspace.visible_types(unit) {
        let Some(decl) = crate::resolve::declaration(hirs, def) else {
            continue;
        };
        for v in decl.variants.iter().flatten() {
            out.entry(v.name.clone())
                .or_default()
                .insert(def, decl.name.clone());
        }
    }
    out
}

/// What a name written in an expression names.
enum Named {
    /// A term, a predicate, which is whether it holds, a case, or one of the
    /// language's own.
    Value,
    /// A type, a view, a table, an event or an effect, by its declaration;
    /// the language's own types have none.
    NoValue(Option<DefId>),
    Nothing,
}

struct Walk<'a> {
    hirs: &'a [&'a Hir],
    /// This file's declarations that name no value, nested ones too.
    no_values: &'a BTreeMap<String, DefId>,
    body: &'a Body,
    src: &'a str,
    workspace: &'a Workspace,
    unit: UnitId,
    /// What the body belongs to: a function's, a query's or a command's body
    /// is code, and admits no clause (ADR-0216).
    kind: crate::hir::DeclKind,
    constructors: &'a BTreeMap<String, BTreeMap<DefId, String>>,
    /// Innermost last. A `let` adds to the innermost.
    scopes: Vec<BTreeSet<String>>,
    /// The names bound `let mut`, in the same scopes (ADR-0051).
    mutable: Vec<BTreeSet<String>>,
    /// Assignments to a binding that is not `let mut`.
    immutable: Vec<(Span, String)>,
    /// Every expression walked, so a template part reached through a nested
    /// region is not walked again in the outer template's scope.
    visited: BTreeSet<ExprId>,
    found: Vec<(Span, String)>,
    /// A name written where a value is, and what it names, which is none
    /// (ADR-0467).
    no_value: Vec<(Span, String, Option<DefId>)>,
    /// A clause's head that is no clause where it is written, and the
    /// statement after it on its line (ADR-0243).
    unseparated: Vec<(Span, Span)>,
    /// Each clause read: its head, its value, and where (ADR-0247), and the block
    /// it stands in (ADR-0480).
    clauses: Vec<(Line, Option<Opened>)>,
    /// And each line that is one written another way: its head, what follows it,
    /// and where (ADR-0473). Or that is right, and below such a line of a query,
    /// which reads its clauses to its first other line.
    miswritten: Vec<(Line, Read)>,
    /// The block of the statement walked last, `resource map { .. }`'s, where a
    /// clause of its own is read.
    of_a_statement: Option<ExprId>,
    /// The `_`s of an optimistic clause's target, each the key the page shows
    /// (ADR-0222).
    wildcards: Vec<ExprId>,
    /// The word that opens the block walked next, and the block walked now, as
    /// `Clause::block` and `Clause::within` say it.
    opens: Option<String>,
    block: Option<Opened>,
}

/// A clause as it is written: its head, its value, and where.
type Line = (String, String, Span);

/// A block, by the word that opens it, which may be none, and which block it is.
type Opened = (String, ExprId);

/// How a line that the walk takes for a clause is written (ADR-0473).
#[derive(Clone, PartialEq)]
enum Read {
    /// Another way than a clause is.
    AnotherWay,
    /// Another way, in a statement's own block: `resource`, and which.
    Nested(String, ExprId),
    /// As a clause is, below one that is not.
    Right,
}

impl Walk<'_> {
    /// A clause's code: a block, an optimistic clause's two terms, or a key.
    fn term(&mut self, word: &str, root: &crate::hir::TermRoot) {
        use crate::hir::ExecutionContext as Cx;
        // A listener's argument names a parameter or `_`, and its own rule says
        // so (PW5104, ADR-0091). An `invalidates` key's `_` is every value at
        // its position, and an `emits` key's is told where it is judged
        // (ADR-0256).
        if root.context == Cx::Listener
            || matches!(root.context, Cx::Invalidated | Cx::Emitted)
                && crate::check::every_value(self.body, root.root)
        {
            return;
        }
        self.wildcards = crate::check::target_wildcards(self.body, root);
        let is_a_block = matches!(self.body.expr(root.root), Expr::Block { .. });
        self.opens = is_a_block.then(|| word.to_string());
        let binders = root.binders.iter().map(|(n, _)| n.clone()).collect();
        self.scoped(binders, |w| w.expr(root.root));
    }

    fn bound(&self, name: &str) -> bool {
        self.scopes.iter().any(|s| s.contains(name))
    }

    /// Bind `names` in the innermost scope. Each is a binding of its own, by `let` or by `use`:
    /// the `mut` of an earlier one of the name there is not this one's.
    fn bind(&mut self, names: impl IntoIterator<Item = String>) {
        let scope = "a walk always has its parameters' scope";
        let mutable = self.mutable.last_mut().expect(scope);
        let bound = self.scopes.last_mut().expect(scope);
        for n in names {
            mutable.remove(&n);
            bound.insert(n);
        }
    }

    fn scoped(&mut self, names: BTreeSet<String>, f: impl FnOnce(&mut Self)) {
        self.scopes.push(names);
        self.mutable.push(BTreeSet::new());
        f(self);
        self.scopes.pop();
        self.mutable.pop();
    }

    /// Is the binding `name` refers to here a `let mut` one? The innermost
    /// scope that binds it decides.
    fn is_mutable(&self, name: &str) -> bool {
        self.scopes
            .iter()
            .zip(&self.mutable)
            .rev()
            .find(|(s, _)| s.contains(name))
            .is_some_and(|(_, m)| m.contains(name))
    }

    /// What a name, or a module's path, that no scope binds names here.
    fn named(&self, name: &str) -> Named {
        if LANGUAGE_VALUES.contains(&name)
            || crate::resolve::INTRINSIC_CALLS.contains(&name)
            || self.constructors.contains_key(name)
        {
            return Named::Value;
        }
        // A term first: `query Store` beside `type Store` is the query.
        for ns in [Namespace::Term, Namespace::Predicate] {
            if self.workspace.resolve_path_in(self.unit, ns, name) != Resolution::Unresolved {
                return Named::Value;
            }
        }
        if let Some(def) = self.no_values.get(name) {
            return Named::NoValue(Some(*def));
        }
        for ns in Namespace::ALL {
            return match self.workspace.resolve_path_in(self.unit, ns, name) {
                Resolution::Unresolved => continue,
                Resolution::Local(d) | Resolution::Imported { def: d, .. } => {
                    Named::NoValue(Some(d))
                }
                // Two of the name, which its own rule tells (PW0022).
                Resolution::Ambiguous(_) => Named::Value,
            };
        }
        match crate::resolved::is_provided(name) {
            true => Named::NoValue(None),
            false => Named::Nothing,
        }
    }

    /// A name read as a value. `Empty` alone, where two types it sees each
    /// declare a case of that name, is the typer's: the type expected where it
    /// is written says which, or PW0022 names both (ADR-0201).
    ///
    /// `member` is whether a member is read of it. A sum type's is a case of
    /// it, `Mood.Calm`, and one it does not have the typer's (PW0608).
    fn read(&mut self, name: &str, span: Span, member: bool) {
        match self.named(name) {
            Named::Value => {}
            Named::NoValue(def) => {
                let declared = def.and_then(|d| crate::resolve::declaration(self.hirs, d));
                let cases = declared.is_some_and(|d| d.variants.is_some());
                // One named in lowercase is told where it is declared, and
                // `dog { age: 1 }` is meant for a record of it (PW0625).
                if declared.is_some_and(|d| {
                    matches!(d.kind, DeclKind::Type | DeclKind::Opaque)
                        && pw_syntax::pattern_kind(&d.name) != pw_syntax::PatternKind::Case
                }) {
                    return;
                }
                match member {
                    true if def.is_none() => self.found.push((span, name.to_string())),
                    true if cases => {}
                    _ => self.no_value.push((span, name.to_string(), def)),
                }
            }
            Named::Nothing => self.found.push((span, name.to_string())),
        }
    }

    fn name(&mut self, name: &str, span: Span) {
        if !self.bound(name) {
            self.read(name, span, false);
        }
    }

    fn pattern_names(&self, p: crate::hir::PatternId, out: &mut BTreeSet<String>) {
        match self.body.pat(p) {
            Pattern::Bind { name, .. } => {
                out.insert(name.clone());
            }
            Pattern::Ctor { args, .. } => {
                for a in args {
                    self.pattern_names(*a, out);
                }
            }
            Pattern::Or(ps) => {
                for a in ps {
                    self.pattern_names(*a, out);
                }
            }
            Pattern::Wild | Pattern::Literal(_) | Pattern::Error => {}
        }
    }

    fn expr(&mut self, id: ExprId) {
        self.visited.insert(id);
        match self.body.expr(id) {
            Expr::Name(_) if self.wildcards.contains(&id) => {}
            Expr::Name(n) => self.name(n, self.body.expr_span(id)),
            Expr::Field { .. } => self.path(id),
            Expr::Call { callee, args } => {
                // The callee is `check::unresolved_uses`'s, which knows the
                // call-shaped owners. A callee that is itself a computed value
                // (`f(x)(y)`, `make().run()`) is walked for what it contains.
                let spawn = self
                    .body
                    .declared_path(*callee)
                    .is_some_and(|p| SPAWN_FORMS.contains(&p.as_str()));
                match self.body.expr(*callee) {
                    Expr::Name(_) => {}
                    Expr::Field { .. } if spawn => {}
                    Expr::Field { .. } => self.callee_path(*callee),
                    _ => self.expr(*callee),
                }
                for a in args.clone() {
                    if spawn && matches!(self.body.expr(a.value), Expr::Name(_)) {
                        self.visited.insert(a.value);
                        continue;
                    }
                    self.expr(a.value);
                }
            }
            Expr::Block { stmts } => {
                let stmts = stmts.clone();
                let own = id == self.body.root;
                let opened = self.opens.take().unwrap_or_default();
                let outer = std::mem::replace(&mut self.block, (!own).then_some((opened, id)));
                let of_a_statement = self.of_a_statement == Some(id);
                self.scoped(BTreeSet::new(), |w| {
                    w.statements(&stmts, own, of_a_statement);
                });
                self.block = outer;
            }
            Expr::Let { pat, init, .. } => {
                if let Some(init) = *init {
                    self.expr(init);
                }
                if let Some(p) = *pat {
                    let mut names = BTreeSet::new();
                    self.pattern_names(p, &mut names);
                    self.bind(names);
                    if let Pattern::Bind {
                        name,
                        mutable: true,
                    } = self.body.pat(p)
                    {
                        let innermost = self.mutable.last_mut().expect("a scope");
                        innermost.insert(name.clone());
                    }
                }
            }
            // `x = e` (ADR-0051): `x` must be a `let mut` binding in scope. An
            // unbound `x` is the name rule's to report.
            Expr::Binary {
                op: crate::hir::BinOp::Assign,
                lhs,
                rhs,
            } => {
                let (lhs, rhs) = (*lhs, *rhs);
                if let Expr::Name(n) = self.body.expr(lhs) {
                    let n = n.clone();
                    self.visited.insert(lhs);
                    if self.bound(&n) || !matches!(self.named(&n), Named::Nothing) {
                        if !self.is_mutable(&n) {
                            self.immutable.push((self.body.expr_span(lhs), n));
                        }
                    } else {
                        self.name(&n, self.body.expr_span(lhs));
                    }
                } else {
                    self.expr(lhs);
                }
                self.expr(rhs);
            }
            Expr::Lambda {
                descriptor,
                params,
                body,
            } => {
                if let Some(d) = *descriptor {
                    self.expr(d);
                }
                let mut names = BTreeSet::new();
                for p in params.clone() {
                    self.pattern_names(p, &mut names);
                }
                let body = *body;
                self.scoped(names, |w| w.expr(body));
            }
            Expr::Match { scrutinee, arms } => {
                self.expr(*scrutinee);
                for arm in arms.clone() {
                    let mut names = BTreeSet::new();
                    self.pattern_names(arm.pat, &mut names);
                    self.scoped(names, |w| w.expr(arm.body));
                }
            }
            Expr::For {
                pat,
                iterable,
                body,
            } => {
                self.expr(*iterable);
                let mut names = BTreeSet::new();
                if let Some(p) = *pat {
                    self.pattern_names(p, &mut names);
                }
                let body = *body;
                self.scoped(names, |w| w.expr(body));
            }
            // `query Menu(id)` and `subscription Follow(order)` name a
            // resource: the first word is a use, resolved as any other
            // (ADR-0108). It was bound as if the statement declared it, so a
            // page querying a resource nothing declares checked.
            Expr::Keyword {
                keyword,
                modifiers,
                args,
                block,
                ..
            } if crate::hir::reads_a_declaration(keyword) => {
                let (resource, args) = (modifiers.first().cloned(), args.clone());
                let (keyword, block) = (keyword.clone(), *block);
                if let Some(r) = resource {
                    self.name(&r, self.body.expr_span(id));
                }
                for a in args {
                    self.expr(a);
                }
                // `subscribe X(..) { scope component }`.
                if let Some(b) = block {
                    self.of_a_statement = Some(b);
                    self.opens = Some(keyword);
                    self.expr(b);
                }
            }
            // `use key: T = acquire()` binds `key` for the statements after it,
            // and for its own block. `observe resize` binds nothing, and a
            // modifier bound needlessly can only make this walk quieter.
            Expr::Keyword {
                keyword,
                modifiers,
                args,
                block,
                ..
            } => {
                let first: BTreeSet<String> = modifiers.first().cloned().into_iter().collect();
                let keyword = keyword.clone();
                for a in args.clone() {
                    self.expr(a);
                }
                if let Some(b) = *block {
                    // An animation's labels are what it animates.
                    self.of_a_statement = (keyword != "animate").then_some(b);
                    self.opens = Some(keyword);
                    self.scoped(first.clone(), |w| w.expr(b));
                }
                self.bind(first);
            }
            Expr::Template { parts, roots } => {
                let (parts, roots) = (parts.clone(), roots.clone());
                for r in roots {
                    self.node(r);
                }
                // A part no node holds is still a use, in the template's scope.
                for p in parts {
                    if !self.visited.contains(&p) {
                        self.expr(p);
                    }
                }
            }
            _ => {
                for c in self.body.children(id) {
                    self.expr(c);
                }
            }
        }
    }

    /// A block's statements, in order, with the clauses the grammar keeps as
    /// names read as clauses (see the module header). `own` is the declaration's, and
    /// `of_a_statement`, one's as `resource map { .. }`.
    fn statements(&mut self, stmts: &[ExprId], own: bool, of_a_statement: bool) {
        let mut i = 0;
        let mut right = None;
        // Does a clause stand here? A query's and a command's stand before the
        // first other line, and one written another way is no other line.
        let mut heads = own;
        while let Some(&s) = stmts.get(i) {
            let next = stmts.get(i + 1).copied();
            if of_a_statement {
                right = self.clause_of_a_statement(stmts, i, right);
            }
            let at = self.body.expr_span(s).start;
            let told = (self.miswritten.last()).is_some_and(|((_, _, span), _)| at < span.end);
            if heads && !told {
                let clause = self.written_another_way(stmts, i);
                let clause = clause.map(|c| (c, Read::AnotherWay)).or_else(|| {
                    let below = self.is_code() && i > 0;
                    (below.then(|| self.a_right_line(stmts, i))?).map(|c| (c, Read::Right))
                });
                heads = clause.is_some() || !self.is_code();
                self.miswritten.extend(clause);
            }
            match self.body.expr(s) {
                Expr::Name(head) if self.is_clause(head, s, next, own) => {
                    let head = head.clone();
                    self.visited.insert(s);
                    i += 1;
                    // The value: what follows on the head's line, to a `;`,
                    // which ends it as it ends a statement (ADR-0243), and a
                    // `,` does not, a list's. A block is the clause's body,
                    // walked as the next statement.
                    let mut value: Option<Span> = None;
                    while let Some(&v) = stmts.get(i) {
                        if !self.same_line(s, v)
                            || self.separators(s, v).contains(&pw_syntax::Kind::Semi)
                            || matches!(self.body.expr(v), Expr::Block { .. })
                        {
                            break;
                        }
                        self.clause_value(&head, v);
                        let at = self.body.expr_span(v);
                        value = Some(value.map_or(at.clone(), |w| w.start..at.end));
                        i += 1;
                    }
                    let section = matches!(
                        stmts.get(i).map(|n| self.body.expr(*n)),
                        Some(Expr::Block { .. })
                    );
                    self.opens = section.then(|| head.clone());
                    // A policy's head, for its value to be judged; a UI
                    // section has none.
                    if crate::policy::domain_of(&head).is_some() {
                        let start = self.body.expr_span(s);
                        let end = value.as_ref().map_or(start.end, |v| v.end);
                        let written = value
                            .map(|v| pw_syntax::collapse_policy_whitespace(&self.src[v]))
                            .unwrap_or_default();
                        let clause = (head, written, start.start..end);
                        self.clauses.push((clause, self.block.clone()));
                    }
                    continue;
                }
                // `release(h) { .. }`: the parameters bind in the block.
                Expr::Call { callee, args }
                    if matches!(self.body.expr(*callee), Expr::Name(h)
                        if matches!(crate::policy::domain_of(h), Some(crate::policy::Domain::Body))
                            && self.heads_its_block(h))
                        && next
                            .is_some_and(|n| matches!(self.body.expr(n), Expr::Block { .. })) =>
                {
                    let (callee, args) = (*callee, args.clone());
                    self.visited.insert(s);
                    self.visited.insert(callee);
                    let at = self.body.expr_span(s);
                    let head = self.src[self.body.expr_span(callee)].to_string();
                    self.opens = Some(head.clone());
                    let clause = (head, String::new(), at);
                    self.clauses.push((clause, self.block.clone()));
                    let mut names = BTreeSet::new();
                    for a in args {
                        match self.body.expr(a.value) {
                            Expr::Name(n) => {
                                self.visited.insert(a.value);
                                names.insert(n.clone());
                            }
                            _ => self.expr(a.value),
                        }
                    }
                    let block = next.expect("matched above");
                    self.scoped(names, |w| w.expr(block));
                    i += 2;
                    continue;
                }
                _ => {}
            }
            // **A clause's head that is no clause here** (ADR-0243): a name
            // some scope binds, or a word in a code body (ADR-0216). The
            // grammar takes what follows such a word on its line for its
            // clause's value, as it must where a clause can be; read as
            // statements, they are two on one line. So are they after one given
            // a value, `order = 2 b` where `order` is a signal (ADR-0473).
            let heads = match self.body.expr(s) {
                Expr::Name(head) => pw_syntax::heads_a_clause(head),
                _ => own && self.gives_a_word_a_value(s),
            };
            if heads
                && let Some(n) = next
                && self.same_line(s, n)
                && !matches!(self.body.expr(n), Expr::Block { .. })
                && self.separators(s, n).is_empty()
            {
                self.unseparated
                    .push((self.body.expr_span(s), self.body.expr_span(n)));
            }
            self.expr(s);
            i += 1;
        }
    }

    /// **A clause of a statement's own block that is written another way** (ADR-0473):
    /// `subtree independent { intrinsic_height: 24.px }`, read by nothing. Each line is
    /// read as the walk comes to it, when the names above it are bound: `let key = 1`
    /// and then `key` is a value.
    ///
    /// `right` is the last line's word where it is a right one, and so is what is told.
    fn clause_of_a_statement(
        &mut self,
        stmts: &[ExprId],
        i: usize,
        right: Option<ExprId>,
    ) -> Option<ExprId> {
        let next = stmts.get(i + 1).copied();
        // The value of one that is right, `private` of `cache private`, is no clause.
        let goes_on = |at: &ExprId| {
            let ends = self.separators(stmts[i - 1], stmts[i]);
            self.same_line(*at, stmts[i]) && !ends.contains(&pw_syntax::Kind::Semi)
        };
        if right.as_ref().is_some_and(goes_on) {
            return right;
        }
        // Nor is a word beside a name: `cache private` in a `resource cache`.
        let is_a_name =
            |head| self.bound(head) && next.is_some_and(|next| self.beside(stmts[i], next));
        if let Expr::Name(head) = self.body.expr(stmts[i])
            && (self.is_clause(head, stmts[i], next, false) || is_a_name(head))
        {
            return Some(stmts[i]);
        }
        // The statement takes them, and not the declaration that it is in.
        let head = self.sets_a_clause(stmts[i], next, |head| self.names_nothing(head));
        let clause = head.and_then(|head| self.the_line(head, stmts, i));
        if let Some((clause, (word, block))) = clause.zip(self.block.clone()) {
            self.miswritten.push((clause, Read::Nested(word, block)));
        }
        None
    }

    /// **Is the line that `stmts[i]` begins a clause written as another language
    /// writes a setting** (ADR-0473)? `route("/x")`, `cache = private`,
    /// `route: "/x"`, `key => id`, `freshness -1.seconds`, or a head alone. Its
    /// head, what follows it on the line, and where the line is.
    ///
    /// The grammar cannot ask what a head names, so it reads such a line as
    /// statements, and the page it was meant for had no route and was told nothing.
    fn written_another_way(&self, stmts: &[ExprId], i: usize) -> Option<(String, String, Span)> {
        let next = stmts.get(i + 1).copied();
        let head = self.sets_a_clause(stmts[i], next, |head| self.is_no_name(head))?;
        self.the_line(head, stmts, i)
    }

    /// Are the lines of its block code, a query's and a command's?
    fn is_code(&self) -> bool {
        matches!(self.kind, DeclKind::Query | DeclKind::Command)
    }

    /// **Is the line that `stmts[i]` begins a clause**, `key id`, and one that is
    /// read as names only because the line above it is one written another way?
    fn a_right_line(&self, stmts: &[ExprId], i: usize) -> Option<(String, String, Span)> {
        let Expr::Name(head) = self.body.expr(stmts[i]) else {
            return None;
        };
        let next = *stmts.get(i + 1)?;
        let is_one = pw_syntax::POLICY_KEYWORDS.contains(&head.as_str())
            && self.same_line(stmts[i], next)
            && self.separators(stmts[i], next).is_empty()
            && self.is_no_name(head);
        is_one.then(|| self.the_line(head, stmts, i))?
    }

    /// Has nothing the name `head`, a clause that this declaration takes?
    fn is_no_name(&self, head: &str) -> bool {
        self.names_nothing(head)
            && crate::policy::declared_by(head).is_none_or(|(kinds, _)| kinds.contains(&self.kind))
    }

    /// Is `head`, before `(h) { .. }`, a clause and no call? Where the block that is
    /// walked reads it, or nothing has the name (ADR-0480): `release(b); { b }` is a
    /// call of the author's own `release`.
    fn heads_its_block(&self, head: &str) -> bool {
        self.is_read_here(head) || self.names_nothing(head)
    }

    /// Does the block that is walked read the clause `head`, as a statement's does?
    fn is_read_here(&self, head: &str) -> bool {
        let of = self.block.as_ref().map_or("", |(word, _)| word);
        crate::policy::read_in(of).contains(&head)
    }

    /// Does `b` stand beside `a`, on its line and with nothing between?
    fn beside(&self, a: ExprId, b: ExprId) -> bool {
        self.same_line(a, b) && self.separators(a, b).is_empty()
    }

    fn names_nothing(&self, head: &str) -> bool {
        !self.bound(head) && matches!(self.named(head), Named::Nothing)
    }

    /// The clause that `stmts[i]` begins: its head, what follows it on the line,
    /// and where the line is.
    fn the_line(&self, head: &str, stmts: &[ExprId], i: usize) -> Option<(String, String, Span)> {
        let start = self.body.expr_span(stmts[i]).start;
        let is_right = matches!(self.body.expr(stmts[i]), Expr::Name(_))
            && (stmts.get(i + 1)).is_some_and(|&n| {
                self.same_line(stmts[i], n) && self.separators(stmts[i], n).is_empty()
            });
        // The value is what is on its line, `edge, browser` of `placement: edge,
        // browser`: to a `;`, a block, a `let`, or another clause written so. A
        // word after a `,` is one of its list, `order` of `private: at, order`. And
        // the block is the value of `release: (h) { .. }`.
        let after = |n: usize| stmts.get(n + 1).copied();
        let nothing = |head: &str| self.is_no_name(head);
        let is_a_block = crate::policy::block_of(head).is_some();
        let mut last = stmts[i];
        if is_right || !matches!(self.body.expr(last), Expr::Name(_)) {
            for (n, &s) in stmts.iter().enumerate().skip(i + 1) {
                let of_a_list = matches!(self.body.expr(s), Expr::Name(_))
                    && self.separators(last, s).contains(&pw_syntax::Kind::Comma);
                if !self.same_line(last, s)
                    || self.separators(last, s).contains(&pw_syntax::Kind::Semi)
                    || matches!(self.body.expr(s), Expr::Block { .. }) && !is_a_block
                    || matches!(self.body.expr(s), Expr::Let { .. })
                    || !of_a_list && self.sets_a_clause(s, after(n), nothing).is_some()
                {
                    break;
                }
                last = s;
            }
        }
        let mut end = self.body.expr_span(last).end;
        // A value in parentheses ends before its `)`.
        let opened = |end: usize| {
            let on = self.src.get(start..end).unwrap_or_default();
            on.matches('(').count() > on.matches(')').count()
        };
        while opened(end) && self.src.get(end..).is_some_and(|t| t.starts_with(')')) {
            end += 1;
        }
        let value = self.src.get(start + head.len()..end)?;
        Some((
            head.to_string(),
            pw_syntax::collapse_policy_whitespace(value.trim()),
            start..end,
        ))
    }

    /// The clause's word that the statement `s` gives a value as another language
    /// gives a setting one, or writes alone; `next` is the statement after it.
    ///
    /// A label's word, `route: "/x"`, names nothing, whoever takes the clause. In
    /// every other form the word is a name, so it is a clause's only where nothing
    /// has that name and this declaration takes the clause. `load(id)` in a
    /// subscription is a call of a function that is missing.
    fn sets_a_clause(
        &self,
        s: ExprId,
        next: Option<ExprId>,
        is_no_name: impl Fn(&str) -> bool,
    ) -> Option<&str> {
        use crate::hir::BinOp;
        let written = self.src.get(self.body.expr_span(s))?;
        let ends = written.find(|c: char| !(c.is_alphanumeric() || c == '_'));
        let (head, rest) = written.split_at(ends.unwrap_or(written.len()));
        if !pw_syntax::POLICY_KEYWORDS.contains(&head)
            || matches!(self.kind, DeclKind::Fn | DeclKind::Task | DeclKind::Test)
        {
            return None;
        }
        let value = rest.trim();
        let names = |e: ExprId| matches!(self.body.expr(e), Expr::Name(n) if n == head);
        let is_a_name = is_no_name(head);
        // Is it given a value by `=`? `release = (h) => h` is a function, and
        // `optimistic = Cart(id) as c => c` a cast, whose `=` is inside it.
        let is_set = value.starts_with('=') && !value.starts_with("==") && !value.starts_with("=>");
        let is_one = match self.body.expr(s) {
            Expr::Record { name: None, .. } => {
                // `total: {n}` in a view is a text there, and told as one.
                self.kind != DeclKind::View && value.starts_with(':')
            }
            // `key => key + 1` is a function, whose parameter it uses.
            Expr::Lambda { .. } if value.starts_with("=>") => {
                !self.body.walk_from(s).into_iter().any(names)
            }
            _ if !is_a_name => false,
            // The last line of a query is its value, whatever it calls.
            _ if self.is_code() && next.is_none() => false,
            // Alone: `private fn f()` and `route { 1 }` go on.
            Expr::Name(_) => {
                let after = self.src.get(self.body.expr_span(s).end..);
                let line = after.and_then(|t| t.lines().next()).unwrap_or_default();
                let line = line.trim_start();
                let ends = |end: &str| line.starts_with(end);
                let is_alone = line.is_empty() || [";", ",", "}", "//"].into_iter().any(ends);
                self.kind != DeclKind::View && is_alone
            }
            _ if is_set => true,
            // `release(held) { .. }` in a statement's own block is as it should be.
            Expr::Call { callee, .. } => {
                let is_right = crate::policy::block_of(head).is_some()
                    && next.is_some_and(|n| {
                        self.same_line(s, n) && matches!(self.body.expr(n), Expr::Block { .. })
                    });
                names(*callee) && !is_right
            }
            // `freshness -1.seconds`, and not `total - 1`.
            Expr::Binary {
                op: BinOp::Sub,
                lhs,
                ..
            } => {
                let glued = value.strip_prefix('-');
                names(*lhs) && rest.starts_with(' ') && glued.is_some_and(|v| !v.starts_with(' '))
            }
            _ => false,
        };
        is_one.then_some(head)
    }

    /// Is `s` a clause's word given a value with a `=`, a `:` or a `=>`? The
    /// grammar takes the rest of such a line for its value.
    fn gives_a_word_a_value(&self, s: ExprId) -> bool {
        let written = self.src.get(self.body.expr_span(s)).unwrap_or_default();
        let ends = written.find(|c: char| !(c.is_alphanumeric() || c == '_'));
        let (head, rest) = written.split_at(ends.unwrap_or(written.len()));
        pw_syntax::POLICY_KEYWORDS.contains(&head)
            && rest.trim_start().starts_with([':', '='])
            && !rest.trim_start().starts_with("==")
    }

    /// Is the statement `s`, the bare name `head`, a clause: a policy head
    /// with a value on its line or a block after it, or a UI section such as
    /// a page's `view { .. }`? A name some scope binds is a use, whatever its
    /// spelling, but where the statement whose block this is reads that clause:
    /// `scope component` in a `resource scope { .. }`. In a `frame`, `order 2` is
    /// two statements, and an `order = 2` that lost its `=`.
    fn is_clause(&self, head: &str, s: ExprId, next: Option<ExprId>, own: bool) -> bool {
        let Some(next) = next else { return false };
        let block_follows = matches!(self.body.expr(next), Expr::Block { .. });
        let is_whole = block_follows || crate::policy::block_of(head).is_none();
        let is_here = self.is_read_here(head) && self.beside(s, next) && is_whole;
        if self.bound(head) && !is_here {
            return false;
        }
        // **A code body admits no clause** (ADR-0216, the owner's ruling
        // 0047-a, its interim). A function's, a query's or a command's clauses
        // are read from before its body; one in it is read by nothing. Until
        // ADR-0216 `cache nothing_y` in a function's body was a clause nothing
        // read, and its words were never resolved; R-026's `placement edge`
        // was one.
        if matches!(
            self.kind,
            crate::hir::DeclKind::Fn
                | crate::hir::DeclKind::Query
                | crate::hir::DeclKind::Command
                | crate::hir::DeclKind::Task
        ) {
            return false;
        }
        // `layout { .. }` is a section, and `layout Shell` a page's clause (ADR-0480).
        if pw_syntax::UI_NOUNS.contains(&head)
            && (block_follows || crate::policy::domain_of(head).is_none())
        {
            return block_follows;
        }
        // **The grammar has read every clause of the declaration's own block**
        // (ADR-0473). A head left there names nothing: `route; "/x"` was a clause
        // with no value here, which nothing judged.
        if own && pw_syntax::POLICY_KEYWORDS.contains(&head) {
            return false;
        }
        crate::policy::domain_of(head).is_some() && (block_follows || self.same_line(s, next))
    }

    /// A clause's value: code where the policy table says the clause carries
    /// terms; otherwise words of the clause's own domain, which the analysis
    /// that reads the clause judges (`scope application` is the scope
    /// graph's), and never names to resolve.
    fn clause_value(&mut self, head: &str, v: ExprId) {
        if crate::policy::carries_terms(head) {
            return self.expr(v);
        }
        for e in self.body.walk_from(v) {
            self.visited.insert(e);
        }
    }

    /// Do `a` and `b` start on one line: is there no line break between the
    /// end of `a` and the start of `b`?
    fn same_line(&self, a: ExprId, b: ExprId) -> bool {
        let (a, b) = (self.body.expr_span(a), self.body.expr_span(b));
        self.src
            .get(a.end..b.start)
            .is_some_and(|between| !between.contains('\n'))
    }

    /// The separators between the statements `a` and `b`, each a `;` or a
    /// `,` (ADR-0243).
    fn separators(&self, a: ExprId, b: ExprId) -> Vec<pw_syntax::Kind> {
        let (a, b) = (self.body.expr_span(a), self.body.expr_span(b));
        self.src
            .get(a.end..b.start)
            .map_or_else(Vec::new, |between| {
                pw_syntax::lex(between)
                    .into_iter()
                    .map(|t| t.kind)
                    .filter(|k| matches!(k, pw_syntax::Kind::Semi | pw_syntax::Kind::Comma))
                    .collect()
            })
    }

    /// `a.b.c` used as a value: its head must resolve, and a head that names
    /// a module must have the member.
    fn path(&mut self, id: ExprId) {
        let mut head = id;
        let mut members = Vec::new();
        while let Expr::Field { base, name } = self.body.expr(head) {
            members.push(name.clone());
            head = *base;
        }
        let Expr::Name(h) = self.body.expr(head) else {
            // `f(x).y`: the base is a value computed some other way.
            return self.expr(head);
        };
        let h = h.clone();
        if self.bound(&h) || EFFECT_HEADS.contains(&h.as_str()) {
            return;
        }
        if self.workspace.sees_module(self.unit, &h) {
            let member = members.last().expect("a field has a member");
            if !self.constructors.contains_key(member) {
                let path = format!("{h}.{member}");
                self.read(&path, self.body.expr_span(id), members.len() > 1);
            }
            return;
        }
        self.read(&h, self.body.expr_span(head), true);
    }

    /// `x.method(..)` and `Module.f(..)`: the qualified call is
    /// `check::unresolved_uses`'s, but a receiver no scope binds is a use of
    /// a name like any other.
    fn callee_path(&mut self, id: ExprId) {
        let mut head = id;
        while let Expr::Field { base, .. } = self.body.expr(head) {
            head = *base;
        }
        match self.body.expr(head) {
            Expr::Name(h) => {
                let h = h.clone();
                let module_shaped = h.chars().next().is_some_and(char::is_uppercase)
                    || EFFECT_HEADS.contains(&h.as_str())
                    || self.workspace.sees_module(self.unit, &h);
                if !module_shaped {
                    self.name(&h, self.body.expr_span(head));
                }
            }
            _ => self.expr(head),
        }
    }

    fn node(&mut self, id: NodeId) {
        match self.body.node(id).clone() {
            Node::Element {
                tag,
                attrs,
                children,
                ..
            } => {
                // `<ready as={items}>` and `<failed as={e}>`, a `<stream>`'s
                // parts, bind the name for their children (as `marko.rs`
                // reads them).
                let mut scope = BTreeSet::new();
                for a in attrs {
                    let AttrValue::Expr(e) = a.value else {
                        continue;
                    };
                    if a.name == "as"
                        && matches!(tag.as_str(), "ready" | "failed")
                        && let Expr::Name(n) = self.body.expr(e)
                    {
                        scope.insert(n.clone());
                        self.visited.insert(e);
                        continue;
                    }
                    self.expr(e);
                }
                self.scoped(scope, |w| {
                    for c in children {
                        w.node(c);
                    }
                });
            }
            Node::Interpolation(e) => self.expr(e),
            Node::Block {
                each,
                children,
                subject,
                ..
            } => {
                if let Some(s) = subject {
                    self.expr(s);
                }
                // The list, in the scope around the block, as any expression
                // is (ADR-0345): until 2026-10-15 it was text, its first name
                // looked up where it was a path, and a computed list's names
                // were read by nothing.
                let mut scope = BTreeSet::new();
                let mut key = None;
                if let Some(each) = &each {
                    self.expr(each.list);
                    scope.insert(each.binder.clone());
                    key = each.key;
                }
                self.scoped(scope, |w| {
                    // The key, in the row's scope: `item` in `(item.id)`.
                    if let Some(k) = key {
                        w.expr(k);
                    }
                    // Each `{:Some(x)}` arm binds for the nodes after it, up
                    // to the next marker; a condition is read in the block's
                    // scope, not the arm before it.
                    let mut in_arm = false;
                    for c in children {
                        if let Node::Branch {
                            condition,
                            arm: case,
                            ..
                        } = w.body.node(c).clone()
                        {
                            if in_arm {
                                w.scopes.pop();
                            }
                            if let Some(e) = condition {
                                w.expr(e);
                            }
                            w.scopes
                                .push(case.into_iter().flat_map(|a| a.bindings).collect());
                            in_arm = true;
                            continue;
                        }
                        w.node(c);
                    }
                    if in_arm {
                        w.scopes.pop();
                    }
                });
            }
            Node::Branch { condition, .. } => {
                if let Some(e) = condition {
                    self.expr(e);
                }
            }
            Node::Text(_) => {}
        }
    }
}

/// `x = e` where `x` is not `let mut` (PW0611, ADR-0051).
fn immutable_target(hir: &Hir, id: DeclId, decl: &Decl, span: Span, name: &str) -> Diagnostic {
    Diagnostic {
        code: crate::codes::ASSIGN_IMMUTABLE.id,
        invariant: crate::codes::ASSIGN_IMMUTABLE.invariant,
        reason: "assignment_to_immutable_binding",
        detector: Detector::DeclarationRule,
        severity: Severity::Error,
        message: format!("`{name}` is assigned, and it is not a `let mut` binding"),
        primary_span: span,
        related: vec![Related::new(
            hir.decl_span(id),
            format!("in `{}`", decl.name),
        )],
        explanation: Some(
            "a binding holds one value unless it is declared `let mut`; a parameter, a \
             pattern's name and a declaration are never assigned"
                .to_string(),
        ),
        repairs: vec![Repair {
            description: format!("declare it `let mut {name} = ..`, or bind a new name"),
            replacement: None,
        }],
    }
}

/// Two statements on one line, the first a clause's head that is no clause
/// where it is written (PW0030, ADR-0243).
fn unseparated(head: Span, second: Span, src: &str) -> Diagnostic {
    let word = &src[head.clone()];
    Diagnostic {
        code: crate::codes::STATEMENTS_SEPARATED.id,
        invariant: crate::codes::STATEMENTS_SEPARATED.invariant,
        reason: "no_clause_here",
        detector: Detector::DeclarationRule,
        severity: Severity::Error,
        message: "two statements on one line are separated by `;`".to_string(),
        primary_span: second,
        related: vec![Related::new(
            head,
            format!("`{word}` is no clause's head here"),
        )],
        explanation: Some(
            "A clause written in a block is its head's word and its value on one line, \
             `scope component`. Where the word names a binding, or stands in a \
             function's, a query's, a command's or a task's body, which admits no \
             clause, it is no clause, and the two are two statements."
                .to_string(),
        ),
        repairs: vec![Repair {
            description: "write `;` between them, or the second on a line of its own".to_string(),
            replacement: None,
        }],
    }
}

/// **A name written where a value is, which names none** (PW0027, ADR-0467).
/// `h(Dog)` checked until 2026-12-27: the name was found, as a type, and
/// nothing asked whether it was a value.
fn no_value(
    hirs: &[&Hir],
    hir: &Hir,
    id: DeclId,
    decl: &Decl,
    span: Span,
    name: &str,
    def: Option<DefId>,
) -> Diagnostic {
    let named = def.and_then(|d| crate::resolve::declaration(hirs, d));
    let what = match named.map(|d| d.kind) {
        Some(DeclKind::View) => "a view",
        Some(DeclKind::Component) => "a component",
        Some(DeclKind::Page) => "a page",
        Some(DeclKind::Layout) => "a layout",
        Some(DeclKind::Event) => "an event",
        Some(DeclKind::Effect) => "an effect",
        Some(DeclKind::Table) => "a table",
        Some(DeclKind::Upload) => "an upload",
        Some(DeclKind::Source) => "a source",
        _ => "a type",
    };
    let fields = named.and_then(|d| d.fields.as_ref());
    let cases = named.and_then(|d| d.variants.as_ref());
    let repair = match (what, fields, cases) {
        _ if named.is_some_and(|d| d.kind == DeclKind::Opaque) => {
            format!("build one, `{name}(..)`, or name a value that is one")
        }
        ("a type", Some(fields), _) => {
            let fields: Vec<String> = fields.iter().map(|f| format!("{}: ..", f.name)).collect();
            format!(
                "build one, `{name} {{ {} }}`, or name a value that is one",
                fields.join(", ")
            )
        }
        ("a type", _, Some(cases)) => {
            let cases: Vec<String> = cases
                .iter()
                .map(|c| match c.fields.is_empty() {
                    true => format!("`{}`", c.name),
                    false => format!("`{}(..)`", c.name),
                })
                .collect();
            format!("write one of its cases, {}", cases.join(" or "))
        }
        ("a type", ..) => format!("name a value that is a `{name}`"),
        _ => format!("use `{name}` as {what} is used, or name a value"),
    };
    Diagnostic {
        code: crate::codes::NOT_A_TERM.id,
        invariant: crate::codes::NOT_A_TERM.invariant,
        reason: "names_no_value",
        detector: Detector::DeclarationRule,
        severity: Severity::Error,
        message: format!("`{name}` is {what}, and is no value"),
        primary_span: span,
        related: vec![Related::new(
            hir.decl_span(id),
            format!("used inside `{}`", decl.name),
        )],
        explanation: Some(
            "what is written in an expression is a value: a parameter, a binding, a function, \
             a case, or one built there"
                .to_string(),
        ),
        repairs: vec![Repair {
            description: repair,
            replacement: None,
        }],
    }
}

fn diagnostic(hir: &Hir, id: DeclId, decl: &Decl, span: Span, name: &str) -> Diagnostic {
    // **`_` is read** (ADR-0250): it binds nothing, in a pattern or a `let`,
    // so nothing can be bound before this use to give it a value.
    let (message, explanation, repair) = if name == "_" {
        (
            "`_` binds nothing, and is no value".to_string(),
            "`_` takes a value and drops it, in a pattern or a `let`: nothing is \
             bound, and there is no value here to read."
                .to_string(),
            "bind the value to a name, `let x = ..`, and read `x`".to_string(),
        )
    } else {
        (
            format!("`{name}` does not resolve"),
            format!(
                "Nothing in scope here is called `{name}`: no parameter, no `let` or \
                 pattern before this use, no declaration of this module, and no \
                 import. A name must come from lexical scope, the module, or an \
                 explicit import."
            ),
            format!("bind `{name}` before this use, declare it, or import it"),
        )
    };
    Diagnostic {
        code: crate::codes::UNRESOLVED_NAME.id,
        invariant: crate::codes::UNRESOLVED_NAME.invariant,
        reason: "unresolved_name",
        detector: Detector::DeclarationRule,
        severity: Severity::Error,
        message,
        primary_span: span,
        related: vec![Related::new(
            hir.decl_span(id),
            format!("used inside `{}`", decl.name),
        )],
        explanation: Some(explanation),
        repairs: vec![Repair {
            description: repair,
            replacement: None,
        }],
    }
}

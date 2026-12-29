//! Privacy labels as a property of **values**, not of names.
//!
//! # Why this replaced what was there
//!
//! Labels used to be a map from binding name to restriction, filled in by
//! looking at `let` initialisers. A counterexample broke it in one line:
//!
//! ```text
//! let token = secrets.payments()   // Secret<Payments>
//! let same  = token                // unlabelled  <- wrong
//! ```
//!
//! Iterating the `let` pass fixed that case and left the shape of the mistake
//! intact — the label was still attached to *how a value was reached* rather
//! than to the value. A field of a secret, a branch that returns one, a record
//! built around one, an interpolation holding one: each would have needed its
//! own patch, and the rule would have been about spelling.
//!
//! Architect ruling, 2026-08-06:
//!
//! > The sink examines the value's inferred label, not how the expression is
//! > spelled.
//!
//! # The lattice
//!
//! [`crate::privacy::Label`] is a **set of restrictions**, joined by union
//! (charter §7.8: labels are not a total order, so this is not a max). That
//! gives the branch behaviour directly:
//!
//! ```text
//! Public         ⊔ Session<S>  =  Session<S>
//! Session<S>     ⊔ Secret<C>   =  {Session<S>, Secret<C>}
//! ```
//!
//! A join never loses a restriction, so a value that is secret on one path is
//! secret at the merge.
//!
//! # Where a label comes from
//!
//! Only from declarations: a signature's return type (`Secret<Payments>`), a
//! parameter's written type, or a declaration's scope modifier. Never from a
//! function's name. That is E2C's rule and the reason the checker has no table
//! of accessors.
//!
//! # Where a binding's label comes from
//!
//! A binding is labelled by where it is bound, never by its name (ADR-0063):
//! a `let` by its initialiser, a match arm's names by the scrutinee, and a
//! name bound over the elements of a collection by the collection. A `for`
//! loop's name, a `{#each}` block's, and a lambda's parameters where the
//! lambda is passed to a call, whose parameters take the call's other
//! arguments' labels: an element of a labelled list carries the list's label.
//! Until 2026-09-26 those were unlabelled, and `for t in tokens {
//! log.public("{t}") }` over a list of secrets passed `pw check`; and the
//! bindings were keyed by name, so a name bound twice carried its first
//! binding's label at both.
//!
//! # Through a call
//!
//! A declared call's result is the declaration's label, joined with what
//! its body makes (ADR-0129, `check::summaries`) and with each argument's
//! label, less a secret the argument's parameter states: that is a key the
//! call uses (ADR-0129, replacing ADR-0085's contract for every stated
//! label). A host binding has no body, and its signature is its contract. A
//! lambda is labelled by what it computes, and a call no declaration answers
//! by all that goes into it, its receiver included.
//!
//! # Through a branch, and into an assignment
//!
//! An `if` or `match` value carries its condition, and every expression
//! carries the conditions it runs under (`condition`), which is what a sink
//! is told by being reached: the conditions of the branches, loops and
//! short-circuits around it, a lambda's driving arguments, and each earlier
//! `?` that could have returned instead. An assigned binding carries every
//! value assigned to it, under the conditions of the assignment (ADR-0129).
//! Until 2026-10-02 none of these was tracked: "a label is a value's".
//!
//! # To a fixed point, and past an early way out
//!
//! A binding's label only grows: each round joins what it finds, until a
//! round finds nothing. Until 2026-12-28 a binding kept the first label it
//! was given, so a session's value that a later round found to hold a secret
//! too stayed the session's alone, and the rounds stopped at eight, so a
//! secret carried through eight assignments of a loop was public.
//!
//! What follows a `return` or a `?` runs only where it was not taken, so it
//! carries the conditions the way out was under, in the rest of its block, in
//! every block around it and in a loop's next turn (`under`).
//!
//! # Through a function value
//!
//! A function's type says nothing of what it performs (ADR-0078), so what
//! calling a value may do is followed as labels are: a [`Function`] for each
//! binding, one for what calling each declaration does and one for what it
//! answers. Everything that is a call is read by [`Labels::site`], and
//! everything a public log is told by [`Labels::sinks`].

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use crate::controls::{Handled, Handler, Held, Here, Kind, Raised, Shown};
use crate::hir::{
    AttrValue, BinOp, Body, Decl, Expr, ExprId, Node, NodeId, Pattern as HPat, PatternId, Span,
};
use crate::lexical::Binder;
use crate::privacy::{Label, Restriction};
use crate::resolve::DefId;
use crate::resolved::{Builtin, Primitive, ResolvedType, TypeResolution};
use crate::signatures::{Signature, Signatures};

/// **What calling a value may do**, whatever its type says. A value that is no
/// function, or a function that does none of this, is the default; a record
/// or a list is all that is in it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Function {
    /// It may write to a public log.
    pub logs: bool,
    /// It is, or it calls, a function the declaration it is read in was given.
    pub given: bool,
    /// It calls one the declaration it is in reads from around it: a nested
    /// function calling its parent's parameter.
    pub around: bool,
    /// What it gives a function it is given, and what decides that it calls
    /// one: `fn with_key(f) { f(key) }` gives a secret, and `if secret { f() }`
    /// tells `f` what the secret was by calling it.
    pub hands: Label,
    /// It may give a function it is given one that writes to a public log.
    pub hands_a_logger: bool,
    /// What decided that it is this function and no other.
    pub chosen: Label,
}

impl Function {
    pub fn join(&self, other: &Function) -> Function {
        Function {
            logs: self.logs || other.logs,
            given: self.given || other.given,
            around: self.around || other.around,
            hands: self.hands.join(&other.hands),
            hands_a_logger: self.hands_a_logger || other.hands_a_logger,
            chosen: self.chosen.join(&other.chosen),
        }
    }
}

/// **What calling each declaration does with labels**, as a pass over the
/// whole program finds it (`check::summaries`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Summaries {
    /// What calling it makes from its body (ADR-0129): a helper cannot
    /// return a secret it read in a plain `String`.
    pub made: BTreeMap<DefId, Label>,
    /// What calling it does with functions and public logs.
    pub calls: BTreeMap<DefId, Function>,
    /// What function it may answer.
    pub answers: BTreeMap<DefId, Function>,
    /// The parameters that reach a public log its body writes: what it is
    /// given, or what decides that a line is written.
    pub reach: BTreeMap<DefId, BTreeSet<usize>>,
    /// What each view's uses give it: its props, and what decides that it is
    /// shown.
    pub uses: BTreeMap<DefId, Use>,
    /// What a module's signal may hold, by the page or view whose own it is
    /// (`Markup::whose`).
    pub signals: BTreeMap<(DefId, DefId), Told>,
    /// What the controls of each view or page tell an element around it, by
    /// what each control is.
    pub holds: BTreeMap<DefId, BTreeMap<Kind, Handed>>,
    /// Which markup is shown with which.
    pub markup: std::sync::Arc<Markup>,
}

impl Summaries {
    /// What `signal` may hold where `def` reads it.
    pub fn held(&self, def: DefId, signal: DefId) -> impl Iterator<Item = &Told> {
        let whose = self.markup.whose(def, signal).into_iter();
        whose.filter_map(move |w| self.signals.get(&(w, signal)))
    }

    /// May another body's markup or signals bring `restriction` into `def`?
    pub fn brings(&self, def: DefId, restriction: &Restriction) -> bool {
        let used = self.uses.get(&def).into_iter();
        let used = used.flat_map(|u| u.props.values().chain([&u.shown]));
        let named = self.markup.names.get(&def).into_iter().flatten();
        let held = named.flat_map(|signal| self.held(def, *signal));
        let shown = self.markup.shown_by(def);
        let handed = shown.flat_map(|v| self.holds.get(&v).into_iter().flatten());
        used.chain(held)
            .chain(handed.map(|(_, handed)| &handed.value))
            .any(|t| t.by(restriction).is_some())
    }
}

/// **Which markup is shown with which** (`check::markup`): what a label may
/// cross, from one body to another.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Markup {
    /// The module signals each body names.
    pub names: BTreeMap<DefId, BTreeSet<DefId>>,
    /// The pages and layouts that show each view, itself for each of those,
    /// and for a view that none shows.
    pub roots: BTreeMap<DefId, BTreeSet<DefId>>,
    /// The same of a signal that some view provides, by the signal: what that
    /// view holds reads the view's own (ADR-0144, the innermost).
    pub provided: BTreeMap<DefId, BTreeMap<DefId, BTreeSet<DefId>>>,
    /// The views each body's markup uses.
    pub shows: BTreeMap<DefId, BTreeSet<DefId>>,
    /// The pages each layout shows in its `<slot />`. What a page shows is
    /// not what its layout does: each has signals of its own (ADR-0303).
    pub slots: BTreeMap<DefId, BTreeSet<DefId>>,
    /// The bodies that show each view, and the layout that shows each page.
    pub shown_in: BTreeMap<DefId, BTreeSet<DefId>>,
    /// The views and pages shown inside a `<form>`, there or where that is.
    pub in_a_form: BTreeSet<DefId>,
    /// The kinds of control that each view and page always holds one of.
    pub always: BTreeSet<(DefId, Kind)>,
}

impl Markup {
    /// The pages and views whose own `signal` is the one `def` reads.
    pub fn whose(&self, def: DefId, signal: DefId) -> BTreeSet<DefId> {
        let by = self.provided.get(&signal).unwrap_or(&self.roots);
        by.get(&def).cloned().unwrap_or_default()
    }

    /// `views` and all they show.
    pub fn all_shown(&self, views: impl IntoIterator<Item = DefId>) -> BTreeSet<DefId> {
        let mut all = BTreeSet::new();
        let mut left: Vec<DefId> = views.into_iter().collect();
        while let Some(view) = left.pop() {
            if all.insert(view) {
                left.extend(self.shows.get(&view).into_iter().flatten());
            }
        }
        all
    }

    /// The bodies that read or set the `signal` that is `whose` own.
    pub fn sharing(&self, whose: DefId, signal: DefId) -> impl Iterator<Item = DefId> {
        let named = self.names.iter().filter(move |(_, s)| s.contains(&signal));
        named
            .map(|(def, _)| *def)
            .filter(move |def| self.whose(*def, signal).contains(&whose))
    }

    /// The views `def`'s markup uses, or the pages its `<slot />` holds.
    pub fn shown_by(&self, def: DefId) -> impl Iterator<Item = DefId> {
        let views = self.shows.get(&def).into_iter().flatten();
        views
            .chain(self.slots.get(&def).into_iter().flatten())
            .copied()
    }
}

/// **What the uses of a view tell it.** A view's own text says that a prop is
/// a `String`, and not whose.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Use {
    /// What each prop is given, by the parameter's place.
    pub props: BTreeMap<usize, Told>,
    /// What decides that the view is shown.
    pub shown: Told,
}

/// **What the controls of one kind in a view tell an element around it.**
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Handed {
    /// What `e.value` of an event of one may be: what each was shown, and
    /// what decided which are there.
    pub value: Told,
    /// What decides, in the view, that any is there and can be used.
    pub decided: Told,
}

impl Handed {
    /// Joined with what else is found. Did that add anything?
    pub fn join(&mut self, other: &Handed) -> bool {
        self.value.join(&other.value) | self.decided.join(&other.decided)
    }
}

/// **A label another body gives**, and which gave each part of it first.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Told(BTreeMap<Restriction, By>);

impl Told {
    pub fn label(&self) -> Label {
        let parts = self.0.keys();
        parts.fold(Label::public(), |l, r| l.join(&Label::of(r.clone())))
    }

    pub fn by(&self, restriction: &Restriction) -> Option<&By> {
        self.0.get(restriction)
    }

    /// Joined with what else gives it. Did that add anything?
    pub fn join(&mut self, other: &Told) -> bool {
        let before = self.0.len();
        for (r, by) in &other.0 {
            self.0.entry(r.clone()).or_insert_with(|| by.clone());
        }
        self.0.len() > before
    }
}

/// The body a label came from: whose it is, and the value or the element there
/// that gives it. For a message to point at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct By {
    pub name: String,
    pub unit: usize,
    pub span: Span,
    /// All that is given there.
    pub label: Label,
    /// The view that passes it on, where another gave it to that one.
    pub by_way_of: Option<String>,
}

impl By {
    /// The subject of a message about it.
    pub fn who(&self) -> String {
        match &self.by_way_of {
            Some(view) => format!("`{}`, by way of `{view}`,", self.name),
            None => format!("`{}`", self.name),
        }
    }
}

/// Where a condition is asked for: an expression, or a node of the markup.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum At {
    Expr(ExprId),
    Node(NodeId),
}

impl From<ExprId> for At {
    fn from(id: ExprId) -> At {
        At::Expr(id)
    }
}

impl From<NodeId> for At {
    fn from(id: NodeId) -> At {
        At::Node(id)
    }
}

/// The label of what decides that an expression runs, and the first
/// expression that contributed to it.
type Under = (Label, ExprId);

/// `pc`, and what `cause` tells besides.
fn deeper(pc: &Under, told: &Label, cause: ExprId) -> Under {
    if told.is_public() {
        pc.clone()
    } else if pc.0.is_public() {
        (told.clone(), cause)
    } else {
        (pc.0.join(told), pc.1)
    }
}

/// Labels for the values in one body.
pub struct Labels<'a> {
    sigs: &'a Signatures,
    /// The module this body is in, and the modules it imports. What an
    /// unqualified name may resolve to, and nothing wider.
    module: Option<&'a str>,
    types: crate::infer::Types<'a>,
    /// Each binding's label and where it acquired one, by where it is bound
    /// (ADR-0063): two bindings of one name are two entries.
    bindings: BTreeMap<Binder, (Label, Span)>,
    /// The value each `|>` feeds, keyed by the call on its right: that
    /// call's first argument.
    piped: BTreeMap<ExprId, ExprId>,
    /// **What calling each declaration does** (ADR-0129): `check::summaries`.
    /// `None` where no program-wide pass ran, which reads each callee by its
    /// signature alone.
    summaries: Option<&'a Summaries>,
    /// **The conditions each expression runs under** (ADR-0129): the join of
    /// the labels of the `if` conditions, `match` subjects, loop collections,
    /// short-circuited operands and failed `?`s it depends on, with the first
    /// condition that contributed. What a sink is told by being reached.
    conditions: BTreeMap<At, Under>,
    /// The same, less what decides that this view is shown at all, where that
    /// is anything.
    of_its_own: Option<BTreeMap<At, Under>>,
    /// The declaration, where a program-wide pass knows it by one.
    def: Option<DefId>,
    /// What decides that this body is evaluated at all, and what each
    /// parameter is given, where it is a view and its uses say.
    used: Option<&'a Use>,
    /// Each element with a handler, and the controls it holds.
    handled: Vec<Handled>,
    /// Where each handler is among those, by its expression.
    handlers: BTreeMap<ExprId, (usize, usize)>,
    /// What each `<select>` offers, and what a `<datalist>` suggests.
    offered: BTreeMap<NodeId, Held>,
    /// What calling each binding's value may do.
    functions: BTreeMap<Binder, Function>,
    /// The expressions a call names its callee by, each a call's own to read.
    callees: BTreeSet<ExprId>,
    /// Is this declaration nested in another?
    nested: bool,
    /// What `label` and `function` answered since the bindings last changed.
    /// Without them a chain of calls each answering a function is walked once
    /// for each way through it.
    labelled: RefCell<BTreeMap<ExprId, Label>>,
    functioned: RefCell<BTreeMap<ExprId, Function>>,
}

/// What a call calls: a declaration, or whatever a value holds.
#[derive(Debug, Clone, Copy)]
enum Callee<'s> {
    Declared(&'s Signature),
    Value(ExprId),
}

/// **One call**, however it is written: `f(x)`, `x |> f`, `query Q(x)`, and
/// `x.f` where `f` is a member function of `x` alone (ADR-0048).
struct Site<'s> {
    at: ExprId,
    /// What names the callee, to point at.
    named: ExprId,
    callee: Callee<'s>,
    given: Vec<Given>,
    /// Is it a function called, and not a query or a command asked? A
    /// function's written row is its promise to its callers.
    called: bool,
}

/// What a call may give one function it is given.
struct Fed {
    /// Which of the values the call is given.
    index: usize,
    /// What decides that it is called, and each thing it may be given: what
    /// tells it, and where that is.
    when: Vec<(Label, ExprId)>,
    /// Its own answer, where that may come back to it: to a parameter, or as
    /// what decides that it is called again.
    back: Option<Label>,
    /// The callee, or another function it is given, may give it one that
    /// writes to a public log.
    a_logger: bool,
}

/// **What a public log is told by one call.**
pub struct Sink {
    /// The call, whose conditions say whether the log is written to.
    pub at: ExprId,
    /// The function that writes to it, to point at.
    pub names: ExprId,
    /// Each value that reaches it, with what that value tells: the function
    /// itself among them, by what decided that it was the one called.
    pub reaching: Vec<(ExprId, Label)>,
    /// What the callee's own body gives the function named, and the callee.
    pub handed: Option<(ExprId, Label)>,
}

/// **A function or a command named as a handler**: `on:blur={save}`, which is
/// `on:blur={e => save(e)}` (ADR-0199). A call that is written nowhere.
pub struct Named<'s> {
    pub at: ExprId,
    pub sig: &'s Signature,
    /// What its event hands back, and where the page shows that.
    pub event: Vec<(ExprId, Label)>,
}

/// What a round leaves for the next: each binding's label and function, and
/// what each condition tells.
type State = (Vec<(Binder, Label)>, BTreeMap<Binder, Function>, Vec<Label>);

impl<'a> Labels<'a> {
    /// `module` and `imports` say what an unqualified name may resolve to.
    ///
    /// Passed in rather than searched for, because "every module in the
    /// program" is the answer this replaced.
    pub fn of_body(
        sigs: &'a Signatures,
        decl: &Decl,
        body: &Body,
        module: Option<&'a str>,
        imports: &'a [String],
    ) -> Labels<'a> {
        let types = crate::infer::Types::of_body(sigs, decl, body, module);
        Labels::with(
            sigs,
            decl,
            body,
            module,
            imports,
            types,
            Around::default(),
            None,
            false,
        )
    }

    /// **The same, for the declaration `id` of `hir`, where it may be nested
    /// in another** (ADR-0066). A binding around a nested declaration carries
    /// the label it has in the enclosing declaration: a secret the enclosing
    /// body holds is a secret where the nested function reads it. Until
    /// 2026-09-26 it was unlabelled there, and a nested function logged it
    /// publicly with nothing reported.
    ///
    /// `summaries` is what calling each declaration makes from its body
    /// (ADR-0129), where a program-wide pass computed it.
    pub fn of_decl(
        sigs: &'a Signatures,
        hir: &'a crate::hir::Hir,
        id: crate::hir::DeclId,
        body: &Body,
        imports: &'a [String],
        summaries: Option<&'a Summaries>,
    ) -> Labels<'a> {
        Labels::read(sigs, hir, id, body, imports, summaries, None, false)
    }

    /// The same, a view's parameters carrying what its uses give them and all
    /// it holds what decides that it is shown (`Summaries::uses`). For what a
    /// view does with a value, and not for what its own text promises: a
    /// view's scope says nothing of the pages that use it.
    pub fn of_decl_as_used(
        sigs: &'a Signatures,
        hir: &'a crate::hir::Hir,
        id: crate::hir::DeclId,
        body: &Body,
        imports: &'a [String],
        summaries: &'a Summaries,
    ) -> Labels<'a> {
        Labels::read(sigs, hir, id, body, imports, Some(summaries), None, true)
    }

    /// The same, each parameter of the declaration `track` carrying its own
    /// place, so that what a value here carries says which of `track`'s
    /// arguments are in it (`Summaries::reach`).
    pub fn of_decl_tracking(
        sigs: &'a Signatures,
        hir: &'a crate::hir::Hir,
        id: crate::hir::DeclId,
        body: &Body,
        imports: &'a [String],
        summaries: Option<&'a Summaries>,
        track: Option<crate::hir::DeclId>,
    ) -> Labels<'a> {
        Labels::read(sigs, hir, id, body, imports, summaries, track, false)
    }

    #[allow(clippy::too_many_arguments)]
    fn read(
        sigs: &'a Signatures,
        hir: &'a crate::hir::Hir,
        id: crate::hir::DeclId,
        body: &Body,
        imports: &'a [String],
        summaries: Option<&'a Summaries>,
        track: Option<crate::hir::DeclId>,
        as_used: bool,
    ) -> Labels<'a> {
        let decl = hir.decl(id);
        let module = hir.module_of(id);
        let types = crate::infer::Types::of_decl(sigs, hir, id, body);
        let parent = crate::lexical::enclosing(hir, id).and_then(|p| {
            let b = hir.decl(p).body?;
            let body = hir.body(b);
            Some(Labels::read(
                sigs, hir, p, body, imports, summaries, None, as_used,
            ))
        });
        let def = sigs.unit_of(module).map(|unit| DefId { unit, decl: id.0 });
        let mut around = Around {
            nested: parent.is_some(),
            def,
            used: summaries
                .zip(def)
                .filter(|_| as_used)
                .and_then(|(s, d)| s.uses.get(&d)),
            ..Around::default()
        };
        for (i, (_, b)) in types.lexical().outer_bindings().enumerate() {
            let here = Binder::Outer(i as u32);
            if let Some(found) = parent.as_ref().and_then(|l| l.bindings.get(&b)) {
                around.bindings.insert(here, found.clone());
            }
            let held = parent.as_ref().and_then(|l| l.functions.get(&b)).cloned();
            around.functions.insert(
                here,
                Function {
                    given: true,
                    around: true,
                    ..held.unwrap_or_default()
                },
            );
        }
        Labels::with(
            sigs,
            decl,
            body,
            module,
            imports,
            types,
            around,
            summaries,
            track == Some(id),
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn with(
        sigs: &'a Signatures,
        decl: &Decl,
        body: &Body,
        module: Option<&'a str>,
        _imports: &'a [String],
        types: crate::infer::Types<'a>,
        around: Around<'a>,
        summaries: Option<&'a Summaries>,
        tracked: bool,
    ) -> Labels<'a> {
        let mut me = Labels {
            sigs,
            module,
            types,
            bindings: around.bindings,
            piped: BTreeMap::new(),
            summaries,
            conditions: BTreeMap::new(),
            of_its_own: None,
            def: around.def,
            used: around.used,
            handled: Vec::new(),
            handlers: BTreeMap::new(),
            offered: BTreeMap::new(),
            functions: around.functions,
            callees: BTreeSet::new(),
            nested: around.nested,
            labelled: RefCell::default(),
            functioned: RefCell::default(),
        };

        // A label comes from the resolved annotation in its real lexical
        // context. A same-spelled type in another module is not a qualifier.
        for (i, p) in decl.params.iter().enumerate() {
            if let Some(written) = &p.ty
                && let Some(ty) = sigs
                    .resolve_type(module, decl, written, p.span.clone())
                    .resolved()
            {
                let label = sigs.label(ty);
                if !label.is_public() {
                    me.bindings
                        .insert(Binder::Param(i), (label, p.span.clone()));
                }
            }
            if let Some(given) = around.used.and_then(|u| u.props.get(&i)) {
                me.carry(Binder::Param(i), given.label(), p.span.clone());
            }
            if tracked {
                let place = Label::of(Restriction::Argument(i));
                me.carry(Binder::Param(i), place, p.span.clone());
            }
            me.functions.insert(Binder::Param(i), given_one());
        }
        // Each round updates labels, but the body's traversal order is fixed.
        let walk = body.walk();
        for &id in &walk {
            match body.expr(id) {
                Expr::Binary {
                    op: BinOp::Pipe,
                    lhs,
                    rhs,
                } => {
                    me.piped.insert(*rhs, *lhs);
                    if !matches!(body.expr(*rhs), Expr::Call { .. }) {
                        me.callees.insert(*rhs);
                    }
                }
                Expr::Call { callee, .. } => {
                    me.callees.insert(*callee);
                }
                // What a lambda is given, its declaration was not written with.
                Expr::Lambda { params, .. } => {
                    for b in patterns(body, params) {
                        me.functions.insert(b, given_one());
                    }
                }
                _ => {}
            }
        }
        me.controls_of(body);

        // Bindings, to a fixed point. A binding's label is the label of its
        // initialiser, and an initialiser may mention an earlier binding, so
        // one pass in source order is not enough for every shape — a `use`
        // block or a nested block can bind out of order, and an assignment in
        // a loop is read by the turn after it.
        //
        // No bound on the rounds: a label only grows, by joining, and the
        // restrictions a program can name are finite.
        loop {
            let before = me.state();
            me.forget();
            for &id in &walk {
                let (binder, init, span) = match body.expr(id) {
                    Expr::Let {
                        pat: Some(pat),
                        init: Some(init),
                        ty,
                    } => {
                        let HPat::Bind { .. } = body.pat(*pat) else {
                            continue;
                        };
                        let binder = Binder::Pattern(*pat);
                        if let Some(written) =
                            ty.and_then(|t| crate::resolved::written_in_body(body, t))
                            && let Some(resolved) = sigs
                                .resolve_type(module, decl, &written, body.expr_span(id))
                                .resolved()
                        {
                            me.carry(binder, sigs.label(resolved), body.expr_span(id));
                        }
                        (binder, *init, body.expr_span(id))
                    }
                    Expr::Keyword {
                        keyword,
                        modifiers,
                        args,
                        ..
                    } if keyword == "use" => match (modifiers.first(), args.first()) {
                        (Some(_), Some(init)) => (Binder::Use(id), *init, body.expr_span(id)),
                        _ => continue,
                    },
                    _ => continue,
                };
                me.bind(body, binder, init, span);
            }

            // A pattern binding inherits its scrutinee's label: matching on a
            // secret and naming the payload does not make the payload public.
            //
            // And a name bound over a collection's elements inherits the
            // collection's label: a `for` loop's, and a lambda's parameters
            // where it is passed to a call, which inherit the call's other
            // arguments' (ADR-0063).
            for &id in &walk {
                let (from, pats): (ExprId, Vec<PatternId>) = match body.expr(id) {
                    Expr::Match { scrutinee, arms } => {
                        (*scrutinee, arms.iter().map(|a| a.pat).collect())
                    }
                    Expr::For {
                        pat: Some(p),
                        iterable,
                        ..
                    } => (*iterable, vec![*p]),
                    _ => {
                        me.feed(body, id);
                        continue;
                    }
                };
                for p in pats {
                    for (q, span) in bound_binders(body, p) {
                        me.bind(body, Binder::Pattern(q), from, span);
                    }
                }
            }

            // A `release(h) { .. }` clause's `h` carries what its resource
            // acquired.
            let released: Vec<_> = me.types.lexical().released().collect();
            for (clause, acquired) in released {
                me.bind(
                    body,
                    Binder::Clause(clause, 0),
                    acquired,
                    body.expr_span(clause),
                );
            }

            // A stream's parts carry its query's label (ADR-0066).
            let parts: Vec<_> = me.types.lexical().stream_parts().collect();
            for (n, query, _) in parts {
                me.bind(body, Binder::Stream(n), query, body.node_span(n));
            }

            // A template's names: an `{#each}` block's by its list, a
            // `{#match}` arm's by the block's subject. The list is an
            // expression (ADR-0345), labelled as any value is: until
            // 2026-10-15 it was text, public unless its first name was a
            // local's, so `{#each [key] as k}` rendered a secret unseen.
            let eaches: Vec<_> = me.types.lexical().each_blocks().collect();
            for (n, list, _) in eaches {
                me.bind(body, Binder::Each(n), list, body.node_span(n));
            }
            let arms: Vec<_> = me.types.lexical().template_arms().collect();
            for (n, subject) in arms {
                let Node::Branch { arm: Some(arm), .. } = body.node(n) else {
                    continue;
                };
                for i in 0..arm.bindings.len() {
                    me.bind(body, Binder::Arm(n, i), subject, body.node_span(n));
                }
            }

            // An event hands its handler what the control it came from was
            // shown.
            for x in &me.handled.clone() {
                for h in &x.handlers {
                    let Expr::Lambda { params, .. } = body.expr(h.at) else {
                        continue;
                    };
                    for (told, at) in me.hands_back(body, x, h) {
                        for event in patterns(body, params) {
                            me.carry(event, told.clone(), body.expr_span(at));
                        }
                    }
                }
            }

            // **An assigned binding carries what it is assigned** (ADR-0129),
            // and the conditions the assignment runs under: `if secret { x =
            // "a" }` makes `x` depend on `secret`. Until 2026-10-02 a binding
            // was labelled by its `let` alone, and `shown = "{token}"` left
            // `shown` public.
            me.conditions_of(body);
            for &id in &walk {
                let Expr::Binary {
                    op: BinOp::Assign,
                    lhs,
                    rhs,
                } = body.expr(id)
                else {
                    continue;
                };
                let mut target = *lhs;
                while let Expr::Field { base, .. } = body.expr(target) {
                    target = *base;
                }
                let Some(b) = me.types.lexical().binder(target) else {
                    continue;
                };
                let when = me.condition(id).map(|(l, _)| l.clone()).unwrap_or_default();
                me.bind(body, b, *rhs, body.expr_span(id));
                me.carry(b, when.clone(), body.expr_span(id));
                me.hold(
                    b,
                    Function {
                        chosen: when,
                        ..Function::default()
                    },
                );
            }

            if me.state() == before {
                break;
            }
        }
        me.forget();
        me
    }

    /// All that the rounds change. A label is what matters, not where a
    /// binding acquired it.
    fn state(&self) -> State {
        (
            self.bindings
                .iter()
                .map(|(b, (l, _))| (*b, l.clone()))
                .collect(),
            self.functions.clone(),
            self.conditions.values().map(|(l, _)| l.clone()).collect(),
        )
    }

    /// What was answered before the bindings last changed is asked again.
    fn forget(&self) {
        self.labelled.borrow_mut().clear();
        self.functioned.borrow_mut().clear();
    }

    /// **`binder` holds `value`**: its label, what its own type says of whose
    /// it is, and what calling it may do. `Got(k)` of a case declared
    /// `Got(Secret<Payments>)` binds a secret, whatever the label of the value
    /// it is taken out of.
    fn bind(&mut self, body: &Body, binder: Binder, value: ExprId, span: Span) {
        let label = self.label(body, value).join(&self.typed(binder));
        self.carry(binder, label, span);
        let function = self.function(body, value);
        self.hold(binder, function);
    }

    /// A binding may hold `function` too.
    fn hold(&mut self, binder: Binder, function: Function) {
        if function == Function::default() {
            return;
        }
        let held = self.functions.entry(binder).or_default();
        *held = held.join(&function);
    }

    /// **The parameters of each lambda a call is given** carry what the call
    /// may give it: the call's other arguments (ADR-0063), what the callee's
    /// own body gives it, and its own answer where that comes back.
    fn feed(&mut self, body: &Body, id: ExprId) {
        let Some(site) = self.site(body, id) else {
            return;
        };
        if !site
            .given
            .iter()
            .any(|g| matches!(body.expr(g.value), Expr::Lambda { .. }))
        {
            return;
        }
        for fed in self.fed(body, &site) {
            let Expr::Lambda { params, .. } = body.expr(site.given[fed.index].value) else {
                continue;
            };
            let others = fed
                .when
                .iter()
                .fold(Label::public(), |l, (told, _)| l.join(told));
            let mut function = Function {
                logs: fed.a_logger,
                ..Function::default()
            };
            for (i, g) in site.given.iter().enumerate() {
                if i != fed.index {
                    function = function.join(&self.function(body, g.value));
                }
            }
            let params = crate::values::lambda_params(body, params);
            for (at, p) in params.iter().enumerate() {
                let back = self.comes_back(&site, fed.index, at);
                let (mut label, mut held) = (others.clone(), function.clone());
                if back {
                    label = label.join(&fed.back.clone().unwrap_or_default());
                    held = held.join(&self.function(body, site.given[fed.index].value));
                }
                for (q, span) in bound_binders(body, *p) {
                    let b = Binder::Pattern(q);
                    let label = label.join(&self.typed(b));
                    self.carry(b, label, span);
                    self.hold(b, held.clone());
                }
            }
        }
    }

    /// **A binding carries `label` too.** Joined with what it carried, never
    /// put in its place, and where it first acquired one stays its origin.
    fn carry(&mut self, binder: Binder, label: Label, span: Span) {
        if label.is_public() {
            return;
        }
        self.bindings
            .entry(binder)
            .and_modify(|(held, _)| *held = held.join(&label))
            .or_insert((label, span));
    }

    /// What the type of a binding says of whose it is.
    fn typed(&self, binder: Binder) -> Label {
        self.types
            .binding(binder)
            .map(|t| self.sigs.label(t))
            .unwrap_or_default()
    }

    /// **The label of what a body makes** (ADR-0129): its value, the
    /// failure each `?` in it may return early, and what each `return` in it
    /// gives back, the `return`s of a function value aside (ADR-0252). Each
    /// early return joins the conditions it runs under: which value comes
    /// back is decided there. What calling its declaration carries. Until
    /// ADR-0252 a `return` inside a branch or a loop was left out, and a
    /// helper returning a secret early was public to its callers.
    pub fn value_of_body(&self, body: &Body) -> Label {
        self.made_by(body, body.root)
    }

    /// What the body `root`, a declaration's or a function value's, makes:
    /// its value and each it may leave with early. Until 2026-12-29 a function
    /// value was its last statement's alone.
    fn made_by(&self, body: &Body, root: ExprId) -> Label {
        ways_out(body, root)
            .into_iter()
            .fold(self.label(body, root), |acc, (at, value)| {
                let l = acc.join(&self.label(body, value));
                match self.condition(at) {
                    Some((c, _)) => l.join(c),
                    None => l,
                }
            })
    }

    /// The conditions `id` runs under, and the first that contributed.
    pub fn condition(&self, at: impl Into<At>) -> Option<&(Label, ExprId)> {
        self.conditions
            .get(&at.into())
            .filter(|(l, _)| !l.is_public())
    }

    /// Who gave `value` the restriction `of`, where another body did: the use
    /// that gave the parameter it names, or what put it in the signal.
    pub fn giver(&self, body: &Body, value: ExprId, of: &Restriction) -> Option<&By> {
        body.walk_from(value).into_iter().find_map(|e| {
            match self.types.lexical().binder(e) {
                Some(Binder::Param(i)) => return self.used?.props.get(&i)?.by(of),
                Some(Binder::Pattern(p)) => {
                    let mut handlers = self.handlers.keys();
                    let handler = handlers.find(|h| {
                        matches!(body.expr(**h), Expr::Lambda { params, .. } if patterns(body, params).contains(&Binder::Pattern(p)))
                    })?;
                    return self.hander(*handler, of, |h| &h.value);
                }
                _ => {}
            }
            let signal = self.signal_at(body, e)?;
            let mut held = self.summaries?.held(self.def?, signal);
            held.find_map(|told| told.by(of))
        })
    }

    /// Who shows this view only where a value restricted to `to` says so.
    fn shower(&self, to: &Restriction) -> Option<&By> {
        self.used?.shown.by(to)
    }

    /// **Which other body decides that `at` runs**, by a value restricted to
    /// `to`, and what it decides: one that shows this view, or one shown here
    /// whose controls raise the event.
    pub fn decider(&self, at: impl Into<At>, to: &Restriction) -> Option<(&By, &'static str)> {
        let (_, cause) = self.condition(at)?;
        let raises = self.hander(*cause, to, |h| &h.decided);
        let raises = raises.map(|by| (by, "what raises this event"));
        raises.or_else(|| Some((self.shower(to)?, "this")))
    }

    /// Whose control tells `handler` of a value restricted to `to`, where one
    /// that another body shows does.
    fn hander(
        &self,
        handler: ExprId,
        to: &Restriction,
        what: impl Fn(&Handed) -> &Told,
    ) -> Option<&By> {
        let (x, _) = self.handlers.get(&handler)?;
        let holds = &self.summaries?.holds;
        let held = &self.handled[*x].held;
        let shown = held.views.iter().chain(&held.pages);
        let mut handed = shown.flat_map(|v| holds.get(&v.is).into_iter().flatten());
        handed.find_map(|(_, h)| what(h).by(to))
    }

    /// Is `e` a module's signal?
    pub fn names_a_signal(&self, body: &Body, e: ExprId) -> bool {
        self.signal_at(body, e).is_some()
    }

    /// The module signal `e` names, where no binding here hides it.
    fn signal_at(&self, body: &Body, e: ExprId) -> Option<DefId> {
        if !matches!(body.expr(e), Expr::Name(_) | Expr::Field { .. })
            || !self.types.lexical().unbound_path(body, e)
        {
            return None;
        }
        let unit = self.sigs.unit_of(self.module)?;
        self.sigs
            .signal_named(unit, &crate::infer::path_of(body, e))
    }

    /// **The label of the module's signal `path` names**: the device's
    /// wherever it is read, for one the device keeps (track `device-store`,
    /// ADR-0366), and of what may have been put there. Until 2026-12-29 the
    /// second was public.
    fn signal(&self, path: &str) -> Option<Label> {
        let signal = self
            .sigs
            .signal_named(self.sigs.unit_of(self.module)?, path)?;
        let kept = self.sigs.signal_label(self.module, path);
        let held = self.summaries.zip(self.def).into_iter();
        let held = held.flat_map(|(s, def)| s.held(def, signal));
        Some(held.fold(kept.unwrap_or_default(), |l, t| l.join(&t.label())))
    }

    /// `label` as this body, `name`, gives it at `span`: each part of it by
    /// whoever gave it to this one, where another did.
    fn told(
        &self,
        name: &str,
        span: Span,
        label: &Label,
        from: impl Fn(&Restriction) -> Option<By>,
    ) -> Told {
        let Some(unit) = self.sigs.unit_of(self.module) else {
            return Told::default();
        };
        let part = |r: &Restriction| match from(r) {
            Some(by) => By {
                by_way_of: Some(name.to_string()),
                ..by
            },
            None => By {
                name: name.to_string(),
                unit,
                span: span.clone(),
                label: label.clone(),
                by_way_of: None,
            },
        };
        Told(label.restrictions().map(|r| (r.clone(), part(r))).collect())
    }

    /// **What this body puts in each module signal**: by an assignment or a
    /// `provide`, with what decides that it does.
    pub fn puts(&self, body: &Body, name: &str) -> Vec<(DefId, Told)> {
        let mut out = Vec::new();
        for id in body.walk() {
            let Expr::Binary {
                op: BinOp::Assign,
                lhs,
                rhs,
            } = body.expr(id)
            else {
                continue;
            };
            // `m.shared.name = e` puts `e` in the signal `m.shared`.
            let mut target = *lhs;
            let signal = loop {
                if let Some(signal) = self.signal_at(body, target) {
                    break Some(signal);
                }
                match body.expr(target) {
                    Expr::Field { base, .. } => target = *base,
                    _ => break None,
                }
            };
            let Some(signal) = signal else { continue };
            let put = self.label(body, *rhs);
            let given = |r: &Restriction| self.giver(body, *rhs, r).cloned();
            let mut told = self.told(name, body.expr_span(*rhs), &put, given);
            if let Some((decided, _)) = self.condition(id) {
                let shown = |r: &Restriction| self.shower(r).cloned();
                told.join(&self.told(name, body.expr_span(id), decided, shown));
            }
            out.push((signal, told));
        }
        out
    }

    /// **What each view this body's markup uses is given**: each prop's label,
    /// by the parameter it is given to, and what decides that it is shown.
    pub fn uses(&self, body: &Body, name: &str) -> Vec<(DefId, Use)> {
        let Some(unit) = self.sigs.unit_of(self.module) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let views = crate::signals::composed(self.sigs, unit, body).into_iter();
        let views = views.map(|(node, view, _, _)| (node, view));
        let slots = body.walk_markup(&body.markup()).into_iter();
        let slots = slots
            .filter(|n| matches!(body.node(*n), Node::Element { tag, .. } if tag == "slot"))
            .flat_map(|n| self.shows_at(body, n).into_iter().map(move |p| (n, p)))
            .map(|(n, Shown::View(def) | Shown::Page(def))| (n, def));
        for (node, view) in views.chain(slots) {
            let Node::Element { attrs, .. } = body.node(node) else {
                continue;
            };
            let names = self.sigs.by_def(view).map_or(&[][..], |s| &s.names);
            let mut used = Use::default();
            for a in attrs {
                let (AttrValue::Expr(e), Some(i)) =
                    (&a.value, names.iter().position(|n| *n == a.name))
                else {
                    continue;
                };
                let given = |r: &Restriction| self.giver(body, *e, r).cloned();
                let label = self.label(body, *e);
                let told = self.told(name, body.expr_span(*e), &label, given);
                used.props.insert(i, told);
            }
            if let Some((decided, _)) = self.condition(node) {
                let shown = |r: &Restriction| self.shower(r).cloned();
                used.shown = self.told(name, body.node_span(node), decided, shown);
            }
            out.push((view, used));
        }
        out
    }

    /// Finds this body's handlers, and the controls that raise their events.
    fn controls_of(&mut self, body: &Body) {
        let roots = body.markup();
        let shows = |n: NodeId| self.shows_at(body, n);
        let handled = crate::controls::handled(body, &roots, &shows);
        let offered = crate::controls::offered(body, &roots, &shows);
        for (x, on) in handled.iter().enumerate() {
            let each = on.handlers.iter().enumerate();
            self.handlers.extend(each.map(|(h, one)| (one.at, (x, h))));
        }
        (self.handled, self.offered) = (handled, offered);
    }

    /// The view that the element `n` names, or the pages a `<slot />` holds.
    fn shows_at(&self, body: &Body, n: NodeId) -> Vec<Shown> {
        let (Node::Element { tag, .. }, Some(unit)) =
            (body.node(n), self.sigs.unit_of(self.module))
        else {
            return Vec::new();
        };
        if tag == "slot" {
            let pages = self
                .summaries
                .zip(self.def)
                .and_then(|(s, def)| s.markup.slots.get(&def));
            let pages = pages.into_iter().flatten();
            return pages.map(|p| Shown::Page(*p)).collect();
        }
        let view = crate::signals::view_named(self.sigs, unit, tag);
        view.map(Shown::View).into_iter().collect()
    }

    /// **The ways an event of `kinds` is raised** in `held`, and in `page` in
    /// its slot. What another body's controls tell is told at `by`.
    fn ways(
        &self,
        body: &Body,
        held: &Held,
        page: Option<&Here<DefId>>,
        kinds: &[Kind],
        by: ExprId,
    ) -> Vec<Way> {
        let here = held.controls.iter().filter(|c| kinds.contains(&c.is));
        let mut out: Vec<Way> = here.map(|c| self.control(body, c, by)).collect();
        let Some(summaries) = self.summaries else {
            return out;
        };
        for shown in held.views.iter().chain(page) {
            for kind in kinds {
                let of = summaries.holds.get(&shown.is);
                let Some(handed) = of.and_then(|of| of.get(kind)) else {
                    continue;
                };
                let mut way = Way {
                    always: shown.always && summaries.markup.always.contains(&(shown.is, *kind)),
                    ..Way::default()
                };
                let told = |t: &Told| (t.label(), by, Some(shown.is));
                way.value.push(told(&handed.value));
                way.decided.extend(self.reached(shown.at));
                way.decided.push(told(&handed.decided));
                out.push(way);
            }
        }
        out
    }

    /// What the control `n` tells: what it was shown as a value, and what
    /// decides that it can be used, or what it may be changed to.
    fn control(&self, body: &Body, control: &Here<Kind>, by: ExprId) -> Way {
        let n = control.at;
        let mut out = Way {
            always: control.always,
            ..Way::default()
        };
        out.decided.extend(self.reached(n));
        let Node::Element {
            tag,
            attrs,
            children,
            ..
        } = body.node(n)
        else {
            return out;
        };
        out.decided.extend(self.uses_of(body, n, &[control.is]));
        for a in attrs {
            if let AttrValue::Expr(e) = a.value
                && a.name.strip_prefix("bind:").unwrap_or(&a.name) == "value"
            {
                out.value.push((self.label(body, e), e, None));
            }
        }
        // An option's text is its value where it states none.
        if tag == "option" && attrs.iter().all(|a| a.name != "value") {
            for c in body.walk_markup(children) {
                out.value.extend(self.reached(c));
                let text = body.node(c).exprs().into_iter();
                out.value
                    .extend(text.map(|(_, e)| (self.label(body, e), e, None)));
                for shown in self.shows_at(body, c) {
                    out.value.push((self.shown_by(shown), by, None));
                }
            }
        }
        // A `<select>` is changed to an option it has, and a list only
        // suggests a value.
        if control.is != Kind::Focus
            && let Some(offers) = self.offered.get(&n)
        {
            for option in self.ways(body, offers, None, &[Kind::Option], by) {
                out.value.extend(option.value);
                if tag == "select" {
                    out.decided.extend(option.decided);
                } else {
                    out.value.extend(option.decided);
                }
            }
        }
        out
    }

    /// What a view, and each view in it, may show of a module's signal. What
    /// else it shows it was given, by a prop.
    fn shown_by(&self, shown: Shown) -> Label {
        let (Shown::View(view) | Shown::Page(view)) = shown;
        let Some(summaries) = self.summaries else {
            return Label::public();
        };
        let mut label = Label::public();
        for v in summaries.markup.all_shown([view]) {
            for signal in summaries.markup.names.get(&v).into_iter().flatten() {
                label = label.join(&self.sigs.kept_label(*signal).unwrap_or_default());
                for told in summaries.held(v, *signal) {
                    label = label.join(&told.label());
                }
            }
        }
        label
    }

    /// What decides here that the node `n` is in the page.
    fn reached(&self, n: NodeId) -> Option<Part> {
        let (label, cause) = self.its_own(n)?;
        Some((label.clone(), *cause, None))
    }

    /// What the attributes of `n` say of its use, as each of `kinds`
    /// (`controls::decides_use`).
    fn uses_of(&self, body: &Body, n: NodeId, kinds: &[Kind]) -> Vec<Part> {
        let Node::Element { tag, attrs, .. } = body.node(n) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for a in attrs {
            if let AttrValue::Expr(e) = a.value
                && (kinds.iter()).any(|k| crate::controls::decides_use(tag, attrs, *k, &a.name))
            {
                out.push((self.label(body, e), e, None));
            }
        }
        out
    }

    /// **What tells `handler` by having raised its event**, besides what its
    /// element is under. One of the controls that may raise it is always
    /// there, or what decides each of them tells it. A layout shows one page
    /// at a time.
    fn raised(&self, body: &Body, handler: ExprId) -> Vec<(Label, ExprId)> {
        let Some((x, h)) = self.handlers.get(&handler) else {
            return Vec::new();
        };
        let x = &self.handled[*x];
        let raised = x.handlers[*h].raised;
        let mut out = self.own_uses(body, x, &x.handlers[*h]);
        for page in pages(&x.held) {
            for kinds in raised.by(x.kinds) {
                let ways = self.ways(body, &x.held, page, kinds, handler);
                if raised != Raised::Somehow && ways.iter().any(|w| w.always) {
                    break;
                }
                out.extend(ways.into_iter().flat_map(|w| w.decided));
            }
        }
        out.into_iter().map(|(l, e, _)| (l, e)).collect()
    }

    /// What the attributes of `x`, which `h` is on, say of its use. As a
    /// control it is changed, or no more than has the focus.
    fn own_uses(&self, body: &Body, x: &Handled, h: &Handler) -> Vec<Part> {
        match h.raised {
            Raised::ByChanging | Raised::Somehow => self.uses_of(body, x.at, &Kind::ALL),
            _ => self.uses_of(body, x.at, &[Kind::Focus]),
        }
    }

    /// **What the event given to `h`, a handler on `x`, hands back**: what the
    /// control that raised it was shown as its value, and which of those it
    /// may be. Until 2026-12-29 `<input value={me} on:blur={e =>
    /// place(e.value)}>` sent a reader's own value as nobody's.
    fn hands_back(&self, body: &Body, x: &Handled, h: &Handler) -> Vec<(Label, ExprId)> {
        // A press hands back where it was and a key which it was: the platform
        // declares each event, with its `value` where it has one.
        let declared = format!("{}.{}", crate::annotations::EVENTS_MODULE, h.event);
        let fields = self
            .sigs
            .by_path(&declared)
            .and_then(|s| s.params.first()?.as_ref()?.resolved()?.def_id())
            .and_then(|def| self.sigs.type_decl(def)?.record.as_ref());
        if fields.is_some_and(|f| f.iter().all(|(name, _)| name != "value")) {
            return Vec::new();
        }
        // Not what the handler is told already: what its element is under, and
        // what that says of its own use.
        let around = self.reached(x.at).into_iter();
        let around = around.chain(self.own_uses(body, x, h));
        let around = around.fold(Label::public(), |all, (l, ..)| all.join(&l));
        let kinds = h.raised.hands_back(x.kinds);
        let own = (x.held.controls.iter()).filter(|c| c.at == x.at && kinds.contains(&c.is));
        let ways = match h.raised {
            Raised::ByItself => own.map(|c| self.control(body, c, h.at)).collect(),
            _ => pages(&x.held)
                .into_iter()
                .flat_map(|page| self.ways(body, &x.held, page, kinds, h.at))
                .collect::<Vec<Way>>(),
        };
        let mut parts = Vec::new();
        for way in ways.into_iter().filter(|_| !kinds.is_empty()) {
            parts.extend(way.value);
            let decided = way.decided.into_iter();
            parts.extend(decided.filter(|(l, ..)| l.join(&around) != around));
        }
        parts.into_iter().map(|(l, e, _)| (l, e)).collect()
    }

    /// **What this body's controls tell an element around it**, by what each
    /// is (`Summaries::holds`).
    pub fn holds(&self, body: &Body, name: &str) -> BTreeMap<Kind, Handed> {
        let shows = |n: NodeId| self.shows_at(body, n);
        let held = Held::of(body, &body.markup(), &shows);
        let mut out = BTreeMap::new();
        for kind in Kind::ALL {
            let ways = self.ways(body, &held, None, &[kind], body.root);
            if ways.is_empty() {
                continue;
            }
            let mut handed = Handed::default();
            for way in ways {
                for part in &way.decided {
                    let told = self.part(body, name, kind, part, |h| &h.decided);
                    handed.decided.join(&told);
                    handed.value.join(&told);
                }
                for part in &way.value {
                    let told = self.part(body, name, kind, part, |h| &h.value);
                    handed.value.join(&told);
                }
            }
            out.insert(kind, handed);
        }
        out
    }

    /// One part of a way, as this body, `name`, tells it.
    fn part(
        &self,
        body: &Body,
        name: &str,
        kind: Kind,
        (label, at, of): &Part,
        what: impl Fn(&Handed) -> &Told,
    ) -> Told {
        let from = |r: &Restriction| match of {
            Some(def) => {
                let held = self.summaries?.holds.get(def)?.get(&kind)?;
                what(held).by(r).cloned()
            }
            None => self.giver(body, *at, r).cloned(),
        };
        self.told(name, body.expr_span(*at), label, from)
    }

    /// What calling the declaration `def` makes from its body, where a
    /// program-wide pass computed it.
    fn summary(&self, def: DefId) -> Label {
        self.summaries
            .and_then(|s| s.made.get(&def))
            .cloned()
            .unwrap_or_default()
    }

    /// Each expression's conditions, from the root down.
    fn conditions_of(&mut self, body: &Body) {
        let mut out = BTreeMap::new();
        self.under(body, body.root, &(Label::public(), body.root), &mut out);
        let shown = self.used.map(|u| u.shown.label()).unwrap_or_default();
        if shown.is_public() {
            self.conditions = out;
            return;
        }
        let all = out.iter();
        self.conditions = all
            .map(|(at, own)| (*at, deeper(&(shown.clone(), body.root), &own.0, own.1)))
            .collect();
        self.of_its_own = Some(out);
    }

    /// What decides here that `at` is reached: less what shows this view.
    fn its_own(&self, at: NodeId) -> Option<&Under> {
        let own = self.of_its_own.as_ref().unwrap_or(&self.conditions);
        own.get(&at.into())
    }

    /// **What each node of the markup is shown under**, its expressions and
    /// all it holds: what `under` says of an expression. A handler is in the
    /// page only where its element is, so that it ran tells what each block
    /// around it asked: an `{#if}`'s condition and each `{:else if}`'s before
    /// it, a `{#match}`'s subject, an `{#each}`'s list and a `<stream>`'s
    /// query. It runs only where nothing around it is `disabled` or `hidden`
    /// (`controls::switches`), and where something in the element raises its
    /// event (`Labels::raised`). Until 2026-12-29 none told its handlers
    /// anything.
    fn shown_under(
        &self,
        body: &Body,
        nodes: &[NodeId],
        pc: &Under,
        left: &mut Under,
        out: &mut BTreeMap<At, Under>,
    ) {
        let mut pc = pc.clone();
        for &n in nodes {
            out.insert(n.into(), deeper(&pc, &left.0, left.1));
            let node = body.node(n);
            // A handler last: an attribute written after it decides it too.
            let mut held = node.exprs();
            held.sort_by_key(|(at, _)| *at == crate::hir::Position::Handler);
            let mut inner = pc.clone();
            // What a switch leaves on, and what that is under.
            let mut spared: Option<(NodeId, Under)> = None;
            for (at, e) in held {
                // A `<details>` that is not open is pressed all the same.
                let mut cur = match (node, &spared) {
                    (Node::Element { tag, .. }, Some((_, under))) if tag == "details" => {
                        under.clone()
                    }
                    _ => inner.clone(),
                };
                if at == crate::hir::Position::Handler {
                    for (told, by) in self.raised(body, e) {
                        cur = deeper(&cur, &told, by);
                    }
                }
                cur = deeper(&cur, &left.0, left.1);
                let l = self.under(body, e, &cur, out);
                *left = deeper(left, &l.0, l.1);
                let told = self.label(body, e);
                match node {
                    // A view holds no handler here: its prop decides nothing.
                    Node::Element {
                        tag,
                        attrs,
                        children,
                        ..
                    } => {
                        let of =
                            |a: &&crate::hir::Attr| matches!(a.value, AttrValue::Expr(x) if x == e);
                        let named = attrs.iter().find(of).map_or("", |a| &a.name);
                        if tag != "stream" && !crate::controls::switches(named) {
                            continue;
                        }
                        let on = crate::controls::spared(body, tag, named, children);
                        spared = match (spared, on) {
                            (Some((c, under)), None) => Some((c, deeper(&under, &told, e))),
                            (None, Some(c)) => Some((c, inner.clone())),
                            (spared, _) => spared,
                        };
                        inner = deeper(&inner, &told, e);
                    }
                    Node::Block { .. } | Node::Branch { .. } => inner = deeper(&inner, &told, e),
                    Node::Text(_) | Node::Interpolation(_) => {}
                }
            }
            match node {
                Node::Element { tag, children, .. } => {
                    for &c in children {
                        // Shown until the query answers, whatever that is.
                        let waits = tag == "stream"
                            && matches!(body.node(c),
                                Node::Element { tag, .. } if tag == "placeholder");
                        let part = match &spared {
                            _ if waits => &pc,
                            Some((on, under)) if *on == c => under,
                            _ => &inner,
                        };
                        self.shown_under(body, &[c], part, left, out);
                    }
                }
                Node::Block { children, .. } => {
                    self.shown_under(body, children, &inner, left, out);
                }
                // What follows an `{:else if}` is shown by what it asked.
                Node::Branch { .. } => pc = inner,
                Node::Text(_) | Node::Interpolation(_) => {}
            }
        }
    }

    /// **What `id` and all it holds run under**, entered where `pc` is what
    /// decided it, and what it tells that `id` came to its end: the
    /// conditions of each `return` in it, and of each `?` with what was
    /// tried. Whatever is evaluated after `id` runs only where none of those
    /// was taken. Public where nothing in `id` leaves early.
    fn under(&self, body: &Body, id: ExprId, pc: &Under, out: &mut BTreeMap<At, Under>) -> Under {
        out.insert(id.into(), pc.clone());
        let mut left: Under = (Label::public(), id);
        let also = |left: &mut Under, more: &Under| *left = deeper(left, &more.0, more.1);
        match body.expr(id) {
            Expr::If { cond, then, els } => {
                also(&mut left, &self.under(body, *cond, pc, out));
                let inner = deeper(pc, &left.0, left.1);
                let inner = deeper(&inner, &self.label(body, *cond), *cond);
                also(&mut left, &self.under(body, *then, &inner, out));
                if let Some(e) = els {
                    also(&mut left, &self.under(body, *e, &inner, out));
                }
            }
            Expr::Match { scrutinee, arms } => {
                also(&mut left, &self.under(body, *scrutinee, pc, out));
                let inner = deeper(pc, &left.0, left.1);
                let inner = deeper(&inner, &self.label(body, *scrutinee), *scrutinee);
                for a in arms {
                    also(&mut left, &self.under(body, a.body, &inner, out));
                }
            }
            // A turn runs only where no turn before it left: what leaving
            // the body tells, its own beginning is under too. Once more is
            // enough, since that adds nothing the first pass did not find.
            Expr::For {
                iterable, body: b, ..
            } => {
                also(&mut left, &self.under(body, *iterable, pc, out));
                let inner = deeper(pc, &left.0, left.1);
                let inner = deeper(&inner, &self.label(body, *iterable), *iterable);
                let turn = self.under(body, *b, &inner, out);
                if !turn.0.flows_into(&inner.0) {
                    let next = deeper(&inner, &turn.0, turn.1);
                    self.under(body, *b, &next, out);
                }
                also(&mut left, &turn);
            }
            Expr::Binary {
                op: BinOp::And | BinOp::Or,
                lhs,
                rhs,
            } => {
                also(&mut left, &self.under(body, *lhs, pc, out));
                let inner = deeper(pc, &left.0, left.1);
                let inner = deeper(&inner, &self.label(body, *lhs), *lhs);
                also(&mut left, &self.under(body, *rhs, &inner, out));
            }
            // A statement after one that may leave runs only if it did not:
            // the rest of the block depends on what decided it.
            Expr::Block { stmts } => {
                for (i, s) in stmts.iter().enumerate() {
                    let cur = deeper(pc, &left.0, left.1);
                    also(&mut left, &self.under(body, *s, &cur, out));
                    // `return e` is two statements: it leaves once `e` is
                    // made, or at once where nothing follows it.
                    let bare = is_return(body, *s) && i + 1 == stmts.len();
                    if bare || (i > 0 && is_return(body, stmts[i - 1])) {
                        also(&mut left, &cur);
                    }
                }
            }
            Expr::Try { value } => {
                also(&mut left, &self.under(body, *value, pc, out));
                also(&mut left, pc);
                left = deeper(&left, &self.label(body, *value), *value);
            }
            Expr::Template { roots, .. } => {
                self.shown_under(body, roots, pc, &mut left, out);
            }
            // What leaves a function value leaves it alone.
            Expr::Lambda { .. } => {
                for c in body.children(id) {
                    self.under(body, c, pc, out);
                }
            }
            // A lambda given to a call runs as often as, and when, the call's
            // other arguments say: its body depends on them, as its
            // parameters do (ADR-0063). And as the callee's own body says, and
            // as what it answered the time before does, where the callee can
            // read that (`fed`).
            _ => {
                let site = self.site(body, id);
                let given: Vec<ExprId> = site
                    .iter()
                    .flat_map(|s| &s.given)
                    .map(|g| g.value)
                    .filter(|v| matches!(body.expr(*v), Expr::Lambda { .. }))
                    .collect();
                for c in body.children(id) {
                    if !given.contains(&c) {
                        let cur = deeper(pc, &left.0, left.1);
                        also(&mut left, &self.under(body, c, &cur, out));
                    }
                }
                let Some(site) = site.filter(|_| !given.is_empty()) else {
                    return left;
                };
                for fed in self.fed(body, &site) {
                    let lambda = site.given[fed.index].value;
                    if !given.contains(&lambda) {
                        continue;
                    }
                    let mut inner = deeper(pc, &left.0, left.1);
                    for (told, cause) in &fed.when {
                        inner = deeper(&inner, told, *cause);
                    }
                    if self.decides(&site, fed.index) {
                        inner = deeper(&inner, &fed.back.unwrap_or_default(), lambda);
                    }
                    self.under(body, lambda, &inner, out);
                }
            }
        }
        left
    }

    /// The call `id` is, where it is one.
    fn site(&self, body: &Body, id: ExprId) -> Option<Site<'a>> {
        // A record's field is read, and what it holds is called.
        let callee = |e: ExprId| match self.types.callee(body, e) {
            Some(sig) if !sig.is_field() => Callee::Declared(sig),
            _ => Callee::Value(e),
        };
        let site = |named, callee, given, called| {
            Some(Site {
                at: id,
                named,
                callee,
                given,
                called,
            })
        };
        let first = |value| {
            vec![Given {
                value,
                parameter: Some(0),
            }]
        };
        match body.expr(id) {
            Expr::Call { callee: c, .. } => site(*c, callee(*c), self.given(body, id), true),
            Expr::Binary {
                op: BinOp::Pipe,
                lhs,
                rhs,
            } if !matches!(body.expr(*rhs), Expr::Call { .. }) => {
                site(*rhs, callee(*rhs), first(*lhs), true)
            }
            // `use memo = e` has a name there too, and asks nobody.
            Expr::Keyword {
                keyword,
                modifiers,
                args,
                ..
            } if asks_a_declaration(keyword) => {
                let sig = self.declaration_named(modifiers.first()?)?;
                let given = args
                    .iter()
                    .enumerate()
                    .map(|(i, value)| Given {
                        value: *value,
                        parameter: Some(i),
                    })
                    .collect();
                site(id, Callee::Declared(sig), given, false)
            }
            Expr::Field { base, .. } if !self.callees.contains(&id) => {
                match self.types.member_read(body, id) {
                    Some(crate::infer::MemberRead::Member(Some(sig))) if !sig.is_field() => {
                        site(id, Callee::Declared(sig), first(*base), true)
                    }
                    _ => None,
                }
            }
            _ => None,
        }
    }

    /// **Each value a call is given**, to the parameter it is given to: a
    /// piped value or a method's receiver first, then its arguments, a named
    /// one to the parameter of its name (ADR-0081). A function a record holds
    /// is called with its arguments alone.
    fn given(&self, body: &Body, call: ExprId) -> Vec<Given> {
        let Expr::Call { callee, args } = body.expr(call) else {
            return Vec::new();
        };
        let sig = self.types.callee(body, *callee);
        let receiver = match body.expr(*callee) {
            Expr::Field { base, .. }
                if sig.is_some_and(|s| !s.is_field())
                    && self.declared_at(body, *callee).is_none() =>
            {
                Some(*base)
            }
            _ => None,
        };
        let first = self.piped.get(&call).copied().or(receiver);
        let written: Vec<Option<&str>> = args.iter().map(|a| a.name.as_deref()).collect();
        let order = sig.and_then(|sig| {
            crate::signatures::arrange(&sig.names, usize::from(first.is_some()), &written).ok()
        });
        let argument = |(i, a): (usize, &crate::hir::Arg)| Given {
            value: a.value,
            parameter: order.as_ref().map(|o| o[i]),
        };
        first
            .map(|value| Given {
                value,
                parameter: Some(0),
            })
            .into_iter()
            .chain(args.iter().enumerate().map(argument))
            .collect()
    }

    /// The function type the parameter of `site`'s callee states for the value
    /// at `index`: its parameters, and its answer last.
    fn taken_as<'s>(&self, site: &Site<'s>, index: usize) -> Option<&'s [ResolvedType]> {
        let Callee::Declared(sig) = site.callee else {
            return None;
        };
        sig.params
            .get(site.given[index].parameter?)?
            .as_ref()?
            .resolved()
            .filter(|t| t.as_builtin() == Some(Builtin::Function))
            .map(|t| t.args())
    }

    /// **May what the function at `index` answers decide whether it is called
    /// again?** `List.find` stops where its function says `true`. A callee that
    /// takes `fn(T) -> U` for any `U` cannot look at the answer, so `List.map`
    /// calls it once an item whatever it makes; and `()` says nothing.
    fn decides(&self, site: &Site<'_>, index: usize) -> bool {
        let answer = self.taken_as(site, index).and_then(|t| t.last());
        !answer.is_some_and(|t| {
            t.type_parameter().is_some() || t.as_primitive() == Some(Primitive::Unit)
        })
    }

    /// **May the function at `index` be given its own answer, as its parameter
    /// at `parameter`?** Whatever the callee may read, it may give back. One it
    /// cannot read, `fn(U, T) -> U`'s, goes only where a `U` does: `List.fold`
    /// gives each answer to the next turn.
    fn comes_back(&self, site: &Site<'_>, index: usize, parameter: usize) -> bool {
        if self.decides(site, index) {
            return true;
        }
        let Some(types) = self.taken_as(site, index) else {
            return true;
        };
        let (Some(answer), Some(taken)) = (types.last(), types.get(parameter)) else {
            return true;
        };
        answer.type_parameter().is_some() && mentions(taken, answer)
    }

    /// What calling the callee of `site` may do.
    fn called(&self, body: &Body, site: &Site<'_>) -> Function {
        match site.callee {
            Callee::Declared(sig) => self.declared(sig),
            Callee::Value(value) => self.function(body, value),
        }
    }

    /// What calling a declaration may do: what its row says and what its body
    /// does. What it calls of its own parameters is its callers' to give; what
    /// it calls from around it, this body holds or was given.
    fn declared(&self, sig: &Signature) -> Function {
        let done = self
            .summaries
            .and_then(|s| s.calls.get(&sig.definition))
            .cloned()
            .unwrap_or_default();
        Function {
            logs: done.logs || sig.effects.iter().any(|e| is_public_log(e)),
            given: done.around,
            around: done.around && self.nested,
            ..done
        }
    }

    /// **What each function a call is given may be given by it**, and what
    /// decides that it is called. A callee may give one function's answer to
    /// another, and a function answers what it makes of what it is given.
    fn fed(&self, body: &Body, site: &Site<'_>) -> Vec<Fed> {
        let given = &site.given;
        let functions: Vec<bool> = given
            .iter()
            .map(|g| self.may_hold_a_function(body, g.value))
            .collect();
        if !functions.contains(&true) {
            return Vec::new();
        }
        let callee = self.called(body, site);
        let hands = callee.hands;
        let gives: Vec<Function> = given.iter().map(|g| self.function(body, g.value)).collect();
        let mut answers: Vec<Label> = given.iter().map(|g| self.label(body, g.value)).collect();
        // A lambda's own label has what its parameters carry; one named says
        // only what its body makes.
        for _ in given {
            for i in 0..given.len() {
                if functions[i] && !matches!(body.expr(given[i].value), Expr::Lambda { .. }) {
                    answers[i] = answers
                        .iter()
                        .fold(answers[i].join(&hands), |l, a| l.join(a));
                }
            }
        }
        (0..given.len())
            .filter(|i| functions[*i])
            .map(|index| Fed {
                index,
                when: (0..given.len())
                    .filter(|i| *i != index)
                    .map(|i| (answers[i].join(&gives[i].hands), given[i].value))
                    .chain(std::iter::once((hands.clone(), site.named)))
                    .filter(|(l, _)| !l.is_public())
                    .collect(),
                back: Some(answers[index].clone())
                    .filter(|l| !l.is_public() && self.returns_to_it(site, index)),
                a_logger: callee.hands_a_logger
                    || (0..given.len()).any(|i| i != index && gives[i].hands_a_logger),
            })
            .collect()
    }

    /// Does the answer of the function at `index` come back to it at all?
    fn returns_to_it(&self, site: &Site<'_>, index: usize) -> bool {
        let parameters = self.taken_as(site, index).map_or(1, |t| t.len() - 1);
        self.decides(site, index) || (0..parameters).any(|p| self.comes_back(site, index, p))
    }

    fn may_hold_a_function(&self, body: &Body, id: ExprId) -> bool {
        self.types
            .of(body, id)
            .is_none_or(|t| holds_a_function(self.sigs, &t, &mut BTreeSet::new()))
    }

    /// **What calling `id`'s value may do**: the function named, a lambda by
    /// what its body does and answers, and anything made of either by what it
    /// is made of. A value whose type holds no function does nothing.
    fn function(&self, body: &Body, id: ExprId) -> Function {
        if let Some(known) = self.functioned.borrow().get(&id) {
            return known.clone();
        }
        let found = if self.may_hold_a_function(body, id) {
            self.function_of(body, id)
        } else {
            Function::default()
        };
        self.functioned.borrow_mut().insert(id, found.clone());
        found
    }

    fn function_of(&self, body: &Body, id: ExprId) -> Function {
        let any = |values: &mut dyn Iterator<Item = ExprId>| {
            values.fold(Function::default(), |f, v| f.join(&self.function(body, v)))
        };
        let chosen_by = |f: Function, by: ExprId| Function {
            chosen: f.chosen.join(&self.label(body, by)),
            ..f
        };
        if let Some(site) = self.site(body, id) {
            let done = self.called(body, &site);
            let answered = match site.callee {
                Callee::Declared(sig) => self
                    .summaries
                    .and_then(|s| s.answers.get(&sig.definition))
                    .map(|f| Function {
                        given: f.around,
                        around: f.around && self.nested,
                        ..f.clone()
                    })
                    .unwrap_or_default(),
                Callee::Value(_) => done.clone(),
            };
            // It may have been made of anything the call was given.
            let label = self.label(body, id);
            return any(&mut site.given.iter().map(|g| g.value))
                .join(&answered)
                .join(&Function {
                    hands: done.hands.join(&label),
                    chosen: label,
                    ..Function::default()
                });
        }
        match body.expr(id) {
            Expr::Name(_) => match self.types.lexical().binder(id) {
                Some(b) => self.functions.get(&b).cloned().unwrap_or_default(),
                None => self
                    .declared_at(body, id)
                    .map(|sig| self.declared(sig))
                    .unwrap_or_default(),
            },
            Expr::Field { base, .. } => match self.declared_at(body, id) {
                Some(sig) => self.declared(sig),
                None => self.function(body, *base),
            },
            Expr::Lambda { body: inner, .. } => {
                self.does(body, *inner).join(&self.answers(body, *inner))
            }
            Expr::If { cond, then, els } => {
                chosen_by(any(&mut std::iter::once(*then).chain(*els)), *cond)
            }
            Expr::Match { scrutinee, arms } => {
                chosen_by(any(&mut arms.iter().map(|a| a.body)), *scrutinee)
            }
            Expr::Block { stmts } => any(&mut stmts.last().copied().into_iter()),
            Expr::Record { fields, .. } => any(&mut fields.iter().map(|f| f.value)),
            Expr::List { items } => any(&mut items.iter().copied()),
            Expr::Cast { value, .. } | Expr::Try { value } => self.function(body, *value),
            Expr::Binary {
                op: BinOp::Pipe,
                rhs,
                ..
            } => self.function(body, *rhs),
            Expr::Keyword { args, block, .. } => any(&mut args.iter().copied().chain(*block)),
            _ => Function::default(),
        }
    }

    /// The function the body `root` may answer: its value, or what it leaves
    /// with early.
    pub fn answers(&self, body: &Body, root: ExprId) -> Function {
        ways_out(body, root)
            .into_iter()
            .fold(self.function(body, root), |f, (_, value)| {
                f.join(&self.function(body, value))
            })
    }

    /// **What evaluating `root` may do**, by the calls in it: whether one may
    /// write to a public log, or is given a function that may, and what each
    /// gives a function this body was given. A lambda's calls are its own body's
    /// too: whoever makes one may call it.
    pub fn does(&self, body: &Body, root: ExprId) -> Function {
        let mut out = Function::default();
        for id in body.walk_from(root) {
            let Some(site) = self.site(body, id) else {
                continue;
            };
            let callee = self.called(body, &site);
            let values: Vec<(ExprId, Function)> = site
                .given
                .iter()
                .map(|g| (g.value, self.function(body, g.value)))
                .collect();
            let told = |l: Label| match self.condition(site.at) {
                Some((c, _)) => l.join(c),
                None => l,
            };
            out.logs |= callee.logs || values.iter().any(|(_, f)| f.logs);
            if callee.given {
                out.given = true;
                out.around |= callee.around;
                out.hands_a_logger |= callee.hands_a_logger || values.iter().any(|(_, f)| f.logs);
                let hands = values
                    .iter()
                    .fold(callee.hands.join(&callee.chosen), |l, (v, _)| {
                        l.join(&self.label(body, *v))
                    });
                out.hands = out.hands.join(&told(hands));
            }
            // Passed on, for the callee to call. A lambda written here is read
            // where its own calls are.
            let passed: Vec<usize> = values
                .iter()
                .enumerate()
                .filter(|(_, (v, f))| f.given && !matches!(body.expr(*v), Expr::Lambda { .. }))
                .map(|(i, _)| i)
                .collect();
            if passed.is_empty() {
                continue;
            }
            for fed in self.fed(body, &site) {
                if !passed.contains(&fed.index) {
                    continue;
                }
                let function = &values[fed.index].1;
                out.given = true;
                out.around |= function.around;
                out.hands_a_logger |= fed.a_logger
                    || values
                        .iter()
                        .enumerate()
                        .any(|(i, (_, f))| i != fed.index && f.logs);
                let hands = fed
                    .when
                    .iter()
                    .map(|(l, _)| l)
                    .chain(&fed.back)
                    .fold(function.chosen.clone(), |l, told| l.join(told));
                out.hands = out.hands.join(&told(hands));
            }
        }
        out
    }

    /// **Everything a public log is told by the calls in this body.** A call
    /// of a function that writes to one gives it what the call is given, and
    /// so does handing such a function to another, beside the values it may be
    /// called with: `List.map(tokens, show)`; and so does a function that gives
    /// away what it holds, where what it may be given logs. A lambda written in
    /// place is read inside, where its own calls are.
    pub fn sinks(&self, body: &Body) -> Vec<Sink> {
        let mut out = Vec::new();
        for id in body.walk() {
            let Some(site) = self.site(body, id) else {
                continue;
            };
            let callee = self.called(body, &site);
            if callee.logs {
                out.push(Sink {
                    at: id,
                    names: site.named,
                    reaching: site
                        .given
                        .iter()
                        .map(|g| (g.value, self.reaching(body, &site, g)))
                        .chain(std::iter::once((site.named, callee.chosen.clone())))
                        .collect(),
                    handed: None,
                });
            }
            for fed in self.fed(body, &site) {
                let value = site.given[fed.index].value;
                if matches!(body.expr(value), Expr::Lambda { .. }) {
                    continue;
                }
                let function = self.function(body, value);
                if fed.a_logger {
                    // It gives what it holds to one that logs.
                    out.push(Sink {
                        at: id,
                        names: value,
                        reaching: vec![(value, function.hands.clone())],
                        handed: None,
                    });
                }
                if !function.logs {
                    continue;
                }
                let mut reaching: Vec<(ExprId, Label)> = fed
                    .when
                    .into_iter()
                    .filter(|(_, by)| *by != site.named)
                    .map(|(l, by)| (by, l))
                    .collect();
                reaching.extend(fed.back.map(|l| (value, l)));
                reaching.push((value, function.chosen));
                out.push(Sink {
                    at: id,
                    names: value,
                    reaching,
                    handed: Some((site.named, callee.hands.clone())),
                });
            }
        }
        for Named { at, sig, event } in self.named_handlers(body) {
            if self.declared(sig).logs {
                let given = event.into_iter();
                out.push(Sink {
                    at,
                    names: at,
                    reaching: given
                        .map(|(e, l)| (e, self.let_through(sig, true, 0, l)))
                        .collect(),
                    handed: None,
                });
            }
        }
        out
    }

    /// Each function or command this body's markup names as a handler.
    pub fn named_handlers(&self, body: &Body) -> Vec<Named<'a>> {
        let mut out = Vec::new();
        for id in body.walk() {
            let Expr::Template { roots, .. } = body.expr(id) else {
                continue;
            };
            for n in body.walk_markup(roots) {
                for (at, e) in body.node(n).exprs() {
                    if at == crate::hir::Position::Handler
                        && let Some(sig) = self.types.named_handler(body, e)
                    {
                        let event = self.event_given(body, e);
                        out.push(Named { at: e, sig, event });
                    }
                }
            }
        }
        out
    }

    /// What the event given to `handler` hands back.
    fn event_given(&self, body: &Body, handler: ExprId) -> Vec<(ExprId, Label)> {
        let Some((x, h)) = self.handlers.get(&handler) else {
            return Vec::new();
        };
        let x = &self.handled[*x];
        let told = self.hands_back(body, x, &x.handlers[*h]).into_iter();
        told.map(|(label, at)| (at, label)).collect()
    }

    /// What `given` tells a public log that `site`'s callee writes to. A
    /// function whose row says it logs publicly is given nothing private: its
    /// row is its promise. Where only the body says so, what the body lets
    /// reach the log, less what the parameter's own type states, which the
    /// body answers for.
    fn reaching(&self, body: &Body, site: &Site<'_>, given: &Given) -> Label {
        let label = self.label(body, given.value);
        let (Callee::Declared(sig), Some(_), Some(at)) =
            (site.callee, self.summaries, given.parameter)
        else {
            return label;
        };
        self.let_through(sig, site.called, at, label)
    }

    /// What a public log that `sig` writes to is told of a value labelled
    /// `label`, given to the parameter `at`.
    fn let_through(&self, sig: &Signature, called: bool, at: usize, label: Label) -> Label {
        if called && sig.effects.iter().any(|e| is_public_log(e)) {
            return label;
        }
        if !self
            .summaries
            .and_then(|s| s.reach.get(&sig.definition))
            .is_some_and(|r| r.contains(&at))
        {
            return Label::public();
        }
        let stated = sig
            .params
            .get(at)
            .and_then(|p| p.as_ref())
            .and_then(TypeResolution::resolved)
            .map(|t| self.sigs.label(t))
            .unwrap_or_default();
        label.beyond(&stated)
    }

    /// A declaration by its bare name, WITHIN THIS MODULE AND ITS IMPORTS.
    ///
    /// `query Cart(session)` names `Cart`, not `cart.queries.Cart` — the
    /// dependency is on the declaration, and the module it lives in is what
    /// the import resolved.
    ///
    /// It used to search every module in the program, returning `None` on
    /// ambiguity. Unique-or-nothing is safer than picking one, but it still
    /// answered with a declaration from a module this unit never imported —
    /// and a unique wrong answer is harder to notice than a contested one.
    /// Classified `forbidden` in `last-segment-audit.txt` and repaired here.
    ///
    /// The qualified path is tried first, because a module's own declaration
    /// is what an unqualified name means inside it.
    /// Asked of an expression through [`Labels::declared_at`].
    fn declaration_named(&self, name: &str) -> Option<&'a Signature> {
        self.sigs.in_module(self.module, name)
    }

    /// The declaration `id` names, by its name or its path. A path that begins
    /// at a binding is a read of that binding's value: in module `t`, where `t`
    /// is also a parameter, `t.with_it` is no path. Until 2026-12-29 it was one
    /// here, and what the parameter held was given to nothing.
    fn declared_at(&self, body: &Body, id: ExprId) -> Option<&'a Signature> {
        match body.expr(id) {
            Expr::Name(_) | Expr::Field { .. } if self.types.lexical().unbound_path(body, id) => {
                self.declaration_named(&crate::infer::path_of(body, id))
            }
            _ => None,
        }
    }

    /// Where the binding a name means where `use_` writes it acquired its
    /// label, for the diagnostic's origin span.
    pub fn origin(&self, use_: ExprId) -> Option<&(Label, Span)> {
        self.bindings.get(&self.types.lexical().binder(use_)?)
    }

    /// The label of a value.
    ///
    /// Every construct that can carry a value forward joins the labels of what
    /// it carries. A restriction is never dropped, so this errs toward saying a
    /// value is private.
    pub fn label(&self, body: &Body, id: ExprId) -> Label {
        if let Some(known) = self.labelled.borrow().get(&id) {
            return known.clone();
        }
        let found = self.label_of(body, id);
        self.labelled.borrow_mut().insert(id, found.clone());
        found
    }

    fn label_of(&self, body: &Body, id: ExprId) -> Label {
        match body.expr(id) {
            // The binding the name means here (ADR-0063). A declaration
            // named as a value is labelled by what calling it makes, as a
            // lambda is by its body (ADR-0079): `let f = secrets.payments`
            // holds a secret's source. Until 2026-09-26 it was public, and
            // `f()` was too.
            Expr::Name(n) => match self.types.lexical().binder(id) {
                Some(b) => self
                    .bindings
                    .get(&b)
                    .map(|(l, _)| l.clone())
                    .unwrap_or_else(Label::public),
                None => self
                    .declaration_named(n)
                    .map(|s| s.label.join(&self.summary(s.definition)))
                    .or_else(|| self.signal(n))
                    .unwrap_or_else(Label::public),
            },

            // A field of a secret record is secret. The record's own label is
            // the floor; a field with its own declared label joins on top.
            Expr::Field { base, .. } => {
                // A module's signal has the same label through its qualified
                // path. A lexical record with that prefix keeps its own value.
                if self.types.lexical().unbound_path(body, id)
                    && let Some(label) = self.signal(&crate::infer::path_of(body, id))
                {
                    return label;
                }
                // `secrets.payments` named as a value: a declaration, as a
                // name is (ADR-0079).
                if let Some(sig) = self.declared_at(body, id) {
                    return sig.label.join(&self.summary(sig.definition));
                }
                let mut l = self.label(body, *base);
                // A member function read as a field is a call (ADR-0048), and
                // carries what its body makes (ADR-0129). Read as every
                // analysis reads a member (ADR-0351, the generic-effects
                // track): through a generic call's result too, whose type was
                // the callee's `T` here, so a secret a member gave was public.
                if let Some(crate::infer::MemberRead::Member(Some(sig))) =
                    self.types.member_read(body, id)
                {
                    l = l.join(&sig.label).join(&self.summary(sig.definition));
                }
                l
            }

            Expr::Call { callee, args } => {
                match self.types.callee(body, *callee).filter(|s| !s.is_field()) {
                    // Declared: its return label is the contract, joined with
                    // what it is given (ADR-0085). A parameter declared with a
                    // label of its own, `key: Secret<Payments>`, receives the
                    // value by that contract, and the declaration says what
                    // comes out: a receipt, not the key. Any other parameter
                    // says nothing about labels, and what the call makes
                    // carries what it was given, as the charter's data flow
                    // asks (§7.8). Until 2026-09-26 only an argument that
                    // brought in a type parameter the result mentions was
                    // carried (ADR-0064), so `String.trim` over a secret
                    // string made a public one.
                    Some(sig) => {
                        // What its body makes, beside what its signature
                        // says (ADR-0129): a helper returning a secret it read
                        // in a `String` returns a secret.
                        let mut l = sig.label.join(&self.summary(sig.definition));
                        // Each argument, to the parameter it is given to. A
                        // call whose names do not arrange is PW0617's, and
                        // carries every argument's label meanwhile.
                        // Each argument carries its label into the result,
                        // whatever its parameter states, less a secret the
                        // parameter states (ADR-0129). A partition says whose
                        // a value is, and what is made from a session's id is
                        // that session's; a secret a parameter states is a
                        // key the call uses. Until 2026-10-02 any parameter
                        // stating a label kept it out (ADR-0085), so
                        // `Carts.current(s)` was public, and a body could
                        // return the secret it was given.
                        for g in self.given(body, id) {
                            let stated = g
                                .parameter
                                .and_then(|p| sig.params.get(p)?.as_ref()?.resolved())
                                .map(|t| self.sigs.label(t))
                                .unwrap_or_default();
                            l = l.join(&self.label(body, g.value).given_to(&stated));
                        }
                        l
                    }
                    // Undeclared: conservative. A call whose contract this
                    // program does not state carries whatever went into it,
                    // which is what stops `wrap(token)` from laundering: its
                    // arguments, a piped value, and a method call's receiver.
                    // The callee was left out until 2026-09-26: `f()`, where `f`
                    // holds `secrets.payments`, and `b.f()` through a record
                    // field holding it, made a public value (ADR-0079). A
                    // method call's callee, `tokens.get`, carries its
                    // receiver's label, which ADR-0064 joined by hand.
                    None => args
                        .iter()
                        .map(|a| a.value)
                        .chain(self.piped.get(&id).copied())
                        .chain(std::iter::once(*callee))
                        .fold(Label::public(), |acc, v| acc.join(&self.label(body, v))),
                }
            }

            // Branch join, per charter §7.8: union, not max. And the
            // condition (ADR-0129): which branch was taken is in the value,
            // so `if secret { "a" } else { "b" }` tells what `secret` is.
            Expr::If { cond, then, els } => {
                let l = self.label(body, *then).join(&self.label(body, *cond));
                match els {
                    Some(e) => l.join(&self.label(body, *e)),
                    None => l,
                }
            }
            Expr::Match { scrutinee, arms } => {
                arms.iter().fold(self.label(body, *scrutinee), |acc, a| {
                    acc.join(&self.label(body, a.body))
                })
            }

            // `x |> f(..)` is the call, with `x` its first argument: labelled
            // as the call labels what it is given (ADR-0085), so a secret
            // piped to a parameter declared to receive it keeps the call's
            // contract, as it does passed in place.
            Expr::Binary {
                op: crate::hir::BinOp::Pipe,
                rhs,
                ..
            } if matches!(body.expr(*rhs), Expr::Call { .. }) => self.label(body, *rhs),
            Expr::Binary { lhs, rhs, .. } => self.label(body, *lhs).join(&self.label(body, *rhs)),
            Expr::Unary { operand, .. } => self.label(body, *operand),

            // A string carrying a secret in a hole IS the secret.
            Expr::Interpolated { parts, .. } => parts
                .iter()
                .fold(Label::public(), |acc, p| acc.join(&self.label(body, *p))),

            // Aggregates carry what is put into them.
            Expr::Record { fields, .. } => fields.iter().fold(Label::public(), |acc, f| {
                acc.join(&self.label(body, f.value))
            }),
            Expr::List { items } => items
                .iter()
                .fold(Label::public(), |acc, i| acc.join(&self.label(body, *i))),

            // A block's value is its last statement's.
            Expr::Block { stmts } => stmts
                .last()
                .map(|s| self.label(body, *s))
                .unwrap_or_else(Label::public),

            Expr::Cast { value, .. } => self.label(body, *value),
            // A function is labelled by what it computes: `t => "{t}"`,
            // mapped over secrets, makes secrets (ADR-0064). What it returns
            // early, and what decided that it did, among it.
            Expr::Lambda { body: inner, .. } => self.made_by(body, *inner),
            // The success value carries what the whole value carried.
            Expr::Try { value } => self.label(body, *value),

            // `query Cart(session)` DECLARES a dependency. The query runs at
            // its own placement, so its effects are not this body's — but its
            // result is this body's value, so its LABEL is. Splitting those
            // two is the whole point of the declaration: a page may depend on
            // a session-scoped query without itself reaching the database.
            //
            // Read as a call (ADR-0129): what the declaration's body makes,
            // and what each argument carries in.
            Expr::Keyword {
                keyword,
                modifiers,
                args,
                ..
            } if matches!(
                keyword.as_str(),
                "query" | "command" | "subscription" | "subscribe"
            ) =>
            {
                let Some(sig) = modifiers
                    .first()
                    .and_then(|name| self.declaration_named(name))
                else {
                    return Label::public();
                };
                let mut l = sig.label.join(&self.summary(sig.definition));
                for (i, value) in args.iter().enumerate() {
                    let stated = sig
                        .params
                        .get(i)
                        .and_then(|p| p.as_ref())
                        .and_then(crate::resolved::TypeResolution::resolved)
                        .map(|t| self.sigs.label(t))
                        .unwrap_or_default();
                    l = l.join(&self.label(body, *value).given_to(&stated));
                }
                l
            }

            // An address carries what it is made of: `{OrderPage(id)}` puts
            // `id` in the document.
            Expr::Address { args, .. } => args
                .iter()
                .fold(Label::public(), |l, a| l.join(&self.label(body, a.value))),
            // Any other statement of the family answers what it was given,
            // or what its block does.
            Expr::Keyword { args, block, .. } => args
                .iter()
                .chain(block)
                .fold(Label::public(), |l, e| l.join(&self.label(body, *e))),
            // None of these has a value that says anything.
            Expr::Literal(_)
            | Expr::Let { .. }
            | Expr::For { .. }
            | Expr::Template { .. }
            | Expr::Error => Label::public(),
        }
    }
}

/// Is this a statement that asks the declaration it names?
fn asks_a_declaration(keyword: &str) -> bool {
    matches!(
        keyword,
        "query" | "command" | "subscription" | "subscribe" | "navigate" | "schedule" | "unschedule"
    )
}

/// One value a call is given, and the parameter it is given to where the
/// callee is declared and its arguments arrange.
#[derive(Debug, Clone, Copy)]
struct Given {
    value: ExprId,
    parameter: Option<usize>,
}

/// What a declaration's body reads from around it.
#[derive(Default)]
struct Around<'a> {
    bindings: BTreeMap<Binder, (Label, Span)>,
    functions: BTreeMap<Binder, Function>,
    nested: bool,
    used: Option<&'a Use>,
    def: Option<DefId>,
}

impl Use {
    /// Joined with what another use gives. Did that add anything?
    pub fn join(&mut self, other: &Use) -> bool {
        let mut grew = self.shown.join(&other.shown);
        for (i, given) in &other.props {
            grew |= self.props.entry(*i).or_default().join(given);
        }
        grew
    }
}

/// **One way an event is raised**: a control, or those of one kind in a view.
#[derive(Debug, Clone, Default)]
struct Way {
    /// What it hands back.
    value: Vec<Part>,
    /// What decides that it is there and can be used.
    decided: Vec<Part>,
    /// Nothing does.
    always: bool,
}

/// Each page that the slot in some markup may show, or none where it has none.
fn pages(held: &Held) -> Vec<Option<&Here<DefId>>> {
    match held.pages.as_slice() {
        [] => vec![None],
        pages => pages.iter().map(Some).collect(),
    }
}

/// What a control tells: the label, the value that tells it, and the view or
/// page whose control it is, where that is not this body's.
type Part = (Label, ExprId, Option<DefId>);

/// A function this body was given, of which it knows no more.
fn given_one() -> Function {
    Function {
        given: true,
        ..Function::default()
    }
}

/// Is the type parameter `parameter` anywhere in `ty`?
fn mentions(ty: &ResolvedType, parameter: &ResolvedType) -> bool {
    ty.same_as(parameter) || ty.args().iter().any(|a| mentions(a, parameter))
}

/// Is `effect` an effect at the level `Public`: `log<Public>`? By its type
/// argument, which is what makes a sink checkable, not by the effect's name
/// (`check::privacy_sinks`). Every effect of a row is asked: until 2026-12-28
/// only the first that takes an argument was, so a helper whose row began
/// `database.read<Carts>` was no sink.
pub(crate) fn is_public_log(effect: &str) -> bool {
    effect
        .split_once('<')
        .and_then(|(_, rest)| rest.strip_suffix('>'))
        .is_some_and(|level| level == "Public" || level.ends_with(".Public"))
}

/// Does a value of this type hold a function? The type, what it is applied
/// to, and what a program's own type is declared to hold.
fn holds_a_function(sigs: &Signatures, ty: &ResolvedType, seen: &mut BTreeSet<DefId>) -> bool {
    if ty.as_builtin() == Some(Builtin::Function) {
        return true;
    }
    if ty.args().iter().any(|a| holds_a_function(sigs, a, seen)) {
        return true;
    }
    let Some(declared) = ty
        .def_id()
        .filter(|d| seen.insert(*d))
        .and_then(|d| sigs.type_decl(d))
    else {
        return false;
    };
    let fields = declared.record.iter().flatten().map(|(_, t)| t);
    let payloads = declared.variants.iter().flatten().flat_map(|(_, ts)| ts);
    fields
        .chain(payloads)
        .chain(&declared.representation)
        .filter_map(TypeResolution::resolved)
        .any(|t| holds_a_function(sigs, t, seen))
}

/// The bindings these patterns make.
fn patterns(body: &Body, pats: &[PatternId]) -> Vec<Binder> {
    pats.iter()
        .flat_map(|p| bound_binders(body, *p))
        .map(|(q, _)| Binder::Pattern(q))
        .collect()
}

/// `return`, which is a name with the value it gives back in the statement
/// after it.
fn is_return(body: &Body, id: ExprId) -> bool {
    matches!(body.expr(id), Expr::Name(n) if n == "return")
}

/// Each way out of the body `root` before its end: a `return` with what it
/// gives back, and a `?` with what it tried. A function value's own leave it
/// and not the body (ADR-0252).
fn ways_out(body: &Body, root: ExprId) -> Vec<(ExprId, ExprId)> {
    let mut out = Vec::new();
    let mut stack = vec![root];
    while let Some(id) = stack.pop() {
        match body.expr(id) {
            Expr::Lambda { .. } if id != root => continue,
            Expr::Block { stmts } => {
                for w in stmts.windows(2) {
                    if is_return(body, w[0]) {
                        out.push((w[0], w[1]));
                    }
                }
            }
            Expr::Try { value } => out.push((id, *value)),
            _ => {}
        }
        stack.extend(body.children(id));
    }
    out
}

/// Where a pattern binds each of its names, with their spans.
fn bound_binders(body: &Body, pat: PatternId) -> Vec<(PatternId, Span)> {
    let mut out = Vec::new();
    let mut stack = vec![pat];
    while let Some(p) = stack.pop() {
        match body.pat(p) {
            HPat::Bind { .. } => out.push((p, body.pat_span(p))),
            HPat::Ctor { args, .. } => stack.extend(args.iter().copied()),
            HPat::Or(alts) => stack.extend(alts.iter().copied()),
            _ => {}
        }
    }
    out
}

/// The names a pattern binds, with their spans.
pub(crate) fn bound_names(body: &Body, pat: crate::hir::PatternId) -> Vec<(String, Span)> {
    let mut out = Vec::new();
    let mut stack = vec![pat];
    while let Some(p) = stack.pop() {
        match body.pat(p) {
            HPat::Bind { name, .. } => out.push((name.clone(), body.pat_span(p))),
            HPat::Ctor { args, .. } => stack.extend(args.iter().copied()),
            HPat::Or(alts) => stack.extend(alts.iter().copied()),
            _ => {}
        }
    }
    out
}

/// The modules a unit imports, for scoping unqualified names.
///
/// An `import` declaration's own name is the module it names; the `imports`
/// field beside it is the list of symbols taken from it, which is a different
/// question.
pub fn imported_modules(hir: &crate::hir::Hir) -> Vec<String> {
    let mut out: Vec<String> = hir
        .all_decls()
        .filter(|(_, d)| d.kind == crate::hir::DeclKind::Import)
        .map(|(_, d)| d.name.clone())
        .collect();
    out.sort();
    out.dedup();
    out
}

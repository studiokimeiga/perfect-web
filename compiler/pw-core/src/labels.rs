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
use std::rc::Rc;

use crate::controls::{
    Called, Handled, Handler, Held, Here, Kind, Name, Need, Place, Placed, Raised, Shown,
};
use crate::hir::{
    AttrValue, BinOp, Body, Decl, Expr, ExprId, Node, NodeId, Pattern as HPat, PatternId, Span,
};
use crate::lexical::Binder;
use crate::privacy::{Label, Restriction};
use crate::resolve::DefId;
use crate::resolved::{Builtin, Primitive, ResolvedType, TypeResolution};
use crate::signatures::{Signature, Signatures};
use crate::values::{CaseNamed, Ty};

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
    /// It writes to a public log, and its own text does not say of what type
    /// everything it is given is: `log.public` takes any. What a value of a
    /// stated type holds, the function's own body answers for.
    pub takes_any: bool,
    /// What is in each value it gives all of to a function it is given.
    pub hands_whole: Label,
    /// The one it may give a function it is given, that writes to a public
    /// log, takes any value there.
    pub hands_any: bool,
    /// What it compares of a type its own text does not say, whose answer
    /// tells what is in it: `fn same<T>(a: T, b: T) { a == b }`.
    pub compares: Compared,
}

/// Each type parameter whose values are compared, and whether any of a type
/// the program does not say are.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Compared {
    of: BTreeSet<(DefId, u32)>,
    any: bool,
}

impl Compared {
    fn join(&self, other: &Compared) -> Compared {
        Compared {
            of: self.of.union(&other.of).copied().collect(),
            any: self.any || other.any,
        }
    }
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
            takes_any: self.takes_any || other.takes_any,
            hands_whole: self.hands_whole.join(&other.hands_whole),
            hands_any: self.hands_any || other.hands_any,
            compares: self.compares.join(&other.compares),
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
    /// The same of each element that acts on another (`controls::acts_on`),
    /// and of each `<datalist>`, by what it calls it: an `id` is the whole
    /// page's, whichever view it is written in.
    pub named: BTreeMap<(Name, DefId), BTreeMap<Kind, Handed>>,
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
        let handed = handed.chain(self.named.values().flatten());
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
    /// And those that show it in a view, however deep.
    pub inside: BTreeMap<DefId, BTreeSet<DefId>>,
    /// The views and pages shown inside a `<form>`, there or where that is.
    pub in_a_form: BTreeSet<DefId>,
    /// The same of those shown inside what may keep some of them from use, and
    /// leave the rest (`controls::leaves_alike`).
    pub apart: BTreeSet<DefId>,
    /// The same of those shown inside what may keep them all from use
    /// (`controls::may_shut`).
    pub shut: BTreeSet<DefId>,
    /// Of the first, those in what is not known here (`controls::is_known`), and
    /// of the second, those in what does not disable them (`controls::may_hide`).
    pub odd: BTreeSet<DefId>,
    pub hid: BTreeSet<DefId>,
    /// Those shown inside an `<option>` that states no value, whose text its form
    /// is sent.
    pub said: BTreeSet<DefId>,
    /// The views with an `<option>` that no reader may be able to choose, and
    /// that may be the one chosen (`controls::may_stay`).
    pub partial: BTreeSet<DefId>,
    /// The views, the pages and the layouts that may show a `<legend>` or a
    /// `<summary>` that is in no element of theirs (`controls::may_head`).
    pub heads: BTreeSet<DefId>,
    /// Those that hold what may be used where a control beside it cannot
    /// (`controls::is_loose`), or show one that does.
    pub loose: BTreeSet<DefId>,
    /// The pages that each body may be part of: one that shows a view, and each
    /// that a layout holds. A view no page shows is alone.
    pub pages: BTreeMap<DefId, BTreeSet<DefId>>,
    /// The kinds of control that each view and page always holds one of.
    pub always: BTreeSet<(DefId, Kind)>,
    /// Those with a button that submits, which may be off or not there.
    pub off: BTreeSet<DefId>,
    /// Each body that shows a view, and what it is in there that may keep it from
    /// use (`controls::parts_around`).
    pub places: BTreeMap<DefId, BTreeSet<(DefId, Vec<NodeId>)>>,
    /// The same of each radio button in a body.
    pub radios: BTreeMap<DefId, BTreeSet<Vec<NodeId>>>,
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

    /// **Is each radio button of `b` shut by what shuts the one in `a` that is in
    /// `parts` there, wherever a page has both?** Each is in the one place there,
    /// however many views are around it.
    pub fn are_shut_together(&self, a: DefId, parts: &[NodeId], b: DefId) -> bool {
        let Some(a) = self.shut_in(a, parts) else {
            return false;
        };
        self.radios.get(&b).into_iter().flatten().all(|parts| {
            let Some(b) = self.shut_in(b, parts) else {
                return false;
            };
            let mut a = a.iter();
            a.all(|(page, at)| b.get(page).is_none_or(|b| b == at))
        })
    }

    /// The place that what is in `parts` of `def` has in each page: the body that no
    /// other shows, and what may shut it, there and in each view on the way. None,
    /// where one page has it in two.
    fn shut_in(&self, def: DefId, parts: &[NodeId]) -> Option<BTreeMap<DefId, Whereabouts>> {
        let mut out = BTreeMap::new();
        let mut left: Vec<Whereabouts> = vec![(def, parts.iter().map(|n| (def, *n)).collect())];
        let mut seen = BTreeSet::new();
        while let Some(at) = left.pop() {
            if !seen.insert(at.clone()) {
                continue;
            }
            let (def, shut) = &at;
            let Some(places) = self.places.get(def) else {
                for page in self.pages.get(def).into_iter().flatten() {
                    let was = out.insert(*page, at.clone());
                    if was.is_some_and(|was| was != at) {
                        return None;
                    }
                }
                continue;
            };
            for (body, parts) in places {
                let more = parts.iter().map(|n| (*body, *n));
                left.push((*body, shut.iter().copied().chain(more).collect()));
            }
        }
        Some(out)
    }

    /// May `a` and `b` be in one page?
    pub fn together(&self, a: DefId, b: DefId) -> bool {
        let of = |def| self.pages.get(&def).into_iter().flatten();
        of(a).any(|page| of(b).any(|other| page == other))
    }

    /// The views `def`'s markup uses, or the pages its `<slot />` holds.
    pub fn shown_by(&self, def: DefId) -> impl Iterator<Item = DefId> {
        let views = self.shows.get(&def).into_iter().flatten();
        views
            .chain(self.slots.get(&def).into_iter().flatten())
            .copied()
    }
}

/// The body that no other shows, and each element on the way to what it holds.
type Whereabouts = (DefId, Vec<(DefId, NodeId)>);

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
    /// A `<label>` in another body may be of one that cannot be used where it is.
    pub called: bool,
}

impl Handed {
    /// Joined with what else is found. Did that add anything?
    pub fn join(&mut self, other: &Handed) -> bool {
        let called = other.called && !self.called;
        self.called |= called;
        self.value.join(&other.value) | self.decided.join(&other.decided) | called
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

/// **Those that raise an event whenever they can be used**, and the ways that they
/// can, each by the first that must hold for it.
#[derive(Default)]
struct Firm {
    at: BTreeSet<NodeId>,
    ways: BTreeMap<Need, Vec<BTreeSet<Need>>>,
    /// One needs nothing.
    always: bool,
}

impl Firm {
    fn add(&mut self, n: NodeId, ways: &[BTreeSet<Need>]) {
        self.at.insert(n);
        for way in ways {
            match way.first() {
                Some(need) => self.ways.entry(need.clone()).or_default().push(way.clone()),
                None => self.always = true,
            }
        }
    }

    /// **Can one of these be used whenever what is used in `ways` can?** Then that
    /// tells no more than that one does. Where `ways` is none, that is not known.
    fn covers(&self, ways: &[BTreeSet<Need>]) -> bool {
        let one = |way: &BTreeSet<Need>| {
            let mut firm = way.iter().filter_map(|need| self.ways.get(need)).flatten();
            self.always || firm.any(|firm| firm.is_subset(way))
        };
        !ways.is_empty() && ways.iter().all(one)
    }
}

/// Each way to use an element, by all that must hold for it.
type Ways = Rc<Vec<BTreeSet<Need>>>;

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
    /// Each element that acts on another by its `id`, and that name.
    references: Vec<(NodeId, Called)>,
    /// All that this body's markup holds, and what in it may be shut.
    all: Held,
    shut: BTreeSet<NodeId>,
    /// The same of the form it is in (`controls::unseen`).
    unseen: BTreeSet<NodeId>,
    /// What is in a form.
    in_forms: BTreeSet<NodeId>,
    /// Where each element is, the ways that each asked of can be used, and those in
    /// which it is changed, or sends its form.
    placed: BTreeMap<NodeId, Placed>,
    ways_to_use: RefCell<BTreeMap<(NodeId, bool), Ways>>,
    raises: RefCell<BTreeMap<(NodeId, bool, bool), Ways>>,
    /// What calling each binding's value may do.
    functions: BTreeMap<Binder, Function>,
    /// What each `let` of one name gives it.
    lets: BTreeMap<Binder, ExprId>,
    /// The expressions a call names its callee by, each a call's own to read.
    callees: BTreeSet<ExprId>,
    /// Is this declaration nested in another?
    nested: bool,
    /// The body's own expression, which another body's condition is told at.
    root: ExprId,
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
    /// And that takes any value there.
    any: bool,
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
    /// Each value the log is given all of, where the function that writes to
    /// it does not say of what type: a record with a secret in it is no
    /// secret, and a log that is given the record is told the secret.
    pub whole: Vec<Whole>,
}

/// A value given away whole.
pub struct Whole {
    /// The value, or the function that is called with it.
    pub at: ExprId,
    /// What is known of its type, where the call it is given by says any.
    pub ty: Option<Ty>,
    /// What is in it.
    pub holds: Label,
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
        Labels::read(sigs, hir, id, body, imports, summaries, None, Props::Untold)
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
        Labels::read(
            sigs,
            hir,
            id,
            body,
            imports,
            Some(summaries),
            None,
            Props::ByItsUses,
        )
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
        Labels::read(
            sigs,
            hir,
            id,
            body,
            imports,
            summaries,
            track,
            Props::Untold,
        )
    }

    /// **The same, where each parameter that `given` names is given a value of its label**
    /// (ADR-0483): a view's, whose type says nothing of whose what a page gives it is.
    pub(crate) fn of_decl_given(
        sigs: &'a Signatures,
        hir: &'a crate::hir::Hir,
        id: crate::hir::DeclId,
        body: &Body,
        imports: &'a [String],
        summaries: Option<&'a Summaries>,
        given: &[(usize, Label)],
    ) -> Labels<'a> {
        Labels::read(
            sigs,
            hir,
            id,
            body,
            imports,
            summaries,
            None,
            Props::These(given),
        )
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
        given: Props<'_>,
    ) -> Labels<'a> {
        let decl = hir.decl(id);
        let module = hir.module_of(id);
        let types = crate::infer::Types::of_decl(sigs, hir, id, body);
        let parent = crate::lexical::enclosing(hir, id).and_then(|p| {
            let b = hir.decl(p).body?;
            let body = hir.body(b);
            let of_the_parent = match given {
                Props::These(_) => Props::Untold,
                given => given,
            };
            Some(Labels::read(
                sigs,
                hir,
                p,
                body,
                imports,
                summaries,
                None,
                of_the_parent,
            ))
        });
        let def = sigs.unit_of(module).map(|unit| DefId { unit, decl: id.0 });
        let mut around = Around {
            nested: parent.is_some(),
            def,
            used: summaries
                .zip(def)
                .filter(|_| matches!(given, Props::ByItsUses))
                .and_then(|(s, d)| s.uses.get(&d)),
            given: match given {
                Props::These(these) => these.to_vec(),
                _ => Vec::new(),
            },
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
            references: Vec::new(),
            all: Held::default(),
            shut: BTreeSet::new(),
            unseen: BTreeSet::new(),
            in_forms: BTreeSet::new(),
            placed: BTreeMap::new(),
            ways_to_use: RefCell::default(),
            raises: RefCell::default(),
            functions: around.functions,
            lets: BTreeMap::new(),
            callees: BTreeSet::new(),
            nested: around.nested,
            root: body.root,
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
            for (_, label) in around.given.iter().filter(|(at, _)| *at == i) {
                me.carry(Binder::Param(i), label.clone(), p.span.clone());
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
                Expr::Let {
                    pat: Some(pat),
                    init: Some(init),
                    ..
                } if matches!(body.pat(*pat), HPat::Bind { mutable: false, .. }) => {
                    me.lets.insert(Binder::Pattern(*pat), *init);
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

            me.conditions_of(body);

            // A `release(h) { .. }` clause's `h` carries what its resource acquired, as
            // what calls the resource does: which value that is, its conditions decide.
            let released: Vec<_> = me.types.lexical().released().collect();
            for (binder, at, acquired) in released {
                let l = me.value_of_body(body, acquired).join(&me.typed(binder));
                me.carry(binder, l, at);
                let function = me.answers(body, acquired);
                me.hold(binder, function);
            }

            // **An assigned binding carries what it is assigned** (ADR-0129),
            // and the conditions the assignment runs under: `if secret { x =
            // "a" }` makes `x` depend on `secret`. Until 2026-10-02 a binding
            // was labelled by its `let` alone, and `shown = "{token}"` left
            // `shown` public.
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
                takes_any: fed.any,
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
    ///
    /// `made` is where the value is: a body's lines, a resource's `acquire`, or
    /// a function value's body, which until 2026-12-29 was its last statement's
    /// alone.
    pub fn value_of_body(&self, body: &Body, made: ExprId) -> Label {
        ways_out(body, made)
            .into_iter()
            .fold(self.label(body, made), |acc, (at, value)| {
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
        let raises = raises.or_else(|| Some((self.shower(to)?, "this")));
        raises.or_else(|| {
            let named = (*cause == self.root).then_some(self.summaries?)?;
            let mut handed = named.named.values().flatten();
            handed.find_map(|(_, h)| Some((h.decided.by(to)?, "what opens this")))
        })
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
        let handed = shown.flat_map(|v| holds.get(&v.is).into_iter().flatten());
        let handed = handed.chain(self.summaries?.named.values().flatten());
        handed.into_iter().find_map(|(_, h)| what(h).by(to))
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
        let all = Held::of(body, &roots, &shows);
        for (x, on) in handled.iter().enumerate() {
            let each = on.handlers.iter().enumerate();
            self.handlers.extend(each.map(|(h, one)| (one.at, (x, h))));
        }
        (self.handled, self.offered, self.all) = (handled, offered, all);
        self.shut = crate::controls::within(body, |n| crate::controls::may_shut(body, n));
        self.unseen = crate::controls::unseen(body, &roots);
        self.in_forms = crate::controls::within(
            body,
            |n| matches!(body.node(n), Node::Element { tag, .. } if tag == "form"),
        );
        let written = |e| self.written(body, e);
        let heads = |n| self.may_head(body, n);
        self.placed = crate::controls::placed(body, &roots, &written, &heads);
        for n in body.walk_markup(&roots) {
            let acts = crate::controls::acts_on(body, n).into_iter();
            self.references.extend(acts.map(|to| (n, to)));
        }
    }

    /// **What `e` says, where that is the same wherever it is written**: a name
    /// and where it is bound, a literal, or what an operator makes of those.
    fn written(&self, body: &Body, e: ExprId) -> Option<String> {
        match body.expr(e) {
            Expr::Name(_) | Expr::Field { .. } => {
                let bound = crate::lexical::path_root(body, e)?;
                let bound = self.types.lexical().binder(bound);
                Some(format!("{}@{bound:?}", crate::infer::path_of(body, e)))
            }
            Expr::Literal(is) => Some(format!("{is:?}")),
            Expr::Interpolated { text, parts } => {
                let parts = parts.iter().map(|e| self.written(body, *e));
                let parts: Vec<String> = parts.collect::<Option<_>>()?;
                Some(format!("{text:?}{parts:?}"))
            }
            Expr::Unary { op, operand } => {
                Some(format!("{op:?}({})", self.written(body, *operand)?))
            }
            Expr::Binary { op, lhs, rhs } => {
                let (lhs, rhs) = (self.written(body, *lhs)?, self.written(body, *rhs)?);
                Some(format!("{op:?}({lhs},{rhs})"))
            }
            _ => None,
        }
    }

    /// **Is what `a` and `b` name the same**, whatever that is? A name is, and so
    /// are two that are computed by what is written the same.
    fn is_the_same(&self, body: &Body, a: &Called, b: &Called) -> bool {
        let known = |name: &Name| !matches!(name, Name::Id(None) | Name::Group(None));
        a.name == b.name
            && match (a.from, b.from) {
                (None, None) => known(&a.name),
                (Some(a), Some(b)) => {
                    let a = self.written(body, a);
                    a.is_some() && a == self.written(body, b)
                }
                _ => false,
            }
    }

    /// Is this body one that `of` says of each that shows it?
    fn is_shown(&self, of: impl Fn(&Markup) -> &BTreeSet<DefId>) -> bool {
        let shown = self.summaries.zip(self.def);
        shown.is_some_and(|(s, def)| of(&s.markup).contains(&def))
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

    /// May what is shown in the place of `n` be the `<legend>` or the `<summary>` of
    /// what `n` is in?
    fn may_head(&self, body: &Body, n: NodeId) -> bool {
        let shown = self.shows_at(body, n);
        let mut shown = shown
            .iter()
            .map(|(Shown::View(def) | Shown::Page(def))| def);
        let heads = |def: &DefId| self.summaries.is_none_or(|s| s.markup.heads.contains(def));
        shown.len() == 0 || shown.any(heads)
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
    ) -> Vec<Way<'a>> {
        let here = held.controls.iter().filter(|c| kinds.contains(&c.is));
        let mut out: Vec<Way<'a>> = here.map(|c| self.control(body, c, by)).collect();
        let Some(summaries) = self.summaries else {
            return out;
        };
        for shown in held.views.iter().chain(page) {
            for kind in kinds {
                // A button is pressed whatever a view in it says.
                if *kind == Kind::Seen && shown.around.pressed {
                    continue;
                }
                // A `<legend>` of a set here is of no other, and a key in a link here
                // presses that.
                if *kind == Kind::Heads && shown.around.parted
                    || *kind == Kind::Key && !shown.around.lets_out(*kind)
                {
                    continue;
                }
                let of = summaries.holds.get(&shown.is);
                // What nobody can reach, nobody can fill in, and what it holds is
                // what its form asks of.
                if *kind == Kind::Limited && shown.around.hid {
                    for limit in [Kind::Limited, Kind::Filled] {
                        let handed = of.and_then(|of| of.get(&limit));
                        out.extend(handed.map(|handed| {
                            let told = elsewhere(&handed.value, by);
                            let here = self.reached(shown.at).into_iter();
                            Way {
                                decided: here.chain([told]).collect(),
                                ..Way::default()
                            }
                        }));
                    }
                    continue;
                }
                let handed = of.and_then(|of| of.get(kind));
                // Of a view that only has a text, nothing more is known.
                let always = summaries.markup.always.contains(&(shown.is, *kind));
                if handed.is_none() && !always {
                    continue;
                }
                let there = match kind {
                    Kind::Default => shown.around.stands,
                    _ => shown.always && shown.around.leaves(*kind),
                };
                let mut way = Way {
                    always: there && always,
                    ..Way::default()
                };
                way.decided.extend(self.reached(shown.at));
                if let Some(handed) = handed {
                    way.called = handed.called;
                    way.value.push(elsewhere(&handed.value, by));
                    way.decided.push(elsewhere(&handed.decided, by));
                }
                out.push(way);
            }
        }
        out
    }

    /// **The ways that something outside `n` acts on what is called one of
    /// `names`**, as each of `kinds`: a button elsewhere in the page that
    /// submits this form, opens this popover or closes this dialog. Where the
    /// name is computed, what it is tells which.
    fn naming(
        &self,
        body: &Body,
        names: &[Called],
        n: NodeId,
        kinds: &[Kind],
        by: ExprId,
    ) -> Vec<Way<'a>> {
        let meets = |to: &Called| {
            let mut names = names.iter();
            names.any(|a| crate::controls::meets(&a.name, &to.name))
        };
        // Where a name is computed, what it is tells which it is.
        let names_it = |a: &Called| a.from.map(|e| (self.label(body, e), e, None));
        let mut out = self.elsewhere_named(body, names, n, kinds, by);
        let here: Vec<_> = self.references.iter().filter(|(_, to)| meets(to)).collect();
        if !here.is_empty() {
            let within = body.walk_markup(&[n]);
            for (at, to) in here {
                // A `<label>` is one of what is in it.
                let around = matches!(to.name, Name::Label(_));
                if within.contains(at) || around && !body.walk_markup(&[*at]).contains(&n) {
                    continue;
                }
                // One that is computed may be another's name, and a `<label>` is
                // of the first control in it.
                let known = names.iter().any(|a| self.is_the_same(body, a, to))
                    && (!around || crate::controls::is_first_in(body, *at, n));
                // One of the same name in another form is of another group.
                if matches!(to.name, Name::Group(_)) && self.is_beside(n, *at) == Some(false) {
                    continue;
                }
                let named = names
                    .iter()
                    .filter(|a| crate::controls::meets(&a.name, &to.name));
                let named: Vec<Part> = named.filter_map(names_it).collect();
                for (_, mut way) in self.acting(body, *at, &to.name, kinds, by) {
                    way.always &= known;
                    way.at = Some((*at, known));
                    way.decided.extend(named.iter().cloned());
                    if around {
                        way.decided.extend(self.before(body, Some(*at), n, by));
                    }
                    out.push(way);
                }
            }
        }
        out
    }

    /// What decides that something is before `n` in the `<label>`, which is then of
    /// that.
    fn before(&self, body: &Body, label: Option<NodeId>, n: NodeId, by: ExprId) -> Vec<Part<'a>> {
        let before = crate::controls::before_in(body, label, n).into_iter();
        let of = |at| {
            let held = Held {
                views: Held::of(body, &[at], &|n| self.shows_at(body, n)).views,
                ..Held::default()
            };
            // A view is something to use only where it holds a control.
            let used = self.ways(body, &held, None, &[Kind::Focus], by);
            let is_written = self.shows_at(body, at).is_empty();
            let is = is_written || !used.is_empty();
            // What a view is given is no attribute of what it shows.
            let uses = is_written.then(|| self.uses_of(body, at, &[Kind::Labels]));
            let its_own = self.reached(at).into_iter();
            let its_own = its_own.chain(uses.into_iter().flatten());
            let used = used.into_iter().flat_map(|way| way.decided);
            its_own.filter(move |_| is).chain(used)
        };
        before.flat_map(of).collect()
    }

    /// **What acts on one of `names` in another body** that some page shows with
    /// this one, as each of `kinds`. A `<label>` or a `<form>` there is around a
    /// view, which may be this one or show it: `named` says it of each view that one
    /// in a `<label>` shows, with what is before that.
    fn elsewhere_named(
        &self,
        body: &Body,
        names: &[Called],
        n: NodeId,
        kinds: &[Kind],
        by: ExprId,
    ) -> Vec<Way<'a>> {
        let Some((summaries, own)) = self.summaries.zip(self.def) else {
            return Vec::new();
        };
        let markup = &summaries.markup;
        let around = || {
            let inside = markup.inside.get(&own).into_iter().flatten();
            inside.copied().chain([own]).map(Some)
        };
        let mut out = Vec::new();
        for a in names {
            // Where it is computed, what it is tells which.
            let named = a.from.map(|e| (self.label(body, e), e, None)).into_iter();
            // What this view has before `n` may be what the `<label>` is of.
            let before = || match a.name {
                Name::Label(None) => self.before(body, None, n, by),
                _ => Vec::new(),
            };
            let all: Vec<Name> = match &a.name {
                Name::Label(None) => vec![Name::Label(Some(own))],
                Name::Form(None) => around().map(Name::Form).collect(),
                name => vec![name.clone()],
            };
            for (def, of) in all.iter().flat_map(|name| called(&summaries.named, name)) {
                if def == own || !markup.together(def, own) {
                    continue;
                }
                let of = of.iter().filter(|(k, _)| kinds.contains(k));
                out.extend(of.map(|(_, handed)| {
                    Way {
                        value: vec![elsewhere(&handed.value, by)],
                        decided: named
                            .clone()
                            .chain([elsewhere(&handed.decided, by)])
                            .chain(before())
                            .collect(),
                        by: Some(def),
                        ..Way::default()
                    }
                }));
            }
        }
        out
    }

    /// **What the element `n` does for one it calls `to`**, by each of `kinds`
    /// that it is there. Of these alone: a control asks its `<label>`s, and one
    /// that is another's `<label>` may be a control.
    fn acting(
        &self,
        body: &Body,
        n: NodeId,
        to: &Name,
        only: &[Kind],
        by: ExprId,
    ) -> Vec<(Kind, Way<'a>)> {
        let Node::Element {
            tag,
            attrs,
            children,
            ..
        } = body.node(n)
        else {
            return Vec::new();
        };
        let there = |k: Kind| {
            let mut all = self.all.controls.iter();
            all.any(|c| c.at == n && c.is == k && c.always)
        };
        let kinds: Vec<Kind> = match to {
            Name::Group(_) => vec![Kind::Radio],
            // Enter in a field of a form presses its first button.
            Name::Form(_) | Name::Of(_) => {
                let held = Held::of(body, children, &|n| self.shows_at(body, n));
                let kinds = [Kind::Input, Kind::Default, Kind::Submit].into_iter();
                let kinds = kinds.filter(|k| only.contains(k));
                let of = |k| {
                    let ways = self.ways(body, &held, None, &[k], by).into_iter();
                    ways.map(move |way| (k, way))
                };
                return kinds.flat_map(of).collect();
            }
            _ => Kind::of(tag, attrs),
        };
        // One that nobody can reach is not to be filled in, and one with an answer
        // to choose is.
        let recorded = |k: Kind| {
            let mut all = self.all.controls.iter();
            all.any(|c| c.at == n && c.is == k)
        };
        let kinds = kinds.into_iter().map(|k| match k {
            Kind::Limited | Kind::Filled if self.is_shown(|m| &m.hid) => Kind::Limited,
            Kind::Limited if recorded(Kind::Filled) => Kind::Filled,
            Kind::Filled if recorded(Kind::Limited) => Kind::Limited,
            k => k,
        });
        let shown = |k: Kind| match k {
            Kind::Labels => self.labels(body, n, by),
            k => {
                let in_a_form = self.in_forms.contains(&n) || self.is_shown(|m| &m.in_a_form);
                let opener =
                    k == Kind::Names && crate::controls::opens_another(tag, attrs, in_a_form);
                let is = if opener { Kind::Focus } else { k };
                // A button of a form that it names is that one's wherever it is.
                let sent = matches!(to, Name::Id(_))
                    && crate::controls::is_sent(tag, attrs, k)
                    && self.is_always_reached(body, n);
                let always = !self.shut.contains(&n) && (there(is) || sent);
                let here = Here {
                    always,
                    ..named(n, k)
                };
                let mut way = self.control(body, &here, by);
                // One of a group that is chosen leaves the others free to be.
                if matches!(to, Name::Group(_))
                    && let Some(a) = crate::controls::attribute(attrs, "checked")
                    && let AttrValue::Expr(e) = a.value
                {
                    way.decided.push((self.label(body, e), e, None));
                }
                way
            }
        };
        kinds
            .filter(|k| only.contains(k))
            .filter(|k| matches!(to, Name::Group(_)) || *k != Kind::Radio)
            .map(|k| (k, shown(k)))
            .collect()
    }

    /// **What the `<label>` `n` tells what it is a label of**: that it is there,
    /// with something in it to press.
    fn labels(&self, body: &Body, n: NodeId, by: ExprId) -> Way<'a> {
        let held = Held::of_label(body, n, &|n| self.shows_at(body, n));
        let mut out = self.itself(body, &named(n, Kind::Labels), by);
        // What it is a label of may be in it, and asks this.
        let presses = [Kind::Text, Kind::Key];
        let here = held.controls.iter().filter(|c| presses.contains(&c.is));
        let mut seen: Vec<Way> = here.map(|c| self.itself(body, c, by)).collect();
        let held = Held {
            controls: Vec::new(),
            ..held
        };
        seen.extend(self.ways(body, &held, None, &presses, by));
        // Neither a block nor what may be shut is around it.
        let there = |way: &Way| way.always && way.decided.iter().all(|(l, ..)| l.is_public());
        out.always = !self.shut.contains(&n)
            && self.reached(n).is_none_or(|(l, ..)| l.is_public())
            && self.is_always_reached(body, n)
            && seen.iter().any(there);
        if !seen.iter().any(|way| way.always) {
            out.decided.extend(seen.into_iter().flat_map(|w| w.decided));
        }
        out
    }

    /// Each `<label>` that may be of `n`.
    fn labels_of(&self, body: &Body, n: NodeId, by: ExprId) -> Vec<Way<'a>> {
        let mut names = Vec::from_iter(crate::controls::name_of(body, n));
        names.push(Called::by(Name::Label(None)));
        self.naming(body, &names, n, &[Kind::Labels], by)
    }

    /// **The ways that `n` can be used**, itself or by a `<label>`, each by what
    /// must hold: every one that there may be, by what it needs at least, or
    /// those that there `surely` are, by all that they need.
    fn ways_to_use(&self, body: &Body, n: NodeId, surely: bool) -> Ways {
        if let Some(known) = self.ways_to_use.borrow().get(&(n, surely)) {
            return known.clone();
        }
        let mut out = Vec::new();
        if let Some(is) = self.placed.get(&n) {
            out.push(is.itself());
            for label in self.labels_of(body, n, body.root) {
                let sure = label
                    .at
                    .is_some_and(|(at, known)| known && self.speaks(body, at));
                if surely && !sure {
                    continue;
                }
                let needs = self.labelled(n, &label, surely);
                out.push(needs.unwrap_or_else(|| is.labelled(surely)));
            }
            out.extend(self.ways_by_a_key(body, n, surely));
        }
        let out = Rc::new(out);
        let mut known = self.ways_to_use.borrow_mut();
        known.insert((n, surely), out.clone());
        out
    }

    /// The same of an `accesskey`, its own or a `<label>`'s, which presses it where
    /// nobody sees either.
    fn ways_by_a_key(&self, body: &Body, n: NodeId, surely: bool) -> Vec<BTreeSet<Need>> {
        let Some(is) = self.placed.get(&n) else {
            return Vec::new();
        };
        let labels = self.labels_of(body, n, body.root).into_iter();
        let labels = labels.filter_map(|label| label.at);
        if !surely {
            let keyed = self.has_a_key(body, n)
                || labels.into_iter().any(|(at, _)| self.has_a_key(body, at));
            return Vec::from_iter(keyed.then(|| is.by_a_key()));
        }
        let own = self.always_has_a_key(body, n).then(|| is.by_a_key());
        let labels = labels.filter(|(at, known)| *known && self.always_has_a_key(body, *at));
        let by_a_label = labels.filter_map(|(at, _)| {
            let label = self.placed.get(&at)?.by_a_key();
            Some(is.by_a_key().into_iter().chain(label).collect())
        });
        own.into_iter().chain(by_a_label).collect()
    }

    /// What must hold for `label` to use `n`, where that is in this body.
    fn labelled(&self, n: NodeId, label: &Way, surely: bool) -> Option<BTreeSet<Need>> {
        let label = self.placed.get(&label.at?.0)?;
        let mut needs = self.placed.get(&n)?.labelled(surely);
        needs.extend(label.pressed());
        Some(needs)
    }

    /// Is there something to press in the `<label>` `n`, wherever that is?
    fn speaks(&self, body: &Body, n: NodeId) -> bool {
        let held = Held::of_label(body, n, &|n| self.shows_at(body, n));
        let mut seen = held.controls.iter().filter(|c| c.is == Kind::Text);
        seen.any(|c| c.always)
    }

    /// Are `n` and `other` of the same form, where that is known?
    fn is_beside(&self, n: NodeId, other: NodeId) -> Option<bool> {
        self.placed.get(&n)?.is_beside(self.placed.get(&other)?)
    }

    /// Is `n` in no block of this body's?
    fn is_always_reached(&self, body: &Body, n: NodeId) -> bool {
        let blocks = body.markup();
        let blocks = body.walk_markup(&blocks).into_iter();
        let mut blocks = blocks.filter(|b| matches!(body.node(*b), Node::Block { .. }));
        !blocks.any(|b| body.walk_markup(&[b]).contains(&n))
    }

    /// What the control `n` tells: what it was shown as a value, and what
    /// decides that it can be used, or what it may be changed to.
    fn control(&self, body: &Body, control: &Here<Kind>, by: ExprId) -> Way<'a> {
        let mut out = self.itself(body, control, by);
        // One that cannot be used where it is may be by a `<label>` of it.
        let n = control.at;
        let shut = self.shut.contains(&n) || self.is_shown(|m| &m.shut);
        let has_a_key = self.has_a_key(body, n);
        out.called |= has_a_key && control.is == Kind::Option;
        let none = [
            Kind::Labels,
            Kind::Text,
            Kind::Option,
            Kind::Key,
            Kind::AnyKey,
        ];
        if matches!(body.node(n), Node::Element { .. })
            && (!control.always || shut)
            && !none.contains(&control.is)
        {
            let labels = self.labels_of(body, n, by);
            // An `accesskey` works on what is hidden.
            let keyed = |way: &Way| way.at.is_none_or(|(at, _)| self.has_a_key(body, at));
            out.called |= has_a_key || labels.iter().any(keyed);
            // Where one is always there, another is no matter: but for one outside
            // what this is shut in with it.
            let shown = !self.is_shown(|m| &m.shut) && labels.iter().any(|way| way.always);
            if !shown {
                out.decided
                    .extend(labels.into_iter().flat_map(|w| w.decided));
            }
        }
        out
    }

    /// Does an `accesskey` press `n`: its own, or that of something in it?
    fn has_a_key(&self, body: &Body, n: NodeId) -> bool {
        crate::controls::has_a_key(body, n)
            || (self.within(body, n, &[Kind::Key], body.root).iter()).any(|ways| !ways.is_empty())
    }

    /// Is there always one that does, for all?
    fn always_has_a_key(&self, body: &Body, n: NodeId) -> bool {
        crate::controls::always_has_a_key(body, n)
            || (self.within(body, n, &[Kind::Key], body.root).iter())
                .all(|ways| ways.iter().any(|way| way.always))
    }

    /// What is in `n`, itself aside.
    fn held_in(&self, body: &Body, n: NodeId) -> Held {
        let children = match body.node(n) {
            Node::Element { children, .. } => children.as_slice(),
            _ => &[],
        };
        Held::of(body, children, &|n| self.shows_at(body, n))
    }

    /// The ways that something in `n` is used, as each of `kinds`: of a layout's, in
    /// each page.
    fn within(&self, body: &Body, n: NodeId, kinds: &[Kind], by: ExprId) -> Vec<Vec<Way<'a>>> {
        let held = self.held_in(body, n);
        let pages = pages(&held).into_iter();
        let ways = pages.map(|page| self.ways(body, &held, page, kinds, by));
        ways.collect()
    }

    /// **What decides that something in `n` is used that presses `n`**, as each of
    /// `kinds`. One that is always there is enough.
    fn pressed_within(&self, body: &Body, n: NodeId, kinds: &[Kind], by: ExprId) -> Vec<Part<'a>> {
        let mut pages = self.within(body, n, kinds, by);
        pages.retain(|ways| !ways.iter().any(|way| way.always));
        let ways = pages.into_iter().flatten();
        ways.flat_map(|way| way.decided).collect()
    }

    /// The same, less what a `<label>` of it does.
    fn itself(&self, body: &Body, control: &Here<Kind>, by: ExprId) -> Way<'a> {
        let n = control.at;
        let mut out = Way {
            always: control.always,
            ..Way::default()
        };
        out.decided.extend(self.reached(n));
        // What it shows may be nothing.
        if let Node::Interpolation(e) = body.node(n) {
            out.decided.push((self.label(body, *e), *e, None));
        }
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
        // Where nobody sees it, an `accesskey` in it is what presses it.
        let hides = |is: &Placed| !is.shown().is_empty();
        if (self.placed.get(&n).is_some_and(hides) || self.is_shown(|m| &m.hid))
            && !crate::controls::always_has_a_key(body, n)
        {
            out.decided
                .extend(self.pressed_within(body, n, &[Kind::Key], by));
        }
        // A `<progress>` has no more than its `max`.
        let bounded = matches!(tag.as_str(), "progress" | "meter");
        let states = |a: &crate::hir::Attr| {
            let is = |name: &str| crate::controls::is_named(a, name);
            is("value") || bounded && (is("max") || is("min"))
        };
        for a in attrs.iter().filter(|a| states(a)) {
            if let AttrValue::Expr(e) = a.value {
                out.value.push((self.label(body, e), e, None));
            }
        }
        // Which option is chosen is what a `<select>` has until another is.
        if tag == "option"
            && let Some(a) = crate::controls::attribute(attrs, "selected")
            && let AttrValue::Expr(e) = a.value
        {
            out.value.push((self.label(body, e), e, None));
        }
        // An option's text is its value where it states none, and an
        // `<output>`'s and a `<textarea>`'s are theirs.
        let stated = crate::controls::attribute(attrs, "value").is_some();
        if matches!(tag.as_str(), "output" | "textarea") || tag == "option" && !stated {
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
        if !matches!(control.is, Kind::Focus | Kind::Seen) {
            let offers = self.offered.get(&n).into_iter();
            let mut options: Vec<Way> = offers
                .flat_map(|offers| self.ways(body, offers, None, &[Kind::Option], by))
                .collect();
            if let Some(list) = crate::controls::attribute(attrs, "list") {
                let list = [Called::as_written(list, Name::Id)];
                let elsewhere = self.naming(body, &list, n, &[Kind::Option], by);
                options.extend(elsewhere);
            }
            // The `accesskey` of an option chooses that where nobody can use the
            // rest.
            out.called |= tag == "select" && options.iter().any(|option| option.called);
            // Of two that are always there, one is always another than is chosen, and
            // an answer: whoever can use it can change it.
            let changes =
                !out.called && self.offered.get(&n).is_some_and(|all| self.offers_two(all));
            for option in options {
                if tag == "select" && !changes {
                    // Its form asks for one that is not empty.
                    if control.is == Kind::Limited {
                        out.decided.extend(option.value.iter().cloned());
                    }
                    out.decided.extend(option.decided);
                } else {
                    out.value.extend(option.decided);
                }
                out.value.extend(option.value);
            }
        }
        // From one that no reader can choose, any other is a change: from the
        // only one they can, there is none.
        if tag == "select"
            && control.is == Kind::Choice
            && let Some(offers) = self.offered.get(&n)
            && !self.always_changes(body, attrs, offers)
        {
            for option in offers.controls.iter().filter(|c| c.is == Kind::Option) {
                if let Node::Element { attrs, .. } = body.node(option.at)
                    && let Some(a) = crate::controls::attribute(attrs, "selected")
                    && let AttrValue::Expr(e) = a.value
                {
                    out.decided.push((self.label(body, e), e, None));
                }
            }
            let views = Held {
                views: offers.views.clone(),
                ..Held::default()
            };
            let views = self.ways(body, &views, None, &[Kind::Option], by);
            out.decided.extend(views.into_iter().flat_map(|w| w.value));
        }
        // A form asks of a checkbox that it is checked, and of a radio button
        // that one of its group is.
        let limits = matches!(control.is, Kind::Limited | Kind::Filled);
        if limits && let Some((a, group)) = crate::controls::checks(tag, attrs) {
            if let Some(AttrValue::Expr(e)) = a.map(|a| &a.value) {
                out.value.push((self.label(body, *e), *e, None));
            }
            let others = self.naming(body, group.as_slice(), n, &[Kind::Radio], by);
            out.value.extend(others.into_iter().flat_map(|w| w.decided));
        }
        // What a field holds that nobody can change is what its form asks of.
        let shut = self.shut.contains(&n) || self.is_shown(|m| &m.shut);
        if control.is == Kind::Limited
            && (control.around.hid || shut || !crate::controls::is_open(tag, attrs))
        {
            out.decided.extend(out.value.iter().cloned());
        }
        // One that is checked changes once another of its group is chosen.
        if matches!(control.is, Kind::Input | Kind::Choice)
            && Kind::of(tag, attrs).contains(&Kind::Radio)
            && let Some(checked) = crate::controls::attribute(attrs, "checked")
        {
            let group = crate::controls::group_of(attrs);
            // It is not the first that a reader changes it to.
            let checked = match checked.value {
                AttrValue::Expr(e) => Some((self.label(body, e), e, None)),
                _ => None,
            };
            out.value.extend(checked.clone());
            if group
                .as_ref()
                .is_some_and(|group| self.has_a_peer(body, n, group))
            {
                let mut all = self.all.controls.iter();
                out.always |= all.any(|c| c.at == n && c.is == Kind::Radio && c.always);
            } else {
                let others = self.naming(body, group.as_slice(), n, &[Kind::Radio], by);
                out.decided
                    .extend(others.into_iter().flat_map(|w| w.decided));
                out.decided.extend(checked);
            }
        }
        out
    }

    /// **Is there another radio button of the `group` of `n` that can be chosen
    /// wherever `n` can?** For each way to choose `n` there is one that needs no
    /// more.
    fn has_a_peer(&self, body: &Body, n: NodeId, group: &Called) -> bool {
        // Where this view is shut, something of another's may leave one alone on.
        let labels = || self.labels_of(body, n, body.root);
        let hid = self.is_shown(|m| &m.hid);
        if self.is_shown(|m| &m.odd) || hid && labels().iter().any(|way| way.at.is_none()) {
            return false;
        }
        // What a set that is shut leaves on, in its `<legend>`, is alone too.
        let heads = |n: NodeId| crate::controls::heads_over(body, n);
        let parted = |at: NodeId| self.is_shown(|m| &m.shut) && heads(at) != heads(n);
        let ways = self.ways_to_use(body, n, false);
        let mut peers = (self.peers(body, n, group)).filter(|at| !parted(*at));
        let covers = |ways: &[BTreeSet<Need>], others: &[BTreeSet<Need>]| {
            let as_well = |way: &BTreeSet<Need>| others.iter().any(|o| o.is_subset(way));
            ways.iter().all(as_well)
        };
        // And a key chooses one that nobody sees, where another needs one too.
        let keyed = match hid {
            true => self.ways_by_a_key(body, n, false),
            false => Vec::new(),
        };
        peers.any(|at| {
            covers(&ways, &self.ways_to_use(body, at, true))
                && covers(&keyed, &self.ways_by_a_key(body, at, true))
        })
    }

    /// **Can a reader change the `<select>` that offers these, whichever is
    /// chosen?** There are always two that they can choose; or it shows one, and
    /// that is one that they can.
    fn always_changes(&self, body: &Body, attrs: &[crate::hir::Attr], offers: &Held) -> bool {
        let partial = |view: DefId| {
            self.summaries.is_none_or(|s| {
                let mut shown = s.markup.all_shown([view]).into_iter();
                shown.any(|d| s.markup.partial.contains(&d))
            })
        };
        self.offers_two(offers)
            || crate::controls::has_one_row(attrs)
                && !crate::controls::may_stay(body, offers)
                && !offers.views.iter().any(|v| partial(v.is))
    }

    /// Are there always two options that a reader can choose?
    fn offers_two(&self, offers: &Held) -> bool {
        let options = offers.controls.iter();
        let options = options.filter(|c| c.is == Kind::Option && c.always);
        let in_views = offers.views.iter().filter(|v| {
            let always = |s: &Summaries| s.markup.always.contains(&(v.is, Kind::Option));
            v.always && self.summaries.is_some_and(always)
        });
        options.count() + in_views.count() > 1
    }

    /// Does `e` read a signal, which a handler may set?
    fn is_set(&self, body: &Body, e: ExprId) -> bool {
        let mut within = body.walk_from(e).into_iter();
        e != body.root && within.any(|e| self.signal_at(body, e).is_some())
    }

    /// `deeper`, of what may keep something in the page from use. What a signal
    /// decides may be the doing of the handler that asks: anything else says
    /// more of why.
    fn shut_by(&self, body: &Body, pc: &Under, told: &Label, cause: ExprId) -> Under {
        let both = !pc.0.is_public() && !told.is_public();
        if both && self.is_set(body, pc.1) && !self.is_set(body, cause) {
            return (pc.0.join(told), cause);
        }
        deeper(pc, told, cause)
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
    fn reached(&self, n: NodeId) -> Option<Part<'a>> {
        let (label, cause) = self.its_own(n)?;
        Some((label.clone(), *cause, None))
    }

    /// What the attributes of `n` say of its use, as each of `kinds`
    /// (`controls::decides_use`).
    fn uses_of(&self, body: &Body, n: NodeId, kinds: &[Kind]) -> Vec<Part<'a>> {
        let Node::Element { tag, attrs, .. } = body.node(n) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for a in attrs {
            if let AttrValue::Expr(e) = a.value
                && a.event().is_none()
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
        let mut out = self.own_uses(body, x, &x.handlers[*h]);
        let apart = x.apart || self.is_shown(|m| &m.apart);
        let raised = match x.handlers[*h].raised {
            // Escape may be kept from it.
            Raised::ByDismissing if apart => Raised::ByClosing,
            raised => raised,
        };
        // A button in no form submits none.
        // And there may always be an `<input>`: another beside it stops Enter
        // from submitting a form that has no button.
        let sure = |kinds: &[Kind]| match raised {
            Raised::Somehow | Raised::ByClosing => false,
            Raised::BySubmitting => x.form && !kinds.contains(&Kind::Input),
            _ => true,
        };
        // Its form's button may be anywhere, and what closes a dialog.
        let outside = |kinds: &[Kind]| match raised {
            Raised::Somehow | Raised::ByClosing | Raised::BySubmitting => {
                self.naming(body, &x.names, x.at, kinds, handler)
            }
            _ => Vec::new(),
        };
        // Of what a reader changes and sends, another may stand for one, where
        // `placed` says all that may keep some of what is here from use and leave the
        // rest: not what is around this view, but that a `<fieldset>` there is
        // `disabled`. That this may be its `<legend>` is told where it is shown.
        let compared = matches!(raised, Raised::ByChanging | Raised::BySubmitting)
            && !self.is_shown(|m| &m.odd);
        for page in pages(&x.held) {
            // Each of those that raise it whenever they can be used, unless
            // another can be whenever that one can: and when that is.
            let mut firm = Firm::default();
            for kinds in raised.by() {
                let named = &outside;
                let outside = outside(kinds);
                let ways = self.ways(body, &x.held, page, kinds, handler);
                // Where there may be nothing there to press, or only a button that is off,
                // a key presses what nobody can.
                let any = ways.iter().any(|w| w.always);
                let seen = x.held.controls.iter().any(|c| {
                    c.is == Kind::Seen && c.always && !crate::controls::may_be_off(body, c.at)
                });
                let keys = match raised == Raised::ByPressing && !seen {
                    true => self.keys_apart(body, x, page, handler),
                    false => Vec::new(),
                };
                if compared && sure(kinds) {
                    let mut all = self.firm(body, &x.held, page, kinds, &outside);
                    // One that needs less is covered by none that needs more.
                    all.sort_by_key(|n| {
                        let ways = self.raises(body, raised, *n, true);
                        ways.iter().map(BTreeSet::len).min()
                    });
                    for n in all {
                        if !firm.covers(&self.raises(body, raised, n, false)) {
                            firm.add(n, &self.raises(body, raised, n, true));
                        }
                    }
                }
                let left = |n: NodeId| {
                    firm.at.contains(&n) || !firm.covers(&self.raises(body, raised, n, false))
                };
                let of = |kinds: &[Kind], left: &dyn Fn(NodeId) -> bool| {
                    let (held, page) = self.beyond(&x.held, page, kinds, left);
                    self.ways(body, &held, page, kinds, handler)
                };
                let is_left =
                    |w: &Way, left: &dyn Fn(NodeId) -> bool| w.at.is_none_or(|(at, _)| left(at));
                // Enter presses the first button, though that cannot be used itself,
                // and nothing where it is off. Where another can be pressed whenever
                // a field can be used, that is no matter.
                let entered = matches!(kinds, [Kind::Submit | Kind::Default])
                    && (!of(&[Kind::Input], &left).is_empty()
                        || named(&[Kind::Input]).iter().any(|w| is_left(w, &left)));
                let beyond = |n: NodeId| entered || left(n);
                // Enter presses the first, here or outside: each is there.
                let (there, any) = match kinds {
                    [Kind::Default] => {
                        let mut all = ways.iter().chain(&outside);
                        (all.clone().all(|w| w.always), all.next().is_some())
                    }
                    _ => (true, any),
                };
                let there = there && any && !apart && sure(kinds);
                let there = there || keys.iter().any(|w| w.always);
                // One outside that is always there submits it wherever it is.
                if raised == Raised::BySubmitting
                    && matches!(kinds, [Kind::Submit])
                    && outside.iter().any(|w| w.always)
                {
                    break;
                }
                if !there {
                    let outside = outside.into_iter().filter(|w| is_left(w, &beyond));
                    out.extend(outside.flat_map(|w| w.decided));
                }
                let unseen = self.unseen.contains(&x.at) || self.is_shown(|m| &m.shut);
                if raised == Raised::ByPressing && (unseen || !there) {
                    out.extend(self.entered(body, x, page, handler));
                }
                if there {
                    break;
                }
                out.extend(of(kinds, &beyond).into_iter().flat_map(|w| w.decided));
                out.extend(keys.into_iter().flat_map(|w| w.decided));
                if matches!(kinds, [Kind::Submit]) && !entered {
                    break;
                }
            }
            // Where all of it is shut, what is outside is all there is.
            let (unseen, told) = self.told_outside(body, x, raised, page, &outside, handler);
            out.extend(told);
            let as_it_is = x.odd || self.is_shown(|m| &m.odd) || unseen;
            // It is submitted with every field it holds, or not at all.
            if raised == Raised::BySubmitting && !x.takes_all {
                // One outside may submit what nobody can fill in, as it is.
                let limits: &[Kind] = match as_it_is {
                    true => &[Kind::Limited, Kind::Filled],
                    false => &[Kind::Limited],
                };
                let mut fields = self.ways(body, &x.held, page, limits, handler);
                let here = self.placed.get(&x.at).map(Placed::itself);
                fields.extend(self.asked_while_off(body, &x.held, here.as_ref(), handler));
                if !as_it_is {
                    for way in &mut fields {
                        way.value.clear();
                    }
                }
                let mut others = outside(limits);
                for way in &mut others {
                    way.value.clear();
                }
                let fields = fields.into_iter().chain(others);
                let mut fields = fields.peekable();
                // One may be refused, and a button that asks nothing is another
                // way.
                if fields.peek().is_some() {
                    let skips = self.ways(body, &x.held, page, &[Kind::Skips], handler);
                    let skips = skips.into_iter().chain(outside(&[Kind::Skips]));
                    out.extend(skips.flat_map(|w| w.decided));
                }
                out.extend(fields.flat_map(|w| w.decided.into_iter().chain(w.value)));
            }
        }
        out.into_iter().map(|(l, e, _)| (l, e)).collect()
    }

    /// **What of `held` asks for a radio button while it is off itself**: one that is
    /// `required`, of a group that has another which may be on then. That one can be
    /// chosen, or not, which tells who has it, unless anyone can whenever they see
    /// what is `here`. Of any other field that is off, its form asks nothing.
    fn asked_while_off(
        &self,
        body: &Body,
        held: &Held,
        here: Option<&BTreeSet<Need>>,
        by: ExprId,
    ) -> Vec<Way<'a>> {
        let chosen = |at: NodeId| {
            let ways = self.ways_to_use(body, at, true);
            here.is_some_and(|here| ways.iter().any(|way| way.is_subset(here)))
        };
        let mut out = Vec::new();
        let mut around = None;
        for c in held.controls.iter().filter(|c| c.is == Kind::Filled) {
            let may_be = self.is_off(c.at) || self.is_shown(|m| &m.shut);
            let Some(group) = group_at(body, c.at).filter(|_| may_be) else {
                continue;
            };
            let off = |other: NodeId| {
                let other = self.placed.get(&other);
                (self.placed.get(&c.at).zip(other)).is_some_and(|(c, other)| other.is_off_with(c))
            };
            let mut others = self.naming(body, &[group], c.at, &[Kind::Radio], by);
            others.retain(|way| way.at.is_none_or(|(at, _)| !off(at)));
            // In the one set that waits, whichever view each is in.
            let around = around.get_or_insert_with(|| crate::controls::parts_around(body));
            let mut parts = around.get(&c.at).cloned().unwrap_or_default();
            parts.extend(crate::controls::says(body, c.at, "disabled").then_some(c.at));
            let own = self.summaries.zip(self.def);
            let waits =
                |def| own.is_some_and(|(s, own)| s.markup.are_shut_together(own, &parts, def));
            others.retain(|way| !way.by.is_some_and(waits));
            let known = |way: &Way| way.at.filter(|(_, known)| *known);
            if others.is_empty() || others.iter().filter_map(known).any(|(at, _)| chosen(at)) {
                continue;
            }
            // Nobody can fill it in, so whether it is `checked` tells.
            let unfilled = Here {
                is: Kind::Limited,
                ..*c
            };
            out.push(self.itself(body, &unfilled, by));
        }
        out
    }

    /// The other radio buttons of the `group` of `n`.
    fn peers<'n>(
        &'n self,
        body: &'n Body,
        n: NodeId,
        group: &'n Called,
    ) -> impl Iterator<Item = NodeId> + 'n {
        let of = self.references.iter();
        let of = of.filter(move |(at, to)| *at != n && self.is_the_same(body, to, group));
        of.map(|(at, _)| *at)
            .filter(move |at| self.is_beside(n, *at) == Some(true))
    }

    /// **What raises an event by `kinds` whenever it can be used**: a control of
    /// `held`, a view or the `page` that always holds one, and a button elsewhere
    /// here that names the form. One radio button of a group does where another
    /// can be chosen.
    fn firm(
        &self,
        body: &Body,
        held: &Held,
        page: Option<&Here<DefId>>,
        kinds: &[Kind],
        outside: &[Way],
    ) -> Vec<NodeId> {
        let has_a_peer = |n: NodeId| {
            let group = group_at(body, n);
            !crate::controls::is_a_radio(body, n)
                || group.is_some_and(|group| self.has_a_peer(body, n, &group))
        };
        let here = held.controls.iter();
        let here = here.filter(|c| c.able && kinds.contains(&c.is) && has_a_peer(c.at));
        let holds = |view: DefId| {
            let always = self.summaries.map(|s| &s.markup.always);
            // That Enter presses one says neither that it can be pressed itself nor
            // that there is a field.
            let kinds = kinds.iter().filter(|k| **k != Kind::Default);
            always.is_some_and(|all| kinds.clone().any(|k| all.contains(&(view, *k))))
        };
        let views = held.views.iter().chain(page);
        let views = views.filter(|v| v.able && holds(v.is)).map(|v| v.at);
        let named = outside.iter().filter_map(|way| way.at);
        let named = named.filter(|(_, known)| *known).map(|(at, _)| at);
        here.map(|c| c.at).chain(views).chain(named).collect()
    }

    /// **When what is at `n` raises the event**, itself or by a `<label>`, as
    /// `ways_to_use` says it: a view does where it is there. None, where that is
    /// not known.
    fn raises(&self, body: &Body, raised: Raised, n: NodeId, surely: bool) -> Ways {
        let changes = raised == Raised::ByChanging;
        if let Some(known) = self.raises.borrow().get(&(n, changes, surely)) {
            return known.clone();
        }
        let out = self.found_to_raise(body, changes, n, surely);
        let mut known = self.raises.borrow_mut();
        known.insert((n, changes, surely), out.clone());
        out
    }

    /// The same, asked for the first time.
    fn found_to_raise(&self, body: &Body, changes: bool, n: NodeId, surely: bool) -> Ways {
        let Some(is) = self.placed.get(&n) else {
            return Rc::default();
        };
        let shown = self.shows_at(body, n);
        let loose = |def: &DefId| {
            let loose = |s: &Summaries| s.markup.loose.contains(def);
            self.summaries.is_none_or(loose)
        };
        let mut views = (shown.iter()).map(|(Shown::View(def) | Shown::Page(def))| def);
        // What a `disabled` `<fieldset>` leaves on.
        if !surely && views.any(loose) {
            return Rc::default();
        }
        if !surely && crate::controls::is_loose(body, n) {
            return match self.is_shown(|m| &m.apart) {
                true => Rc::default(),
                false => Rc::new(vec![is.pressed()]),
            };
        }
        let label = crate::controls::by_a_label(body, n, changes);
        match label.filter(|_| shown.is_empty()) {
            Some(sure) if sure || !surely => self.ways_to_use(body, n, surely),
            // A key on an option chooses that, whoever sees the list, off or not.
            _ if !surely && crate::controls::is_a(body, n, "select") && self.has_a_key(body, n) => {
                Rc::new(vec![is.itself(), is.there()])
            }
            _ => Rc::new(vec![is.itself()]),
        }
    }

    /// What of `held`, and of the `page` in its slot, is `beyond`: less each
    /// control, and each view that has none a `<label>` elsewhere may be of, or a
    /// key.
    fn beyond<'h>(
        &self,
        held: &Held,
        page: Option<&'h Here<DefId>>,
        kinds: &[Kind],
        beyond: &dyn Fn(NodeId) -> bool,
    ) -> (Held, Option<&'h Here<DefId>>) {
        let called = |view: DefId| {
            let of = self.summaries.and_then(|s| s.holds.get(&view));
            of.is_some_and(|of| kinds.iter().any(|k| of.get(k).is_some_and(|h| h.called)))
        };
        let views = |v: &&Here<DefId>| beyond(v.at) || called(v.is);
        let held = Held {
            controls: held
                .controls
                .iter()
                .filter(|c| beyond(c.at))
                .copied()
                .collect(),
            views: held.views.iter().filter(views).copied().collect(),
            pages: Vec::new(),
        };
        (held, page.filter(views))
    }

    /// **What tells that `x` has its event raised from outside while all of it is
    /// shut**: by a `<label>` of what is in it, a button of its form, or Enter in
    /// a field of that. What is beside it in the same section is shut with it. And
    /// may it be so where nobody can see its fields, which are asked for?
    fn told_outside(
        &self,
        body: &Body,
        x: &Handled,
        raised: Raised,
        page: Option<&Here<DefId>>,
        outside: &dyn Fn(&[Kind]) -> Vec<Way<'a>>,
        by: ExprId,
    ) -> (bool, Vec<Part<'a>>) {
        let kinds: &[Kind] = match raised {
            // A `<label>` presses what it is of.
            Raised::ByPressing => &[Kind::Focus],
            Raised::BySubmitting => &[Kind::Submit],
            Raised::ByChanging => &[Kind::Input, Kind::Choice],
            // All that tells it is told already of any other, and nothing that
            // is shut has the focus.
            _ => return (false, Vec::new()),
        };
        let is = self.placed.get(&x.at);
        let shown = is.map(Placed::shown).unwrap_or_default();
        if shown.is_empty() && !self.is_shown(|m| &m.shut) {
            return (false, Vec::new());
        }
        let unseen = std::cell::Cell::new(false);
        // Can what needs these be used while it is shut? What is in this body is
        // shut by what is around a use of this view, and of what is in another
        // that is not known.
        let apart = |needs: Option<&BTreeSet<Need>>| {
            let is_seen = match needs {
                Some(needs) => shown.is_subset(needs),
                None => shown.is_empty() && !self.is_shown(|m| &m.hid),
            };
            unseen.set(unseen.get() || !is_seen);
            !is_seen
        };
        // An `accesskey` works on what is hidden.
        let keyed = |is: bool| {
            unseen.set(unseen.get() || is && (!shown.is_empty() || self.is_shown(|m| &m.hid)));
            is
        };
        let is_keyed = |at: NodeId| keyed(self.has_a_key(body, at));
        // What nothing else uses now, its key may, where that is there.
        let by_key = |way: Way<'a>, is: bool| {
            if is {
                return Some(way);
            }
            way.at.filter(|(at, _)| is_keyed(*at))?;
            Some(Way {
                always: false,
                ..way
            })
        };
        let outside = |kinds: &[Kind]| {
            let ways = outside(kinds).into_iter();
            let ways = ways.filter_map(|way| match way.at {
                Some((at, _)) => {
                    let used = self.ways_to_use(body, at, false);
                    let is = used.iter().filter(|needs| apart(Some(needs))).count() > 0;
                    by_key(way, is)
                }
                None => apart(None).then_some(way),
            });
            ways.collect::<Vec<_>>()
        };
        // Each control in it that has a `<label>`, and each that a view holds.
        let mut ways = outside(kinds);
        for c in x.held.controls.iter().filter(|c| kinds.contains(&c.is)) {
            let itself = self.itself(body, c, by);
            if is_keyed(c.at) {
                ways.push(Way {
                    always: false,
                    ..itself
                });
            }
            let changes = raised == Raised::ByChanging;
            let Some(sure) = crate::controls::by_a_label(body, c.at, changes) else {
                continue;
            };
            let labels = self.labels_of(body, c.at, by).into_iter();
            let labels = labels.filter_map(|label| {
                let is = apart(self.labelled(c.at, &label, false).as_ref());
                by_key(label, is)
            });
            let labels: Vec<Way> = labels.collect();
            if labels.is_empty() {
                continue;
            }
            // Where one is always there, another is no matter.
            let mut way = self.itself(body, c, by);
            way.always &= sure;
            if labels.iter().all(|label| !label.always) {
                way.always = false;
                way.decided
                    .extend(labels.into_iter().flat_map(|label| label.decided));
            }
            ways.push(way);
        }
        let views = Held {
            views: x.held.views.clone(),
            ..Held::default()
        };
        let called = self.ways(body, &views, page, kinds, by).into_iter();
        let called = called.filter(|way| way.called && apart(None));
        ways.extend(called.map(|way| Way {
            always: false,
            ..way
        }));
        // Enter there presses the form's first button, though nobody sees it.
        let mut entered = match raised {
            Raised::BySubmitting => outside(&[Kind::Input]),
            _ => Vec::new(),
        };
        entered.retain(|way| {
            way.at
                .is_none_or(|(at, _)| crate::controls::is_entered(body, at))
        });
        let mut always = ways.iter().any(|way| way.always);
        let submits = &[Kind::Submit];
        if !entered.is_empty() {
            let mut buttons = self.ways(body, &x.held, page, &[Kind::Default], by);
            // Each outside is told above. Where there is none, one field alone submits
            // it: `raised` tells each.
            let there = buttons.iter().all(|way| way.always);
            // One that is off is there, and Enter does nothing.
            let mut off = self.ways(body, &self.may_be_off(x, page), None, submits, by);
            off.extend(outside(submits).into_iter().filter(|way| !way.always));
            always |= there && off.is_empty() && entered.iter().any(|way| way.always);
            buttons.extend(off);
            ways.extend(entered.into_iter().chain(buttons));
        }
        // One that is always there says nothing, but of which form it submits.
        let told = match always && (raised != Raised::BySubmitting || x.form) {
            true => Vec::new(),
            false => ways.into_iter().flat_map(|way| way.decided).collect(),
        };
        (unseen.get(), told)
    }

    /// May the control `n` be there and off?
    fn is_off(&self, n: NodeId) -> bool {
        self.placed.get(&n).is_some_and(Placed::is_off)
    }

    /// The buttons of the form `x` that may be there and off, and the views that
    /// hold one.
    fn may_be_off(&self, x: &Handled, page: Option<&Here<DefId>>) -> Held {
        let off = |v| self.summaries.is_some_and(|s| s.markup.off.contains(&v));
        let buttons = x.held.controls.iter();
        let views = x.held.views.iter().chain(page);
        Held {
            controls: buttons
                .filter(|c| c.is == Kind::Submit && self.is_off(c.at))
                .copied()
                .collect(),
            views: views.filter(|v| off(v.is)).copied().collect(),
            ..Held::default()
        }
    }

    /// **What tells that Enter presses a button in `x`** that nobody can see: a
    /// field of the form that the button is in. One that can be seen is pressed
    /// itself wherever Enter would press it.
    fn entered(
        &self,
        body: &Body,
        x: &Handled,
        page: Option<&Here<DefId>>,
        by: ExprId,
    ) -> Vec<Part<'a>> {
        // Each form, and the button in it, where that is written here.
        let mut forms = BTreeSet::new();
        for c in x.held.controls.iter().filter(|c| c.is == Kind::Default) {
            let form = self.form_of(body, c.at);
            let outside = form == Owner::Outside && self.is_shown(|m| &m.shut);
            if outside || self.unseen.contains(&c.at) {
                forms.insert((form, Some(c.at)));
            }
        }
        // What a view holds may be one that nobody sees. A field of a form that the
        // view has of its own is there to be pressed itself.
        for shown in x.held.views.iter().chain(page) {
            let held = Held {
                views: vec![*shown],
                ..Held::default()
            };
            if !self
                .ways(body, &held, None, &[Kind::Default], by)
                .is_empty()
            {
                forms.insert((self.form_of(body, shown.at), None));
            }
        }
        // Enter presses the first of a form's buttons.
        let asks = [Kind::Input, Kind::Default, Kind::Submit];
        let of = |held: &Held, kinds: &[Kind]| -> Vec<Way<'a>> {
            let pages = pages(held).into_iter();
            pages
                .flat_map(|page| self.ways(body, held, page, kinds, by))
                .collect()
        };
        let mut out = Vec::new();
        for (form, button) in forms {
            match form {
                Owner::None => {}
                Owner::Here(form) => {
                    let mut held = Held::of(body, &[form], &|n| self.shows_at(body, n));
                    let first = held.controls.iter();
                    let first = first.take_while(|c| Some(c.at) != button);
                    let first = first.filter(|c| asks[1..].contains(&c.is));
                    let first: Vec<_> = first.copied().collect();
                    // One that is always before it is the one that is pressed. In
                    // a checkbox, Enter passes by one that is disabled.
                    if button.is_some() && first.iter().any(|c| c.always && c.is == Kind::Submit) {
                        continue;
                    }
                    held.controls.retain(|c| c.is == Kind::Input);
                    held.controls.extend(first);
                    out.extend(of(&held, &asks));
                    let name = crate::controls::name_of(body, form);
                    out.extend(self.naming(body, name.as_slice(), form, &asks, by));
                }
                Owner::Outside => {
                    out.extend(of(&self.all, &asks));
                    // The form around this view, or the one that the button
                    // names: what is in it, and each field that names it.
                    let named = button.and_then(|n| match body.node(n) {
                        Node::Element { attrs, .. } => crate::controls::attribute(attrs, "form"),
                        _ => None,
                    });
                    let named = named.and_then(|a| a.value.text()).map(str::to_string);
                    let names = [
                        Called::by(Name::Form(None)),
                        Called::by(Name::Of(named.clone())),
                        Called::by(Name::Id(named)),
                    ];
                    out.extend(self.elsewhere_named(body, &names, x.at, &asks, by));
                }
            }
        }
        out.into_iter().flat_map(|w| w.decided).collect()
    }

    /// **The form that `n`, a button or a view here, is in.**
    fn form_of(&self, body: &Body, n: NodeId) -> Owner {
        let names = |n: NodeId| match body.node(n) {
            Node::Element { attrs, .. } => crate::controls::attribute(attrs, "form").is_some(),
            _ => false,
        };
        // One that names its form is in that one, wherever it is; so may one be
        // in a view.
        let named = |view: DefId| {
            let of = self.summaries.into_iter().flat_map(|s| {
                let shown = s.markup.all_shown([view]);
                let named = s.named.iter();
                named.filter(move |((_, d), of)| {
                    shown.contains(d) && of.contains_key(&Kind::Default)
                })
            });
            of.count() > 0
        };
        let views = self.shows_at(body, n);
        let elsewhere = views.iter().any(|shown| {
            let (Shown::View(view) | Shown::Page(view)) = shown;
            named(*view)
        });
        if names(n) || elsewhere {
            return Owner::Outside;
        }
        let all = body.walk_markup(&body.markup());
        let forms = all
            .into_iter()
            .filter(|f| matches!(body.node(*f), Node::Element { tag, .. } if tag == "form"));
        // The last of those around it is the nearest.
        let mut around = forms.filter(|f| *f != n && body.walk_markup(&[*f]).contains(&n));
        match around.next_back() {
            Some(form) => Owner::Here(form),
            None if self.is_shown(|m| &m.in_a_form) => Owner::Outside,
            None => Owner::None,
        }
    }

    /// What the attributes of `x`, which `h` is on, say of its use. As a
    /// control it is changed, or pressed, or no more than has the focus.
    fn own_uses(&self, body: &Body, x: &Handled, h: &Handler) -> Vec<Part<'a>> {
        match h.raised {
            Raised::ByChanging => self.uses_of(body, x.at, &[Kind::Input, Kind::Choice]),
            Raised::Somehow | Raised::ByClosing => self.uses_of(body, x.at, &Kind::ALL),
            Raised::ByPressing => {
                let mut out = self.uses_of(body, x.at, &[Kind::Seen]);
                // What nobody sees is pressed by a key on anything in it, and so is a
                // button that is `disabled`, and by Enter on a link in that.
                let off = self.is_off(x.at) || self.is_shown(|m| &m.shut);
                if off && crate::controls::is_a(body, x.at, "button") {
                    let keys = self.within(body, x.at, &[Kind::AnyKey], h.at);
                    let focus = self.within(body, x.at, &[Kind::Focus], h.at);
                    // Enter in a field there presses nothing around it.
                    let link = self.held_in(body, x.at).controls.into_iter().any(|c| {
                        c.is == Kind::Focus && c.always && crate::controls::is_a(body, c.at, "a")
                    });
                    for (keys, focus) in keys.into_iter().zip(focus) {
                        let enough = link || keys.iter().any(|way| way.always);
                        let ways = keys.into_iter().chain(focus).filter(|_| !enough);
                        out.extend(ways.flat_map(|way| way.decided));
                    }
                } else if self.may_be_pressed_unseen(body, x.at)
                    && !self.is_pressed_by_a_key(body, x.at)
                {
                    out.extend(self.pressed_within(body, x.at, &[Kind::AnyKey], h.at));
                }
                out
            }
            _ => self.uses_of(body, x.at, &[Kind::Focus]),
        }
    }

    /// The keys in `x` that press it and that `own_uses` does not tell of: less those
    /// in a button or a link that whoever has the key can press.
    fn keys_apart(
        &self,
        body: &Body,
        x: &Handled,
        page: Option<&Here<DefId>>,
        by: ExprId,
    ) -> Vec<Way<'a>> {
        if self.may_be_pressed_unseen(body, x.at) {
            return Vec::new();
        }
        let pressed = body.walk_markup(&[x.at]).into_iter();
        let pressed = pressed.filter(|n| crate::controls::is_there_to_press(body, *n));
        // A link in a button that is off is no way to press what is around that.
        let (unseen, seen): (Vec<_>, Vec<_>) =
            pressed.partition(|n| self.may_be_pressed_unseen(body, *n));
        let unseen: BTreeSet<NodeId> = body.walk_markup(&unseen).into_iter().collect();
        let within = body.walk_markup(&seen).into_iter();
        let within: BTreeSet<NodeId> = within.filter(|n| !unseen.contains(n)).collect();
        let mut held = Held {
            pages: Vec::new(),
            ..x.held.clone()
        };
        held.controls.retain(|c| !within.contains(&c.at));
        held.views.retain(|v| !within.contains(&v.at));
        self.ways(body, &held, page, &[Kind::AnyKey], by)
    }

    /// Does a key of its own, that all have, press `n`? One on a `<label>` presses
    /// what that is of.
    fn is_pressed_by_a_key(&self, body: &Body, n: NodeId) -> bool {
        crate::controls::always_has_a_key(body, n) && !crate::controls::is_a(body, n, "label")
    }

    /// May `n` be there where nobody sees it, or be a button that is off?
    fn may_be_pressed_unseen(&self, body: &Body, n: NodeId) -> bool {
        let hides = |is: &Placed| !is.shown().is_empty();
        let off = self.is_off(n) || self.is_shown(|m| &m.shut);
        self.placed.get(&n).is_some_and(hides)
            || self.is_shown(|m| &m.hid)
            || off && crate::controls::is_a(body, n, "button")
    }

    /// **What the event given to `h`, a handler on `x`, hands back**: what the
    /// control that raised it was shown as its value, and which of those it
    /// may be. Until 2026-12-29 `<input value={me} on:blur={e =>
    /// place(e.value)}>` sent a reader's own value as nobody's.
    fn hands_back(&self, body: &Body, x: &Handled, h: &Handler) -> Vec<(Label, ExprId)> {
        // Not what the handler is told already: what its element is under, and
        // what that says of its own use.
        let around = self.reached(x.at).into_iter();
        let around = around.chain(self.own_uses(body, x, h));
        let around = around.fold(Label::public(), |all, (l, ..)| all.join(&l));
        let kinds = h.hands_back(&x.kinds);
        let own = (x.held.controls.iter()).filter(|c| c.at == x.at && kinds.contains(&c.is));
        let ways = match h.raised {
            Raised::ByLeaving => own.map(|c| self.control(body, c, h.at)).collect(),
            _ => pages(&x.held)
                .into_iter()
                .flat_map(|page| self.ways(body, &x.held, page, &kinds, h.at))
                .chain(match h.raised {
                    Raised::ByChanging => Vec::new(),
                    _ => self.naming(body, &x.names, x.at, &kinds, h.at),
                })
                .collect::<Vec<Way<'a>>>(),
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
        let mut out = BTreeMap::new();
        for kind in Kind::ALL {
            let mut ways = self.ways(body, &self.all, None, &[kind], body.root);
            if kind == Kind::Limited {
                let here = Some(&BTreeSet::new());
                ways.extend(self.asked_while_off(body, &self.all, here, body.root));
            }
            if ways.is_empty() {
                continue;
            }
            // Where one is always there to press, another is no matter.
            if matches!(kind, Kind::Seen | Kind::Text) && ways.iter().any(|way| way.always) {
                ways.retain(|way| way.always);
            }
            out.insert(kind, self.handed(body, name, &ways));
        }
        out
    }

    /// **What each element here that acts on another tells it**, and what each
    /// `<datalist>` suggests, by what it calls it (`Summaries::named`).
    pub fn named(&self, body: &Body, name: &str) -> Vec<(Name, Kind, Handed)> {
        let mut out = Vec::new();
        for (at, to) in &self.references {
            // What is in it here asks it here, and what a view there shows asks
            // by the view.
            let views = || {
                let within = body.walk_markup(&[*at]).into_iter();
                let shown =
                    within.flat_map(|n| self.shows_at(body, n).into_iter().map(move |s| (n, s)));
                shown.map(|(n, Shown::View(def) | Shown::Page(def))| (n, Some(def)))
            };
            // A `<label>` is of the first control in it, which may be before the view.
            let to: Vec<(Name, Vec<Part>)> = match &to.name {
                Name::Label(_) => views()
                    .map(|(n, def)| {
                        let before = self.before(body, Some(*at), n, body.root);
                        (Name::Label(def), before)
                    })
                    .collect(),
                Name::Form(_) => views()
                    .map(|(_, def)| (Name::Form(def), Vec::new()))
                    .collect(),
                to => vec![(to.clone(), Vec::new())],
            };
            let Some((first, _)) = to.first() else {
                continue;
            };
            for (is, way) in self.acting(body, *at, first, &Kind::ALL, body.root) {
                let handed = self.handed(body, name, &[way]);
                for (to, before) in &to {
                    let mut handed = handed.clone();
                    for told in before.iter().map(|part| self.part(body, name, part)) {
                        handed.decided.join(&told);
                        handed.value.join(&told);
                    }
                    out.push((to.clone(), is, handed));
                }
            }
        }
        // A `<label>` around this view is around each that this shows.
        if let Some((summaries, own)) = self.summaries.zip(self.def) {
            let around = called(&summaries.named, &Name::Label(Some(own)));
            let within = body.walk_markup(&body.markup()).into_iter();
            for n in within.filter(|_| !around.is_empty()) {
                for Shown::View(def) | Shown::Page(def) in self.shows_at(body, n) {
                    let before = self.before(body, None, n, body.root);
                    for (is, handed) in around.iter().flat_map(|(_, of)| of.iter()) {
                        let mut handed = handed.clone();
                        for told in before.iter().map(|part| self.part(body, name, part)) {
                            handed.decided.join(&told);
                            handed.value.join(&told);
                        }
                        out.push((Name::Label(Some(def)), *is, handed));
                    }
                }
            }
        }
        for n in body.walk_markup(&body.markup()) {
            if let Node::Element { tag, .. } = body.node(n)
                && tag == "datalist"
                && let Some(id) = crate::controls::name_of(body, n)
            {
                let held = Held::of(body, &[n], &|n| self.shows_at(body, n));
                let mut ways = self.ways(body, &held, None, &[Kind::Option], body.root);
                ways.extend(id.from.map(|e| Way {
                    decided: vec![(self.label(body, e), e, None)],
                    ..Way::default()
                }));
                out.push((id.name, Kind::Option, self.handed(body, name, &ways)));
            }
        }
        // That this view is shown decides it, wherever the name is read.
        if let Some(used) = self.used {
            for (.., handed) in &mut out {
                let shown = |r: &Restriction| used.shown.by(r).cloned();
                let span = body.expr_span(body.root);
                let told = self.told(name, span, &used.shown.label(), shown);
                handed.decided.join(&told);
                handed.value.join(&told);
            }
        }
        out
    }

    /// What `ways` tell another body, as this one, `name`, does.
    fn handed(&self, body: &Body, name: &str, ways: &[Way<'a>]) -> Handed {
        let mut handed = Handed {
            called: ways.iter().any(|way| way.called),
            ..Handed::default()
        };
        for way in ways {
            for part in &way.decided {
                let told = self.part(body, name, part);
                handed.decided.join(&told);
                handed.value.join(&told);
            }
            for part in &way.value {
                handed.value.join(&self.part(body, name, part));
            }
        }
        handed
    }

    /// One part of a way, as this body, `name`, tells it.
    fn part(&self, body: &Body, name: &str, (label, at, of): &Part<'a>) -> Told {
        let from = |r: &Restriction| match of {
            Some(told) => told.by(r).cloned(),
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

    /// Each expression's conditions, from where the body's work begins down.
    fn conditions_of(&mut self, body: &Body) {
        let mut out = BTreeMap::new();
        for at in body.work() {
            self.under(body, at, &(Label::public(), at), &mut out);
        }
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
            let mut inner = pc.clone();
            // A popover is shut until something opens it, and a dialog may be.
            if crate::controls::is_opened(body, n) {
                let name = crate::controls::name_of(body, n);
                let ways = self.naming(body, name.as_slice(), n, &[Kind::Names], body.root);
                // A button that anyone can press opens it for anyone.
                let shown = !self.is_shown(|m| &m.shut) && ways.iter().any(|way| way.always);
                for (told, by, _) in ways.into_iter().flat_map(|w| w.decided) {
                    if !shown {
                        inner = self.shut_by(body, &inner, &told, by);
                    }
                }
            }
            // What a switch leaves on, and what that is under.
            let mut spared: Option<(NodeId, Under)> = None;
            // What opens a `<details>` is a summary, where it has one to use.
            let (by, views) = crate::controls::opened_by(body, n, &|n| self.may_head(body, n));
            if let Node::Element {
                tag,
                attrs,
                children,
                ..
            } = node
                && tag == "details"
                && !crate::controls::opens(body, attrs, children)
            {
                let on = crate::controls::spared(body, tag, "open", children);
                spared = on.map(|c| (c, inner.clone()));
                // A key in one that nobody sees opens it too.
                for c in crate::controls::summaries_in(body, children) {
                    let own = match crate::controls::has_a_key(body, c) {
                        true => self.uses_of(body, c, &[Kind::Key]),
                        false => Vec::new(),
                    };
                    let keys = match crate::controls::always_has_a_key(body, c) {
                        true => Vec::new(),
                        false => self.pressed_within(body, c, &[Kind::Key], body.root),
                    };
                    for (told, e, _) in own.into_iter().chain(keys) {
                        inner = self.shut_by(body, &inner, &told, e);
                    }
                }
            }
            for e in by {
                inner = self.shut_by(body, &inner, &self.label(body, e), e);
            }
            for shown in views.iter().flat_map(|v| self.shows_at(body, *v)) {
                let (Shown::View(def) | Shown::Page(def)) = shown;
                let of = self.summaries.and_then(|s| s.holds.get(&def));
                if let Some(handed) = of.and_then(|of| of.get(&Kind::Focus)) {
                    inner = deeper(&inner, &handed.decided.label(), body.root);
                }
            }
            for (at, e) in node.exprs() {
                let mut cur = inner.clone();
                if at == crate::hir::Position::Handler {
                    for (told, by) in self.raised(body, e) {
                        cur = self.shut_by(body, &cur, &told, by);
                    }
                }
                cur = deeper(&cur, &left.0, left.1);
                let l = self.under(body, e, &cur, out);
                *left = deeper(left, &l.0, l.1);
                let told = self.label(body, e);
                match node {
                    // A view holds no handler here: its prop decides nothing.
                    Node::Element { .. } if !self.shows_at(body, n).is_empty() => {}
                    Node::Element {
                        tag,
                        attrs,
                        children,
                        ..
                    } => {
                        let of =
                            |a: &&crate::hir::Attr| matches!(a.value, AttrValue::Expr(x) if x == e);
                        // What a handler does is not whether it is there.
                        let Some(named) = attrs.iter().find(of).filter(|a| a.event().is_none())
                        else {
                            continue;
                        };
                        let named = &named.name;
                        if !crate::controls::switches(body, n, named) {
                            continue;
                        }
                        let on = crate::controls::spared(body, tag, named, children);
                        spared = match (spared, on) {
                            (Some((c, under)), None) => {
                                Some((c, self.shut_by(body, &under, &told, e)))
                            }
                            (None, Some(c)) => Some((c, inner.clone())),
                            (spared, _) => spared,
                        };
                        inner = self.shut_by(body, &inner, &told, e);
                    }
                    Node::Block { .. } | Node::Branch { .. } => {
                        inner = self.shut_by(body, &inner, &told, e);
                    }
                    Node::Text(_) | Node::Interpolation(_) => {}
                }
            }
            match node {
                Node::Element { tag, children, .. } => {
                    let has_a_first = crate::controls::leaves_its_legend(body, n);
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
                        let part = match has_a_first {
                            true => self.as_the_first(body, children, c, part),
                            false => part.clone(),
                        };
                        self.shown_under(body, &[c], &part, left, out);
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

    /// **What `n`, one of the `children` of a `<fieldset>` that may be `disabled`, is
    /// under**: the first `<legend>` is left on, so that a `<legend>` can be used
    /// tells what decides which that is. Nothing beside them waits on it.
    fn as_the_first(&self, body: &Body, children: &[NodeId], n: NodeId, pc: &Under) -> Under {
        let heads = |n: NodeId| self.may_head(body, n);
        let mut out = pc.clone();
        if !crate::controls::may_be_first(body, n, "legend", &heads) {
            return out;
        }
        let (by, views) = crate::controls::which_is_first(body, children, "legend", &heads);
        for e in by {
            out = self.shut_by(body, &out, &self.label(body, e), e);
        }
        // Which has one a view asks of its own; that what is in that can be used while
        // the rest cannot, it does not.
        for (v, shown) in views
            .iter()
            .flat_map(|v| self.shows_at(body, *v).into_iter().map(|s| (*v, s)))
        {
            let (Shown::View(def) | Shown::Page(def)) = shown;
            let of = self.summaries.and_then(|s| s.holds.get(&def));
            let kinds = [Kind::Focus, Kind::Heads].into_iter();
            for kind in kinds.filter(|kind| *kind == Kind::Focus || v != n) {
                if let Some(handed) = of.and_then(|of| of.get(&kind)) {
                    out = deeper(&out, &handed.decided.label(), body.root);
                }
            }
        }
        out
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
            Expr::Template { roots, .. } if self.is_shown(|m| &m.apart) => {
                for &n in roots {
                    let pc = self.as_the_first(body, roots, n, pc);
                    self.shown_under(body, &[n], &pc, &mut left, out);
                }
            }
            Expr::Template { roots, .. } => {
                self.shown_under(body, roots, pc, &mut left, out);
            }
            // A `return` in a clause of a held resource gives back that clause's
            // value and decides nothing after it (ADR-0251): only a `?` does.
            Expr::Keyword {
                keyword,
                block: Some(block),
                ..
            } if keyword == "resource" => {
                for c in body.children(id).into_iter().filter(|c| c != block) {
                    let cur = deeper(pc, &left.0, left.1);
                    also(&mut left, &self.under(body, c, &cur, out));
                }
                out.insert((*block).into(), deeper(pc, &left.0, left.1));
                let clauses = match body.expr(*block) {
                    Expr::Block { stmts } => stmts.clone(),
                    _ => vec![*block],
                };
                for s in clauses {
                    let cur = deeper(pc, &left.0, left.1);
                    self.under(body, s, &cur, out);
                    for (at, value) in tries(body, s) {
                        if let Some(when) = out.get(&at.into()) {
                            also(&mut left, when);
                        }
                        left = deeper(&left, &self.label(body, value), value);
                    }
                }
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
        let logs = done.logs || sig.effects.iter().any(|e| is_public_log(e));
        let any = |p: &Option<TypeResolution>| {
            let stated = p.as_ref().and_then(TypeResolution::resolved);
            stated.is_none_or(takes_any)
        };
        Function {
            logs,
            // A `host` function has no body to answer for what it is given.
            takes_any: logs && (self.sigs.is_host(sig.definition) || sig.params.iter().any(any)),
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
                any: callee.hands_any || (0..given.len()).any(|i| i != index && gives[i].hands_any),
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
            Expr::Lambda {
                body: inner,
                params,
                ..
            } => {
                let done = self.does(body, *inner).join(&self.answers(body, *inner));
                // Its own calls answer for what it is given where the type of
                // that is known, and say nothing of it where it is not.
                let own = patterns(body, params);
                let unsaid = |id: ExprId| {
                    let named = self.types.lexical().binder(id);
                    named.is_some_and(|b| own.contains(&b)) && self.unsaid(&self.known(body, id))
                };
                let unsaid = done.logs && body.walk_from(*inner).into_iter().any(unsaid);
                // And what it answers may be a function that takes any.
                Function {
                    takes_any: done.takes_any || unsaid,
                    ..done
                }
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
            if let Expr::Binary {
                op: BinOp::Cmp(_),
                lhs,
                rhs,
            } = body.expr(id)
                && !self.tells_nothing(body, *lhs)
                && !self.tells_nothing(body, *rhs)
            {
                // The two are of one type, which either may say.
                let sides = [lhs, rhs].map(|side| self.known(body, *side));
                let unsaid = sides.iter().all(|t| self.unsaid(t));
                for side in &sides {
                    self.parameters(side, &mut out.compares.of);
                }
                out.compares.any |= unsaid;
            }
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
            for ty in self.compared_by(body, &site, &callee) {
                self.parameters(&ty, &mut out.compares.of);
                out.compares.any |= self.unsaid(&ty);
            }
            if callee.given {
                out.given = true;
                out.around |= callee.around;
                out.hands_a_logger |= callee.hands_a_logger || values.iter().any(|(_, f)| f.logs);
                out.hands_any |= callee.hands_any || values.iter().any(|(_, f)| f.takes_any);
                out.hands_whole = values
                    .iter()
                    .fold(out.hands_whole.join(&callee.hands_whole), |l, (v, _)| {
                        l.join(&self.inside(body, *v))
                    });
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
                let others = || (0..values.len()).filter(|i| *i != fed.index);
                out.hands_a_logger |= fed.a_logger || others().any(|i| values[i].1.logs);
                out.hands_any |= fed.any || others().any(|i| values[i].1.takes_any);
                out.hands_whole = others().fold(out.hands_whole.clone(), |l, i| {
                    l.join(&self.inside(body, values[i].0))
                        .join(&values[i].1.hands_whole)
                });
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
                    whole: self.whole(body, &site, &callee),
                });
            }
            for fed in self.fed(body, &site) {
                let value = site.given[fed.index].value;
                let function = self.function(body, value);
                if matches!(body.expr(value), Expr::Lambda { .. }) {
                    // Its own calls are read where they are, and say nothing
                    // of what is in a value whose type its text does not say.
                    let whole = self.handed_whole(body, &site, fed.index, &function);
                    if !whole.is_empty() {
                        out.push(Sink {
                            at: id,
                            names: value,
                            reaching: Vec::new(),
                            handed: None,
                            whole,
                        });
                    }
                    continue;
                }
                if fed.a_logger {
                    // It gives what it holds to one that logs.
                    out.push(Sink {
                        at: id,
                        names: value,
                        reaching: vec![(value, function.hands.clone())],
                        handed: None,
                        whole: Vec::from_iter(self.held(value, &function.hands_whole, fed.any)),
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
                let whole = self.handed_whole(body, &site, fed.index, &function);
                reaching.push((value, function.chosen));
                out.push(Sink {
                    at: id,
                    names: value,
                    reaching,
                    handed: Some((site.named, callee.hands.clone())),
                    whole,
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
                    whole: Vec::new(),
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

    /// **What is known of the type of `id`**, by the checker's typer, and
    /// where that says nothing, by the function written here: a `fn() { c }`
    /// kept in a `let` gives a `Creds`, which no annotation states.
    pub(crate) fn known(&self, body: &Body, id: ExprId) -> Ty {
        self.known_within(body, id, &mut BTreeSet::new())
    }

    fn known_within(&self, body: &Body, id: ExprId, within: &mut BTreeSet<ExprId>) -> Ty {
        let known = self.types.known(body, id);
        if !matches!(known, Ty::Unknown) || !within.insert(id) {
            return known;
        }
        let answered = |f: Ty| match f {
            Ty::Builtin(Builtin::Function, mut shape) => shape.pop().unwrap_or(Ty::Unknown),
            _ => Ty::Unknown,
        };
        match body.expr(id) {
            Expr::Name(_) => match self
                .types
                .lexical()
                .binder(id)
                .and_then(|b| self.lets.get(&b))
            {
                Some(init) => self.known_within(body, *init, within),
                None => known,
            },
            Expr::Lambda {
                params,
                body: inner,
                ..
            } => {
                let params = crate::values::lambda_params(body, params);
                let mut shape = vec![Ty::Unknown; params.len()];
                shape.push(self.known_within(body, *inner, within));
                Ty::Builtin(Builtin::Function, shape)
            }
            Expr::Block { stmts } => match stmts.last() {
                Some(last) => self.known_within(body, *last, within),
                None => known,
            },
            Expr::Call { callee, .. } => answered(self.known_within(body, *callee, within)),
            Expr::Binary {
                op: BinOp::Pipe,
                rhs,
                ..
            } => match body.expr(*rhs) {
                Expr::Call { .. } => self.known_within(body, *rhs, within),
                _ => answered(self.known_within(body, *rhs, within)),
            },
            _ => known,
        }
    }

    /// What the value of `id` is, and what is in it.
    pub(crate) fn all_of(&self, body: &Body, id: ExprId) -> Label {
        self.label(body, id).join(&self.inside(body, id))
    }

    /// What is in the value of `id`, which its own label does not say.
    pub fn inside(&self, body: &Body, id: ExprId) -> Label {
        self.sigs.inside_known(&self.known(body, id))
    }

    /// Is part of `ty` not said here?
    fn unsaid(&self, ty: &Ty) -> bool {
        match ty {
            Ty::Primitive(_) => false,
            Ty::Unknown | Ty::Var(_) | Ty::Any => true,
            Ty::Parameter { binder, .. } => !self.types.binds(*binder),
            Ty::Builtin(_, args) | Ty::Nominal(_, args) => args.iter().any(|a| self.unsaid(a)),
        }
    }

    /// Each type parameter of this declaration a value of type `ty` may hold
    /// one of.
    fn parameters(&self, ty: &Ty, out: &mut BTreeSet<(DefId, u32)>) {
        if let Ty::Parameter { binder, index } = ty
            && self.types.binds(*binder)
        {
            out.insert((*binder, *index));
        }
        for arg in self.sigs.held(ty) {
            self.parameters(arg, out);
        }
    }

    /// Is `id` a value with nothing in it, `None`, `[]` or `State.Empty`?
    /// What is the same as it has nothing in it either, and what is not says
    /// only that.
    fn tells_nothing(&self, body: &Body, id: ExprId) -> bool {
        use crate::values::{bare_case, case_named_at};
        let (ws, lexical) = (self.sigs.workspace(), self.types.lexical());
        let empty = |(def, case): (DefId, usize)| {
            let cases = self.sigs.type_decl(def).and_then(|t| t.variants.as_ref());
            cases
                .and_then(|cases| cases.get(case))
                .is_some_and(|(_, payload)| payload.is_empty())
        };
        let at = self.sigs.unit_of(self.module);
        match body.expr(id) {
            Expr::List { items } => items.is_empty(),
            Expr::Name(n) if lexical.binder(id).is_none() => {
                n == "None"
                    || at
                        .and_then(|at| bare_case(self.sigs, ws, at, n))
                        .is_some_and(empty)
            }
            Expr::Name(_) => {
                let kept = lexical.binder(id).and_then(|b| self.lets.get(&b));
                kept.is_some_and(|init| self.tells_nothing(body, *init))
            }
            Expr::Field { .. } => {
                let case = at.and_then(|at| case_named_at(self.sigs, ws, at, body, lexical, id));
                matches!(case, Some(CaseNamed::Case(def, case)) if empty((def, case)))
            }
            _ => false,
        }
    }

    /// **What the function `site` calls is given all of**, to write to a
    /// public log, of a type its own text does not say. Where the text says
    /// `c: Creds`, its body answers for what of `c` it writes; where it says
    /// `x: T`, only the call says what `x` holds.
    fn whole(&self, body: &Body, site: &Site<'_>, callee: &Function) -> Vec<Whole> {
        let mut out = Vec::new();
        for g in &site.given {
            let ty = self.known(body, g.value);
            // What its own text says of it, and where it says nothing. One
            // with no text, a `host` function's, answers for none of it.
            let says = match (site.callee, g.parameter) {
                (Callee::Declared(sig), Some(at)) => {
                    if !self.writes(sig, site.called, at) {
                        continue;
                    }
                    stated(sig, at).filter(|_| !self.sigs.is_host(sig.definition))
                }
                (Callee::Value(_), _) if !callee.takes_any => continue,
                _ => None,
            };
            let given = self.given_of(says, ty).into_iter();
            out.extend(given.map(|(_, ty)| (g.value, ty)));
        }
        self.telling(out)
    }

    /// What is given of a value of type `ty` where the callee says it takes
    /// `stated`: what each type parameter there stands for, where the value
    /// may hold one, and all of it where nothing is said.
    fn given_of(&self, stated: Option<&ResolvedType>, ty: Ty) -> Vec<(Option<ResolvedType>, Ty)> {
        let Some(stated) = stated else {
            return vec![(None, ty)];
        };
        let mut bound = Vec::new();
        stands_for(stated, &ty, &|d, i| self.sigs.holds(d, i), &mut bound);
        let bound = bound.into_iter();
        bound.map(|(p, ty)| (Some(p), ty)).collect()
    }

    /// **What `site`'s callee may give all of to `function`**, the value it is
    /// given at `index`: what the callee says it calls it with, `fn(Creds)`,
    /// what stands for `T` in `fn(T)` among the call's other values, and what
    /// each other function there gives one it is given.
    fn handed_whole(
        &self,
        body: &Body,
        site: &Site<'_>,
        index: usize,
        function: &Function,
    ) -> Vec<Whole> {
        if !function.takes_any {
            return Vec::new();
        }
        let value = |i: usize| site.given[i].value;
        let others = || (0..site.given.len()).filter(|i| *i != index);
        let says = |i: usize| match site.callee {
            Callee::Declared(sig) => stated(sig, site.given[i].parameter?),
            Callee::Value(_) => None,
        };
        let taken = says(index).filter(|t| t.as_builtin() == Some(Builtin::Function));
        let mut out = Vec::new();
        let mut held = Vec::new();
        for i in others() {
            let hands = self.function(body, value(i)).hands_whole;
            held.extend(self.held(value(i), &hands, true));
        }
        if let Some((_, takes)) = taken.and_then(|t| t.args().split_last()) {
            out.extend(takes.iter().map(|t| (value(index), Ty::of(t))));
            for i in others() {
                let given = self.given_of(says(i), self.known(body, value(i)));
                // Of a parameter that says nothing, anything may be.
                let given = given.into_iter().filter(|(p, _)| {
                    (p.as_ref()).is_none_or(|p| takes.iter().any(|t| mentions(t, p)))
                });
                out.extend(given.map(|(_, ty)| (value(i), ty)));
            }
        } else {
            // It says nothing of what it calls it with. What it does of a
            // value of a type it states, its own text says.
            let hands = self.called(body, site).hands_whole;
            held.extend(self.held(site.named, &hands, true));
            let host =
                matches!(site.callee, Callee::Declared(s) if self.sigs.is_host(s.definition));
            for i in others() {
                let says = says(i).filter(|_| !host);
                let given = self.given_of(says, self.known(body, value(i)));
                out.extend(given.into_iter().map(|(_, ty)| (value(i), ty)));
            }
        }
        let mut out = self.telling(out);
        out.extend(held);
        out
    }

    /// Each of `whole` that holds something private.
    fn telling(&self, whole: Vec<(ExprId, Ty)>) -> Vec<Whole> {
        let telling = whole.into_iter().map(|(at, ty)| Whole {
            at,
            holds: self.sigs.inside_known(&ty),
            ty: Some(ty),
        });
        telling.filter(|w| !w.holds.is_public()).collect()
    }

    /// What the function `at` gives all of to one it is given, that takes any.
    fn held(&self, at: ExprId, holds: &Label, any: bool) -> Option<Whole> {
        (any && !holds.is_public()).then(|| Whole {
            at,
            ty: None,
            holds: holds.clone(),
        })
    }

    /// Is `ty` the type of the value `id` itself, and not of what a function
    /// it names is called with?
    pub fn is_a(&self, body: &Body, id: ExprId, ty: &Ty) -> bool {
        let known = self.known(body, id).key();
        known.is_some() && known == ty.key()
    }

    /// Does what `sig` is given at `at` reach a public log it writes to? Where
    /// its row says that it writes to one, everything it is given does.
    fn writes(&self, sig: &Signature, called: bool, at: usize) -> bool {
        called && sig.effects.iter().any(|e| is_public_log(e))
            || self
                .summaries
                .and_then(|s| s.reach.get(&sig.definition))
                .is_some_and(|r| r.contains(&at))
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
        if !self.writes(sig, called, at) {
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

    /// **What a call's answer tells of what is in the values it is given**:
    /// nothing, unless the callee, or a function it is given, compares values
    /// of a type its own text does not say.
    fn compared(&self, body: &Body, id: ExprId) -> Label {
        let Some(site) = self.site(body, id) else {
            return Label::public();
        };
        let compared = self.compared_by(body, &site, &self.called(body, &site));
        let compared = compared.iter().map(|ty| self.sigs.inside_known(ty));
        compared.fold(Label::public(), |l, told| l.join(&told))
    }

    /// The type of each value `site`'s call compares, as far as the values it
    /// is given say: what stands for `K` where its callee compares `K`s, and
    /// every one of them where that is not known.
    fn compared_by(&self, body: &Body, site: &Site<'_>, callee: &Function) -> Vec<Ty> {
        let known = |g: &Given| self.known(body, g.value);
        let every = || site.given.iter().map(known).collect();
        // A function written here compares what this one's own text says it
        // does: the `K`s of this declaration, whoever calls it.
        let given = site.given.iter();
        let given: Vec<Compared> = given
            .map(|g| self.function(body, g.value).compares)
            .collect();
        let binds = |binder: &DefId| self.types.binds(*binder);
        let bound = |c: &Compared| c.of.iter().all(|(d, _)| binds(d));
        if callee.compares.any || given.iter().any(|c| c.any || !bound(c)) {
            return every();
        }
        let mut out = Vec::new();
        for (binder, index) in &callee.compares.of {
            let Callee::Declared(sig) = site.callee else {
                // One written here compares what the `==` in it says.
                if binds(binder) {
                    continue;
                }
                return every();
            };
            let mut bound = Vec::new();
            for g in &site.given {
                if let Some(p) = g.parameter.and_then(|at| stated(sig, at)) {
                    stands_for(p, &known(g), &|_, _| true, &mut bound);
                }
            }
            bound.retain(|(p, _)| mentions_at(p, (*binder, *index)));
            let said = bound.iter().any(|(_, ty)| !self.unsaid(ty));
            if !said && !binds(binder) {
                return every();
            }
            out.extend(bound.into_iter().map(|(_, ty)| ty));
        }
        out
    }

    fn label_of(&self, body: &Body, id: ExprId) -> Label {
        self.made_of(body, id).join(&self.compared(body, id))
    }

    fn made_of(&self, body: &Body, id: ExprId) -> Label {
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
            // Two records are the same where all that is in them is, so what
            // is in them is in the answer.
            Expr::Binary {
                op: BinOp::Cmp(_),
                lhs,
                rhs,
            } => {
                let told = self.label(body, *lhs).join(&self.label(body, *rhs));
                if self.tells_nothing(body, *lhs) || self.tells_nothing(body, *rhs) {
                    return told;
                }
                told.join(&self.inside(body, *lhs))
                    .join(&self.inside(body, *rhs))
            }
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
            Expr::Lambda { body: inner, .. } => self.value_of_body(body, *inner),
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
    given: Vec<(usize, Label)>,
    def: Option<DefId>,
}

/// What a view's parameters carry, besides what their types say.
#[derive(Clone, Copy)]
enum Props<'g> {
    Untold,
    /// What its uses give it, and what decides that it is shown.
    ByItsUses,
    /// Of these, by their places, and nothing of what shows it.
    These(&'g [(usize, Label)]),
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
struct Way<'a> {
    /// What it hands back.
    value: Vec<Part<'a>>,
    /// What decides that it is there and can be used.
    decided: Vec<Part<'a>>,
    /// Nothing does.
    always: bool,
    /// What acts on it from outside, where that is in this body, and whether it
    /// is known to act on this.
    at: Option<(NodeId, bool)>,
    /// As `Handed` has it.
    called: bool,
    /// The other body that it is in.
    by: Option<DefId>,
}

/// The form that a button is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Owner {
    /// None that this body is known to be in.
    None,
    Here(NodeId),
    /// One around this view, or one that the button names.
    Outside,
}

/// Each page that the slot in some markup may show, or none where it has none.
fn pages(held: &Held) -> Vec<Option<&Here<DefId>>> {
    match held.pages.as_slice() {
        [] => vec![None],
        pages => pages.iter().map(Some).collect(),
    }
}

/// The control `at`, which names another element.
fn named(at: NodeId, is: Kind) -> Here<Kind> {
    Here {
        at,
        is,
        always: false,
        able: false,
        around: Place {
            shut: true,
            hid: true,
            ..Place::default()
        },
    }
}

/// Those of `named` that may be called `name`.
fn called<'a>(
    named: &'a BTreeMap<(Name, DefId), BTreeMap<Kind, Handed>>,
    name: &Name,
) -> Vec<(DefId, &'a BTreeMap<Kind, Handed>)> {
    let least = DefId { unit: 0, decl: 0 };
    let most = DefId {
        unit: usize::MAX,
        decl: u32::MAX,
    };
    let of = |name: Name| {
        let all = named.range((name.clone(), least)..=(name, most));
        all.map(|((_, def), of)| (*def, of))
    };
    match name {
        Name::Id(Some(_)) => of(name.clone()).chain(of(Name::Id(None))).collect(),
        Name::Group(Some(_)) => of(name.clone()).chain(of(Name::Group(None))).collect(),
        Name::Of(Some(_)) => of(name.clone()).chain(of(Name::Of(None))).collect(),
        Name::Label(_) | Name::Form(_) => of(name.clone()).collect(),
        Name::Id(None) | Name::Group(None) | Name::Of(None) => {
            let all = named.iter();
            let all = all.filter(|((to, _), _)| crate::controls::meets(name, to));
            all.map(|((_, def), of)| (*def, of)).collect()
        }
    }
}

/// The group of the radio button at `n`.
fn group_at(body: &Body, n: NodeId) -> Option<Called> {
    match body.node(n) {
        Node::Element { attrs, .. } if crate::controls::is_a_radio(body, n) => {
            crate::controls::group_of(attrs)
        }
        _ => None,
    }
}

/// What another body's control tells, at `by` here.
fn elsewhere(told: &Told, by: ExprId) -> Part<'_> {
    (told.label(), by, Some(told))
}

/// What a control tells: the label, the value that tells it, and who says so,
/// where the control is another body's.
type Part<'a> = (Label, ExprId, Option<&'a Told>);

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

/// What `sig` says of the value it is given at `at`.
fn stated(sig: &Signature, at: usize) -> Option<&ResolvedType> {
    sig.params.get(at)?.as_ref()?.resolved()
}

/// May a value of this type be of a type the text that says it does not:
/// does it mention a type parameter?
fn takes_any(ty: &ResolvedType) -> bool {
    ty.parameter_binding().is_some() || ty.args().iter().any(takes_any)
}

/// **What each type parameter in `stated` stands for** where a value of type
/// `ty` is given: `T` is `Creds` where `List<T>` is given a `List<Creds>`.
/// Where the two have no such shape, all of `ty` stands for all of `stated`.
/// Only what `held` says a declared type holds of what it is applied to.
fn stands_for(
    stated: &ResolvedType,
    ty: &Ty,
    held: &dyn Fn(DefId, usize) -> bool,
    out: &mut Vec<(ResolvedType, Ty)>,
) {
    if !takes_any(stated) {
        return;
    }
    let args = match ty {
        Ty::Nominal(def, args) if stated.def_id() == Some(*def) => Some(args),
        Ty::Builtin(ctor, args) if stated.as_builtin() == Some(*ctor) => Some(args),
        _ => None,
    };
    match args.filter(|args| args.len() == stated.args().len()) {
        Some(args) if stated.parameter_binding().is_none() => {
            for (i, (s, t)) in stated.args().iter().zip(args).enumerate() {
                if stated.def_id().is_none_or(|def| held(def, i)) {
                    stands_for(s, t, held, out);
                }
            }
        }
        _ => out.push((stated.clone(), ty.clone())),
    }
}

/// Is the type parameter bound at `at` anywhere in `ty`?
fn mentions_at(ty: &ResolvedType, at: (DefId, u32)) -> bool {
    ty.parameter_binding() == Some(at) || ty.args().iter().any(|a| mentions_at(a, at))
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

/// Each way out of the body `root` before its end: each `return` that gives
/// back what it makes (`Body::returns`), and each `?`, with what it tried.
fn ways_out(body: &Body, root: ExprId) -> Vec<(ExprId, ExprId)> {
    let mut out = body.returns(root);
    out.extend(tries(body, root));
    out
}

/// Each `?` under `root` with what it tried. A function value's own leave it
/// and not the body (ADR-0252).
fn tries(body: &Body, root: ExprId) -> Vec<(ExprId, ExprId)> {
    let mut out = Vec::new();
    let mut stack = vec![root];
    while let Some(id) = stack.pop() {
        match body.expr(id) {
            Expr::Lambda { .. } => continue,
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

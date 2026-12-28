//! **Where markup is written, and what beside it is shown** (ADR-0472, and
//! ADR-0243's amendment of 2026-10-09).
//!
//! A view's markup is sent as it stands: the renderer gathers each region of
//! a view's body, in order, and works out none of the values around them. So
//! `{if a { <p>b</p> } else { <p>c</p> }}` sent both paragraphs, after the
//! rest of the view, `let row = <p>a</p>` sent the row where it was named, and
//! `"Hello"` on a line of its own was sent nowhere. Each checked clean.
//!
//! Markup is a line of its view, or stands in other markup, and a line that is
//! no markup is a binding.

use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet};

use pw_syntax::habits::of;

use crate::diagnostics::{Detector, Diagnostic, Repair, Severity};
use crate::hir::{
    AttrValue, BinOp, Body, Decl, DeclId, DeclKind, Expr, ExprId, Hir, Literal, MatchArm, Node,
    Pattern, PatternId, Span, UnOp,
};
use crate::html_attributes::ELEMENTS;
use crate::infer::Types;
use crate::names::Names;
use crate::resolved::{Builtin, Primitive, ResolvedType};
use crate::signatures::Signatures;
use crate::template_ir::VOID_ELEMENTS;

/// What a file is told here.
#[derive(Default)]
pub(crate) struct Placed {
    pub found: Vec<Diagnostic>,
    /// The declarations told something, so that no other rule says of a view
    /// that it cannot be composed for what it is told here.
    pub told: BTreeSet<DeclId>,
    /// The head of each choice of markup, from its word to the end of what it
    /// asks: `if open`.
    heads: Vec<Span>,
    /// Each word on a line shown nowhere, which is no name: `Hello`, of
    /// `Hello, {name}`.
    words: Words,
    /// Each use of a name that a `let` gives markup, and each `Option` that a
    /// `for` of markup runs over.
    named: Words,
    /// Where a row is read, in markup given to `.map`: a block gives the row its
    /// type, and a function given to `.map` has none to give.
    rows: BTreeSet<usize>,
    /// The block of each `div { .. }`, which is told to be an element.
    elements: Vec<Span>,
}

/// What markup in a test is told, wherever it stands in it (ADR-0465).
const IN_A_TEST: (&str, &str) = (
    "a test shows nothing, and markup is a view's",
    "leave it out: a test runs functions, and no page",
);

pub(crate) fn check(hir: &Hir, src: &str, sigs: &Signatures, names: &Names) -> Placed {
    let mut out = Placed::default();
    let undeclared = names.diagnostics.iter();
    let undeclared = undeclared.filter(|d| d.code == crate::codes::UNRESOLVED_NAME.id);
    let undeclared: Words = undeclared
        .map(|d| (d.primary_span.start, d.primary_span.end))
        .collect();
    let mut clauses: BTreeMap<DeclId, Vec<(&str, Span)>> = BTreeMap::new();
    for c in &names.clauses {
        let of = clauses.entry(c.decl).or_default();
        of.push((&c.head, c.span.clone()));
    }
    for (id, decl) in hir.all_decls() {
        let Some(b) = decl.body else { continue };
        let before = out.found.len();
        let clauses = clauses.remove(&id).unwrap_or_default();
        let place = Place::of(hir, id, hir.body(b), src, sigs, &undeclared, clauses);
        place.clauses_in_place(&mut out.found);
        place.operands(&mut out.found);
        place.in_a_value(&mut out);
        place.shown_nowhere(&mut out);
        if out.found.len() > before {
            out.told.insert(id);
        }
    }
    out
}

/// **One mistake is told once.** What another rule says of the same words is
/// left out: that a word on a line of its own is not declared, that a value
/// which holds markup has no text form, that a prop which is markup is computed,
/// and that a row given to `.map` has no type. So is that a signal is read once,
/// since what is written in its place reads it as often as it changes. A line with an error of its own is told that alone.
pub(crate) fn told_once(found: &mut Vec<Diagnostic>, placed: &Placed) {
    let nowhere = crate::codes::SHOWN_NOWHERE.id;
    let spans = |found: &[Diagnostic], of: &dyn Fn(&Diagnostic) -> bool| -> Vec<Span> {
        let of = found.iter().filter(|d| of(d));
        let mut of: Vec<Span> = of.map(|d| d.primary_span.clone()).collect();
        of.sort_by_key(|s| (s.start, s.end));
        of
    };
    let lines = spans(found, &|d| d.code == nowhere);
    let held = spans(found, &|d| d.code == crate::codes::MARKUP_IN_A_VALUE.id);
    if lines.is_empty() && held.is_empty() {
        return;
    }
    let in_order = |mut all: Vec<Span>| {
        all.sort_by_key(|s| (s.start, s.end));
        all
    };
    let heads = in_order(placed.heads.clone());
    let read = in_order([&lines[..], &heads].concat());
    let holds = |at: &Span, all: &[Span]| {
        let first = all.partition_point(|s| s.start < at.start);
        all[first..]
            .iter()
            .take_while(|s| s.start < at.end)
            .any(|s| s.end <= at.end)
    };
    let begins = |all: &[Span], at: &Span| all.binary_search_by_key(&at.start, |s| s.start).is_ok();
    found.retain(|d| {
        let at = &d.primary_span;
        !match d.code {
            c if c == crate::codes::UNRESOLVED_NAME.id => {
                placed.words.contains(&(at.start, at.end)) || within(&placed.elements, at)
            }
            // `Hello {name}` reads as a record of a type `Hello`.
            c if c == crate::codes::UNRESOLVED_TYPE.id => begins(&lines, at),
            // `{names.map((n) => <li>..)}` is a list of no text form, and
            // `names` may have no `map`, or no type that says.
            c if c == crate::codes::OPERAND_TYPE.id => {
                holds(at, &held) || placed.named.contains(&(at.start, at.end))
            }
            c if [
                crate::codes::UNKNOWN_MEMBER.id,
                crate::codes::OPTION_USED_AS_VALUE.id,
                crate::codes::MEMBER_RECEIVER_UNTYPED.id,
            ]
            .contains(&c) =>
            {
                within(&heads, at) && begins(&heads, at)
                    || c == crate::codes::MEMBER_RECEIVER_UNTYPED.id
                        && placed.rows.contains(&at.start)
            }
            // `<Card head={<b>a</b>} />` is told as a prop that is computed.
            c if c == crate::codes::VIEW_ELEMENT.id => holds(at, &held),
            c if c == crate::codes::SIGNAL_READ_WHERE_IT_CANNOT_CHANGE.id => within(&read, at),
            _ => false,
        }
    });
    let others = spans(found, &|d| {
        d.code != nowhere && d.severity == Severity::Error
    });
    found.retain(|d| d.code != nowhere || !holds(&d.primary_span, &others));
}

/// Is `at` in one of `all`, which are in order? None of them holds another, so
/// the last to begin before `at` is the one.
fn within(all: &[Span], at: &Span) -> bool {
    let next = all.partition_point(|s| s.start <= at.start);
    next > 0 && at.end <= all[next - 1].end
}

/// Where each of some words begins and ends.
type Words = BTreeSet<(usize, usize)>;

/// A declaration's body, and where its markup may stand.
struct Place<'a> {
    hir: &'a Hir,
    id: DeclId,
    decl: &'a Decl,
    body: &'a Body,
    src: &'a str,
    sigs: &'a Signatures,
    /// Read only where something is told.
    types: OnceCell<Types<'a>>,
    /// The names nothing declares.
    undeclared: &'a Words,
    /// Each clause its blocks write, by its head: `placement edge`.
    clauses: Vec<(&'a str, Span)>,
    /// What holds markup, and where each name is read: these too.
    holding: OnceCell<BTreeSet<ExprId>>,
    uses: OnceCell<BTreeMap<&'a str, Vec<Span>>>,
    /// Each expression's parent.
    parents: BTreeMap<ExprId, ExprId>,
    /// The lines the declaration shows.
    lines: BTreeSet<ExprId>,
    /// The block of each line that has one: that of `task.spawn(work) { .. }`.
    blocks: BTreeMap<ExprId, ExprId>,
    /// What stands in the braces of an element.
    in_braces: BTreeSet<ExprId>,
    /// What a component is given, and what an element is.
    props: BTreeSet<ExprId>,
    attributes: BTreeSet<ExprId>,
}

impl<'a> Place<'a> {
    fn of(
        hir: &'a Hir,
        id: DeclId,
        body: &'a Body,
        src: &'a str,
        sigs: &'a Signatures,
        undeclared: &'a Words,
        clauses: Vec<(&'a str, Span)>,
    ) -> Self {
        let decl = hir.decl(id);
        let mut parents = BTreeMap::new();
        for e in body.walk() {
            parents.extend(body.children(e).into_iter().map(|c| (c, e)));
        }
        let (mut in_braces, mut props) = (BTreeSet::new(), BTreeSet::new());
        let mut attributes = BTreeSet::new();
        for (_, node, _) in body.nodes.iter() {
            match node {
                Node::Interpolation(e) => {
                    in_braces.insert(*e);
                }
                Node::Element { tag, attrs, .. } => {
                    let given = attrs.iter().filter_map(|a| match a.value {
                        AttrValue::Expr(e) => Some(e),
                        _ => None,
                    });
                    match tag.starts_with(|c: char| c.is_ascii_uppercase()) {
                        true => props.extend(given),
                        false => attributes.extend(given),
                    }
                }
                _ => {}
            }
        }
        let (lines, blocks) = shown_lines(decl, body, src, &clauses);
        Place {
            hir,
            id,
            decl,
            body,
            src,
            sigs,
            types: OnceCell::new(),
            holding: OnceCell::new(),
            uses: OnceCell::new(),
            parents,
            lines,
            blocks,
            undeclared,
            clauses,
            in_braces,
            props,
            attributes,
        }
    }

    fn type_of(&self, e: ExprId) -> Option<ResolvedType> {
        let types = || Types::of_decl(self.sigs, self.hir, self.id, self.body);
        self.types.get_or_init(types).of(self.body, e)
    }

    /// The source, where it is short enough to say again.
    fn text(&self, e: ExprId) -> String {
        self.written(self.body.expr_span(e))
    }

    fn written(&self, at: Span) -> String {
        self.said(at).unwrap_or("..").to_string()
    }

    fn said(&self, at: Span) -> Option<&'a str> {
        let written = self.src.get(at)?.trim();
        (!written.is_empty() && written.len() <= 40 && !written.contains('\n')).then_some(written)
    }

    fn is_markup(&self, e: ExprId) -> bool {
        matches!(self.body.expr(e), Expr::Template { roots, .. } if !roots.is_empty())
    }

    /// **A clause is read by the declarations it is written for** (PW5105,
    /// ADR-0216). One on a line of the declaration's own block is told with its
    /// policies (ADR-0473). This tells those the grammar keeps as names: a line of a
    /// component's `view { .. }`, and a hook, `on_mount`. One in a block of its own,
    /// as a `resource`'s `scope` is, is that block's.
    fn clauses_in_place(&self, out: &mut Vec<Diagnostic>) {
        if self.clauses.is_empty() {
            return;
        }
        let shown = self.lines.iter().chain([&self.body.root]);
        let mut heads = BTreeSet::new();
        for block in shown {
            if let Expr::Block { stmts } = self.body.expr(*block) {
                heads.extend(stmts.iter().map(|s| self.body.expr_span(*s).start));
            }
        }
        let written = self.clauses.iter().filter(|c| heads.contains(&c.1.start));
        out.extend(written.filter_map(|(head, at)| {
            crate::check::clause_out_of_place(self.hir, self.id, head, at.clone())
        }));
    }

    /// **Markup is no operand** (PW5047). `<p>a</p> + 1` checked, rendered the
    /// paragraph, and dropped the sum, and `<h1>a</h1><p>b</p>` was read as that
    /// until two roots on one line became one region.
    fn operands(&self, out: &mut Vec<Diagnostic>) {
        for e in self.body.walk() {
            if !(self.operands_of(e).iter()).any(|o| self.is_markup(*o)) {
                continue;
            }
            let (message, repair) = match self.decl.kind {
                DeclKind::Test => IN_A_TEST,
                _ => (
                    "markup is an operand here: it is shown where it is written, and what it is \
                     combined with is dropped",
                    "write the value inside the markup, in braces",
                ),
            };
            out.push(finding(
                crate::codes::MARKUP_AS_AN_OPERAND,
                "markup_as_an_operand",
                self.body.expr_span(e),
                message.to_string(),
                "A view's markup is not a value: the renderer shows each region where the view \
                 writes it, and an operator over one computes nothing anyone sees. Two elements \
                 on one line are one region (`<h1>a</h1><p>b</p>`); a value is shown inside \
                 markup, `<p>{a + 1}</p>`.",
                repair.to_string(),
            ));
        }
    }

    fn operands_of(&self, e: ExprId) -> Vec<ExprId> {
        match self.body.expr(e) {
            Expr::Binary {
                op:
                    BinOp::Add
                    | BinOp::Sub
                    | BinOp::Mul
                    | BinOp::Div
                    | BinOp::Rem
                    | BinOp::Cmp(_)
                    | BinOp::And
                    | BinOp::Or,
                lhs,
                rhs,
            } => vec![*lhs, *rhs],
            // `<p>a</p> = 3` and `<p>a</p> -> 3`, which were sent without the
            // rest of their line.
            Expr::Binary {
                op: BinOp::Assign | BinOp::Transition,
                lhs,
                ..
            } => vec![*lhs],
            // `<b>a</b>?`, `<p>a</p> as Int` and `<p>a</p> => 3`, the same.
            Expr::Try { value } | Expr::Cast { value, .. } => vec![*value],
            Expr::Lambda { descriptor, .. } => descriptor.iter().copied().collect(),
            Expr::Unary {
                op: UnOp::Neg | UnOp::Not,
                operand,
            } => vec![*operand],
            _ => Vec::new(),
        }
    }

    /// **Markup in a value** (PW5055), told once for each value that holds any:
    /// at the word of the `if`, `match` or loop that does, or at the markup.
    fn in_a_value(&self, out: &mut Placed) {
        let mut told = BTreeSet::new();
        for e in self.body.walk() {
            let parent = self.parents.get(&e);
            if !self.is_markup(e)
                || self.lines.contains(&e)
                || parent.is_some_and(|p| self.operands_of(*p).contains(&e))
                || parent.is_none() && shows(self.decl.kind)
            {
                continue;
            }
            let (value, choice) = self.value_around(e);
            if !told.insert(value) || self.is_told_of_its_block(value) {
                continue;
            }
            // A block is written where markup is: a line of the view, or in an
            // element. In any other place the choice has to go too.
            let is_shown = self.lines.contains(&value) || self.in_braces.contains(&value);
            let its_block = choice
                .filter(|c| is_shown && *c == value)
                .and_then(|c| self.block_for(c));
            self.read_in(value, out);
            let (message, repair) = its_block.unwrap_or_else(|| self.of_a_value(e, value));
            out.found.push(finding(
                crate::codes::MARKUP_IN_A_VALUE,
                "markup_in_a_value",
                choice.map_or_else(|| self.body.expr_span(e), |c| self.word(c)),
                message,
                "A view's markup is no value: it is sent as it stands, where the view writes it, \
                 and is a line of its view or stands in other markup. In a value it was sent \
                 whatever the value was, both sides of an `if` too, and not where the value is \
                 shown.",
                repair,
            ));
        }
    }

    /// What `value` reads as it is written, and what is written in its place does
    /// not: a choice reads a signal once, a row has no type, and a name that is
    /// markup has no text form.
    fn read_in(&self, value: ExprId, out: &mut Placed) {
        for e in self.body.walk_from(value) {
            if !self.holds_markup(e) {
                continue;
            }
            if self.is_a_choice(e) {
                out.heads.push(self.word(e).start..self.asks_until(e));
            }
            match self.body.expr(e) {
                Expr::For { iterable, .. } if self.is_an_option(*iterable) => {
                    let at = self.body.expr_span(*iterable);
                    out.named.insert((at.start, at.end));
                }
                Expr::Let { pat: Some(pat), .. } => {
                    let uses = self.uses_of(*pat).iter();
                    out.named.extend(uses.map(|at| (at.start, at.end)));
                }
                Expr::Lambda { params, .. } => {
                    let all = self.body.expr_span(e);
                    let uses = params.iter().flat_map(|p| self.uses_of(*p));
                    let uses = uses.filter(|at| all.start <= at.start && at.end <= all.end);
                    out.rows.extend(uses.map(|at| at.start));
                }
                _ => {}
            }
        }
    }

    /// Where the name that `pattern` binds is written.
    fn uses_of(&self, pattern: PatternId) -> &[Span] {
        let uses = self.uses.get_or_init(|| {
            let mut uses: BTreeMap<&str, Vec<Span>> = BTreeMap::new();
            for e in self.body.walk() {
                if let Expr::Name(name) = self.body.expr(e) {
                    let of = uses.entry(name).or_default();
                    of.push(self.body.expr_span(e));
                }
            }
            uses
        });
        match self.body.pat(pattern) {
            Pattern::Bind { name, .. } => uses.get(name.as_str()).map_or(&[], |u| &u[..]),
            _ => &[],
        }
    }

    /// The whole value that holds `markup`, up to the line or the markup it is
    /// written in, and the outermost choice in it that does.
    fn value_around(&self, markup: ExprId) -> (ExprId, Option<ExprId>) {
        let (mut at, mut choice) = (markup, None);
        while let Some(up) = self.parents.get(&at).copied() {
            let ends = matches!(self.body.expr(up), Expr::Template { .. })
                || self.lines.contains(&at)
                || up == self.body.root;
            if ends {
                break;
            }
            at = up;
            if self.is_a_choice(at) {
                choice = Some(at);
            }
        }
        (at, choice)
    }

    /// Is this an `if`, a `match`, a `for`, or `names.map((n) => ..)`?
    fn is_a_choice(&self, e: ExprId) -> bool {
        match self.body.expr(e) {
            Expr::If { .. } | Expr::Match { .. } | Expr::For { .. } => true,
            Expr::Call { callee, args } => {
                matches!(self.body.expr(*callee), Expr::Field { .. })
                    && args
                        .iter()
                        .any(|a| matches!(self.body.expr(a.value), Expr::Lambda { .. }))
            }
            _ => false,
        }
    }

    /// Where a choice is told: at its word, or at `names.map`.
    fn word(&self, choice: ExprId) -> Span {
        let letters = match self.body.expr(choice) {
            Expr::Call { callee, .. } => return self.body.expr_span(*callee),
            Expr::If { .. } => 2,
            Expr::Match { .. } => 5,
            _ => 3,
        };
        let start = self.body.expr_span(choice).start;
        start..start + letters
    }

    /// Where what a choice asks ends: `open`, of `if open { .. }`.
    fn asks_until(&self, choice: ExprId) -> usize {
        let asked = match self.body.expr(choice) {
            Expr::If { cond: asked, .. }
            | Expr::Match {
                scrutinee: asked, ..
            }
            | Expr::For {
                iterable: asked, ..
            }
            | Expr::Call { callee: asked, .. } => *asked,
            _ => choice,
        };
        self.body.expr_span(asked).end
    }

    /// The block that does what the choice seems to.
    fn block_for(&self, choice: ExprId) -> Option<(String, String)> {
        let write = |block: String| format!("write `{block}`, with the markup between");
        let list = |what: &str| {
            let message = format!("{what}: a view repeats it with `{{#each}}`");
            (message, habit("{list}"))
        };
        Some(match self.body.expr(choice) {
            Expr::If { cond, els, .. } => {
                let otherwise = els.map_or("", |_| "{:else}..");
                (
                    "an `if` chooses a value, and markup is none: a view chooses with `{#if}`"
                        .to_string(),
                    write(format!("{{#if {}}}..{otherwise}{{/if}}", self.text(*cond))),
                )
            }
            Expr::Match { scrutinee, arms } => {
                let no = "a `match` chooses a value, and markup is none";
                match self.block_of_a_match(*scrutinee, arms) {
                    Some((block, help)) => (
                        format!("{no}: a view chooses with `{{#{block}}}`"),
                        write(help),
                    ),
                    None => (
                        no.to_string(),
                        "write the markup with no `match` round it: its arm takes every value"
                            .to_string(),
                    ),
                }
            }
            Expr::For { iterable, .. } if self.is_an_option(*iterable) => (
                "a `for` shows no markup: a view takes an `Option` apart with `{#match}`"
                    .to_string(),
                write(self.taken_apart(*iterable)),
            ),
            Expr::For { .. } => list("a `for` shows no markup"),
            Expr::Call { callee, args } => {
                let Expr::Field { base, name } = self.body.expr(*callee) else {
                    return None;
                };
                // `names.map(..)`, and `List.map(names, ..)`.
                let given = [Some(*base), args.first().map(|a| a.value)];
                let given = given.into_iter().flatten();
                let given = given.filter_map(|e| Some((e, self.type_of(e)?.as_builtin()?)));
                match given.into_iter().find(|(_, b)| *b != Builtin::Function) {
                    Some((of, Builtin::Option)) => (
                        "an `Option` of markup is no value: a view takes it apart with `{#match}`"
                            .to_string(),
                        write(self.taken_apart(of)),
                    ),
                    Some((_, Builtin::List)) => list("a list of markup is no value"),
                    None if name == "map" => list("a list of markup is no value"),
                    _ => return None,
                }
            }
            _ => return None,
        })
    }

    /// `if` or `match`, and the block: `{#match}` takes an `Option` or a sum type
    /// apart, and `{#if}` asks of anything else, for each of `1 | 2`. `None`
    /// where the first arm takes every value.
    fn block_of_a_match(
        &self,
        scrutinee: ExprId,
        arms: &[MatchArm],
    ) -> Option<(&'static str, String)> {
        let of = self.text(scrutinee);
        // `!(open & more)`: a sign before two values is the first one's.
        let alone = match self.body.expr(scrutinee) {
            Expr::Binary { .. } | Expr::Unary { .. } => format!("({of})"),
            _ => of.clone(),
        };
        let mut asked = Vec::new();
        for p in self.each_of(arms.first()?.pat) {
            let written = self.said(self.body.pat_span(p)).unwrap_or("..");
            asked.push(match (self.body.pat(p), written) {
                (_, "true") => of.clone(),
                (_, "false") => format!("!{alone}"),
                (Pattern::Literal(_), other) => format!("{alone} == {other}"),
                (Pattern::Ctor { path, args }, written) => {
                    let is_plain = |p: &PatternId| {
                        matches!(self.body.pat(*p), Pattern::Wild | Pattern::Bind { .. })
                    };
                    let case = match args.iter().all(is_plain) {
                        true => written.to_string(),
                        false => format!("{path}(..)"),
                    };
                    return Some(("match", format!("{{#match {of}}}{{:{case}}}..{{/match}}")));
                }
                _ => return None,
            });
        }
        let asked = asked.join(" | ");
        Some(("if", format!("{{#if {asked}}}..{{:else}}..{{/if}}")))
    }

    /// `1` and `2`, of `1 | 2`.
    fn each_of(&self, pattern: PatternId) -> Vec<PatternId> {
        match self.body.pat(pattern) {
            Pattern::Or(each) => each.iter().flat_map(|p| self.each_of(*p)).collect(),
            _ => vec![pattern],
        }
    }

    fn is_an_option(&self, e: ExprId) -> bool {
        self.type_of(e).and_then(|t| t.as_builtin()) == Some(Builtin::Option)
    }

    fn taken_apart(&self, option: ExprId) -> String {
        let of = self.text(option);
        format!("{{#match {of}}}{{:Some(value)}}..{{/match}}")
    }

    /// What `value` is told, which holds the markup `e` and is no choice of it.
    fn of_a_value(&self, e: ExprId, value: ExprId) -> (String, String) {
        let own = "write it where it is shown, or as a view of its own: `view Row() { .. }`, \
                   shown as `<Row />`";
        let is_a_handler = matches!(self.body.expr(value), Expr::Lambda { .. });
        let (message, repair) = if self.decl.kind == DeclKind::Test {
            (IN_A_TEST.0.to_string(), IN_A_TEST.1)
        } else if !shows(self.decl.kind) {
            let name = &self.decl.name;
            (format!("`{name}` is no view, and markup is a view's"), own)
        } else if matches!(self.body.expr(value), Expr::Let { .. }) {
            ("a `let` holds a value, and markup is none".to_string(), own)
        } else if self.in_braces.contains(&value) && e == value {
            (
                "markup in braces is no value".to_string(),
                "leave out the braces",
            )
        } else if self.props.contains(&value) {
            ("a prop is a value, and markup is none".to_string(), own)
        } else if self.attributes.contains(&value) && !is_a_handler {
            (
                "an attribute holds text, and this is markup".to_string(),
                "write the attribute's text, and the markup inside the element",
            )
        } else {
            ("markup is written where a value is".to_string(), own)
        };
        (message, repair.to_string())
    }

    /// **A line of a view that is shown nowhere** (PW5056): `"Hello"`, a name,
    /// or a sum. `Hello, {name}`, on one line of the source, is one text.
    fn shown_nowhere(&self, out: &mut Placed) {
        let span = |e: ExprId| self.body.expr_span(e);
        let is_markup = |e: ExprId| out.named.contains(&(span(e).start, span(e).end));
        let lines = self.lines.iter().copied();
        let mut lines: Vec<ExprId> = lines
            .filter(|e| self.is_nowhere(*e) && !is_markup(*e))
            .collect();
        lines.sort_by_key(|e| span(*e).start);
        let words = lines.iter().filter(|e| self.is_a_word(**e));
        out.words
            .extend(words.map(|e| (span(*e).start, span(*e).end)));
        let mut lines = lines.into_iter().peekable();
        while let Some(line) = lines.next() {
            let (mut whole, mut text) = (self.whole(line), self.as_text(line));
            let mut at = match self.is_a_word(line) {
                true => whole.clone(),
                false => span(line),
            };
            let mut is_one = true;
            let mut other = (!self.is_text(line)).then_some(line);
            while let Some(next) = lines.next_if(|next| {
                let next = self.whole(*next);
                self.on_one_line(whole.end..next.start).is_some()
            }) {
                let next_whole = self.whole(next);
                text += self.src.get(whole.end..next_whole.start).unwrap_or(" ");
                text += &self.as_text(next);
                whole.end = next_whole.end;
                is_one = false;
                other = other.or((!self.is_text(next)).then_some(next));
            }
            // What `return` gives is told with it.
            is_one |= is_return(self.body, line);
            if !is_one {
                let rest = self.src.get(whole.end..).unwrap_or_default();
                let ends = rest.find(['\n', ';', '<', '{', '}', '/']);
                let rest = rest[..ends.unwrap_or(rest.len())].trim_end();
                text += rest;
                at = whole.start..whole.end + rest.len();
            }
            let help = match other {
                _ if is_one => self.help_for_a_line(line),
                // Of `names, 3`, what shows a list.
                Some(value) => self.help_for_a_line(value),
                None if text.len() <= 60 => in_an_element(&text),
                None => in_an_element(".."),
            };
            if self.is_an_element(line) {
                out.elements
                    .extend(self.blocks.get(&line).map(|b| span(*b)));
            }
            out.found.push(finding(
                crate::codes::SHOWN_NOWHERE,
                "shown_nowhere",
                at.clone(),
                match self.said(at) {
                    Some(said) => format!("`{said}` {NOWHERE}"),
                    None => format!("this line {NOWHERE}"),
                },
                "A view shows its markup. A line of it that is no markup is a `let` or a \
                 `signal`, or what the view provides; any other value was sent to nobody.",
                help,
            ));
        }
    }

    /// The source between two values that are written as one text.
    fn on_one_line(&self, between: Span) -> Option<&'a str> {
        let written = self.src.get(between)?;
        let is_one = !written.contains(['\n', ';', '<', '{', '}']);
        (is_one && !written.contains("//")).then_some(written)
    }

    /// Is this the block of `div { .. }`, which is told at `div`?
    fn is_told_of_its_block(&self, block: ExprId) -> bool {
        let of = self.blocks.iter().find(|(_, b)| **b == block);
        of.is_some_and(|(line, _)| self.lines.contains(line) && self.is_nowhere(*line))
    }

    /// Is this line the `div` of `div { .. }`, an element as another language
    /// writes one? `total {name}` is a text.
    fn is_an_element(&self, line: ExprId) -> bool {
        self.blocks.contains_key(&line)
            && self.is_a_word(line)
            && matches!(self.body.expr(line), Expr::Name(n)
                if ELEMENTS.contains(&n.as_str()) || matches!(n.as_str(), "svg" | "math"))
    }

    /// Is this line a word: a name nothing declares, as `Hello` is, and not one
    /// in braces?
    fn is_a_word(&self, line: ExprId) -> bool {
        let at = self.body.expr_span(line);
        self.undeclared.contains(&(at.start, at.end)) && self.own_braces(line).is_none()
    }

    /// The block that is the braces of `{name}`. Of `view { name }` it is not.
    fn own_braces(&self, line: ExprId) -> Option<ExprId> {
        let block = *self.parents.get(&line)?;
        let is_shown = self.lines.contains(&block);
        let before = self.src.get(..self.body.expr_span(block).start)?;
        (is_shown && !before.trim_end().ends_with("view")).then_some(block)
    }

    /// Where a line is written: `{name}` with its braces, `(n + 1)` with its
    /// brackets, and `total {name}`.
    fn whole(&self, line: ExprId) -> Span {
        let mut at = self.body.expr_span(line);
        if let Some(block) = self.own_braces(line)
            && self.body.children(block).len() == 1
        {
            at = self.body.expr_span(block);
        }
        if let Some(block) = self.text_after(line) {
            return at.start..self.body.expr_span(block).end;
        }
        while let Some(before) = self.src[..at.start].trim_end().strip_suffix('(')
            && let Some(after) = self.src[at.end..].trim_start().strip_prefix(')')
        {
            at = before.len()..self.src.len() - after.len();
        }
        at
    }

    /// The `{name}` of `total {name}`.
    fn text_after(&self, line: ExprId) -> Option<ExprId> {
        let block = *self.blocks.get(&line)?;
        let is_text = self.is_a_word(line) && !self.is_an_element(line);
        (is_text && !self.body.children(block).is_empty()).then_some(block)
    }

    /// `line` as an element's text writes it: `Hello`, or `{name}`.
    fn as_text(&self, line: ExprId) -> String {
        let written = self.text(line);
        let is_plain = |t: &str| !t.contains(['\n', '<', '{', '}', '&', '\\']);
        match self.body.expr(line) {
            // `Hello`, `total {name}` and `Total: {name}`.
            Expr::Name(_) if self.is_a_word(line) => self.written(self.whole(line)),
            Expr::Record { .. } => written,
            Expr::Literal(l) => match l.string_value() {
                Some(text) if text.len() <= 40 && is_plain(&text) => text,
                Some(_) => format!("{{{written}}}"),
                None => written,
            },
            _ => format!("{{{written}}}"),
        }
    }

    /// Has this line a text form, as far as its type is known? `1.5` is written
    /// as it stands, and no other value of its type has one.
    fn is_text(&self, line: ExprId) -> bool {
        let has_none = |ty: ResolvedType| {
            !matches!(
                ty.as_primitive(),
                Some(Primitive::Str | Primitive::Int | Primitive::Bool)
            ) && !crate::routes::is_text(self.sigs, &ty)
        };
        let is_written = matches!(self.body.expr(line), Expr::Literal(_));
        is_written || !self.type_of(line).is_some_and(has_none)
    }

    /// Is this line a value, shown nowhere? The markup in one is told already.
    fn is_nowhere(&self, line: ExprId) -> bool {
        match self.body.expr(line) {
            // A body not written yet.
            Expr::Name(name) => name != "todo",
            Expr::Literal(Literal::Unit)
            | Expr::Let { .. }
            | Expr::Keyword { .. }
            | Expr::Block { .. }
            | Expr::Template { .. }
            | Expr::Address { .. }
            | Expr::Error => false,
            // `provide now = name` too.
            Expr::Binary {
                op: BinOp::Assign, ..
            } => false,
            _ => !self.holds_markup(line),
        }
    }

    /// What to write for a line that is a value.
    fn help_for_a_line(&self, line: ExprId) -> String {
        let value = self.text(line);
        let in_a_handler = format!("call it in a handler: `on:press={{() => {value}}}`");
        let element = || in_an_element(&self.as_text(line));
        let is_call = matches!(self.body.expr(line), Expr::Call { .. });
        match self.body.expr(line) {
            _ if is_return(self.body, line) => return habit("return <"),
            Expr::Name(name) if self.is_an_element(line) => {
                let ends = match VOID_ELEMENTS.contains(&name.as_str()) {
                    true => String::new(),
                    false => format!("..</{name}>"),
                };
                return format!("write an element with a tag: `<{name}>{ends}`");
            }
            Expr::Name(_) if self.text_after(line).is_some() => return element(),
            Expr::Call { .. } if self.blocks.contains_key(&line) => {
                return "write it with its block in a page's or a component's own block, before \
                        `view { .. }`: a view runs nothing"
                    .to_string();
            }
            Expr::Name(name) if self.is_a_word(line) => {
                return format!(
                    "write it in an element: `<p>{name}</p>`; for a value, declare `{name}` and \
                     write `<p>{{{name}}}</p>`"
                );
            }
            Expr::If {
                cond, els: None, ..
            } => {
                let cond = self.text(*cond);
                return format!("write `{{#if {cond}}}..{{/if}}` around the element that shows it");
            }
            Expr::For { .. } => return habit("{list}"),
            Expr::Lambda { .. } => return "leave it out, or name it with `let`".to_string(),
            Expr::Binary {
                op: BinOp::Transition,
                ..
            } => return "leave it out".to_string(),
            Expr::Literal(_) => return element(),
            _ => {}
        }
        let Some(ty) = self.type_of(line) else {
            return match self.body.expr(line) {
                // `Hello {name}`.
                Expr::Record { .. } => {
                    format!("write text in an element, `<p>{value}</p>`, or name it with `let`")
                }
                _ if is_call => format!(
                    "to show what it gives, write it in an element: `<p>{{{value}}}</p>`; to run \
                     it, {in_a_handler}"
                ),
                _ => element(),
            };
        };
        match (ty.as_builtin(), ty.as_primitive()) {
            (Some(Builtin::List), _) => habit("{list}"),
            (Some(Builtin::Option), _) => {
                format!("take it apart: `{}`", self.taken_apart(line))
            }
            (_, Some(Primitive::Unit)) if is_call => in_a_handler,
            _ if self.is_text(line) => element(),
            _ => "write what it holds in an element: a field of it, or a `String` made from it"
                .to_string(),
        }
    }

    fn holds_markup(&self, line: ExprId) -> bool {
        let holding = || {
            let mut holding = BTreeSet::new();
            for e in self.body.walk().into_iter().filter(|e| self.is_markup(*e)) {
                let mut at = Some(e);
                while let Some(e) = at.filter(|e| holding.insert(*e)) {
                    at = self.parents.get(&e).copied();
                }
            }
            holding
        };
        self.holding.get_or_init(holding).contains(&line)
    }
}

const NOWHERE: &str = "is no markup, so it is shown nowhere";

fn in_an_element(shown: &str) -> String {
    format!("write it in an element: `<p>{shown}</p>`")
}

fn is_return(body: &Body, e: ExprId) -> bool {
    matches!(body.expr(e), Expr::Name(n) if n == "return")
}

/// **The lines a declaration shows**: a view's, and those of a `view { .. }` in
/// it. Of a page's own block, its markup, which is sent as it stands, a `return`,
/// and a text or a `{value}` beside what it shows. A clause is no line. And the
/// block of each line that has one.
fn shown_lines(
    decl: &Decl,
    body: &Body,
    src: &str,
    clauses: &[(&str, Span)],
) -> (BTreeSet<ExprId>, BTreeMap<ExprId, ExprId>) {
    let is_view = |e: ExprId| matches!(body.expr(e), Expr::Name(n) if n == "view");
    let is_markup = |e: ExprId| matches!(body.expr(e), Expr::Template { .. });
    let is_block = |e: ExprId| matches!(body.expr(e), Expr::Block { .. });
    let mut clauses: Vec<Span> = clauses.iter().map(|(_, at)| at.clone()).collect();
    clauses.sort_by_key(|at| at.start);
    // `task.spawn(work) { .. }`: a block after a call or a name, on its line, is
    // that one's, and shows nothing. `{name} {n}` are two, and `"Total" {n}`.
    let is_its_own = |line: ExprId, before: Option<ExprId>| {
        let takes_one = |b: &ExprId| {
            // `let run = task.spawn(work) { .. }` is the call's too.
            let of = match body.expr(*b) {
                Expr::Let { init: Some(of), .. } => *of,
                _ => *b,
            };
            matches!(
                body.expr(of),
                Expr::Name(_) | Expr::Call { .. } | Expr::Field { .. }
            )
        };
        let Some(before) = before.filter(|b| is_block(line) && takes_one(b)) else {
            return true;
        };
        let between = body.expr_span(before).end..body.expr_span(line).start;
        src.get(between)
            .is_none_or(|t| t.contains(['\n', ';', ',']))
    };
    let is_text = |e: ExprId| match body.expr(e) {
        Expr::Literal(l) => l.string_value().is_some(),
        Expr::Interpolated { .. } | Expr::Block { .. } => true,
        _ => false,
    };
    let (mut lines, mut its_block) = (BTreeSet::new(), BTreeMap::new());
    let mut blocks = Vec::from_iter(shows(decl.kind).then_some(body.root));
    while let Some(block) = blocks.pop() {
        let Expr::Block { stmts } = body.expr(block) else {
            continue;
        };
        let own = block == body.root && decl.kind != DeclKind::View;
        let shows_some = stmts.iter().any(|e| is_markup(*e) || is_view(*e));
        for (i, line) in stmts.iter().copied().enumerate() {
            let before = i.checked_sub(1).map(|b| stmts[b]);
            let is_a_view = is_block(line) && before.is_some_and(is_view);
            let heads_one = is_view(line) && stmts.get(i + 1).is_some_and(|b| is_block(*b));
            let is_its_own = is_its_own(line, before);
            if let Some(of) = before.filter(|_| !is_its_own && !is_a_view) {
                its_block.insert(of, line);
            }
            let shown = match own {
                _ if heads_one || within(&clauses, &body.expr_span(line)) => false,
                _ if is_a_view => true,
                true => {
                    is_markup(line)
                        || is_return(body, line)
                        || shows_some && is_text(line) && is_its_own
                }
                false => is_its_own,
            };
            if shown {
                lines.insert(line);
                blocks.push(line);
            }
        }
    }
    (lines, its_block)
}

/// **Does this declaration return markup**, as a React component does? The
/// `return` is told (PW5056), and that the page's `<title>` goes with it.
/// `return` and what it returns are two statements, side by side; the word in a
/// page's text is text, and no statement.
pub(crate) fn returns(body: &Body) -> bool {
    body.exprs().any(|(_, e, _)| match e {
        Expr::Block { stmts } => stmts.windows(2).any(|two| {
            matches!(body.expr(two[0]), Expr::Name(n) if n == "return")
                && matches!(body.expr(two[1]), Expr::Template { .. })
        }),
        _ => false,
    })
}

/// What the one table of ADR-0463 says of a spelling that is a value's.
fn habit(spelling: &str) -> String {
    let help = of(pw_syntax::habits::Place::Value, spelling);
    help.expect("a row of the table").to_string()
}

/// The declarations whose markup a page shows.
fn shows(kind: DeclKind) -> bool {
    matches!(
        kind,
        DeclKind::View
            | DeclKind::Component
            | DeclKind::Page
            | DeclKind::Layout
            | DeclKind::Materialize
    )
}

fn finding(
    code: crate::codes::Code,
    reason: &'static str,
    primary_span: Span,
    message: String,
    explanation: &str,
    repair: String,
) -> Diagnostic {
    Diagnostic {
        code: code.id,
        invariant: code.invariant,
        reason,
        detector: Detector::DeclarationRule,
        severity: Severity::Error,
        message,
        primary_span,
        related: Vec::new(),
        explanation: Some(explanation.to_string()),
        repairs: vec![Repair {
            description: repair,
            replacement: None,
        }],
    }
}

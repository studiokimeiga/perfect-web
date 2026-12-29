//! **The controls a piece of markup holds, and which of them raise an event**
//! (the ADR titled "What a page passes, shows or keeps in a signal carries its
//! label").
//!
//! A handler runs where its element is, and an event reaches it from a control
//! inside: a form is submitted by its button, and a `<select>` in it changes.
//! So that the handler ran tells what decided that the control was there and
//! could be used, and `e.value` tells what it was shown. This module says which
//! controls those are. `labels` says what each tells.
//!
//! What an event is raised by is HTML's, listed here. Which events there are,
//! and what each gives its handler, is `packages/pw-platform-web/events.pw`'s.

use crate::hir::{Attr, AttrValue, Body, ExprId, Node, NodeId};
use crate::resolve::DefId;
use std::collections::BTreeMap;

/// What a reader may do with a control.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// An `<input>` they type in or check.
    Input,
    /// A `<select>` or a `<textarea>`: Enter in one submits nothing.
    Choice,
    /// A button that submits its form.
    Submit,
    /// An `<option>`: what a `<select>` offers, or a `<datalist>` suggests.
    Option,
    /// What may have the focus: each of these but an option, another button, a
    /// link, a `<summary>`.
    Focus,
}

impl Kind {
    pub const ALL: [Kind; 5] = [
        Kind::Input,
        Kind::Choice,
        Kind::Submit,
        Kind::Option,
        Kind::Focus,
    ];

    /// What the element is, by its tag and its `type`. An `<input>` whose type
    /// is computed may be either.
    pub fn of(tag: &str, attrs: &[Attr]) -> &'static [Kind] {
        let has = |name: &str| attrs.iter().any(|a| a.name == name);
        let written = attrs.iter().find(|a| a.name == "type").map(|a| &a.value);
        let text = written.and_then(AttrValue::text).unwrap_or("");
        match (tag, text) {
            ("input", "hidden") => &[],
            ("input", "submit" | "image") => &[Kind::Submit, Kind::Focus],
            ("input" | "button", "button" | "reset") => &[Kind::Focus],
            ("input", _) if matches!(written, Some(AttrValue::Expr(_))) => {
                &[Kind::Input, Kind::Submit, Kind::Focus]
            }
            ("input", _) => &[Kind::Input, Kind::Focus],
            ("button", _) => &[Kind::Submit, Kind::Focus],
            ("select" | "textarea", _) => &[Kind::Choice, Kind::Focus],
            ("option", _) => &[Kind::Option],
            ("a" | "area", _) if has("href") => &[Kind::Focus],
            ("audio" | "video", _) if has("controls") => &[Kind::Focus],
            ("summary" | "dialog" | "iframe", _) => &[Kind::Focus],
            _ if has("tabindex") || has("contenteditable") => &[Kind::Focus],
            _ => &[],
        }
    }
}

/// A control, or a view or a page whose own controls are there.
#[derive(Debug, Clone, Copy)]
pub struct Here<T> {
    pub at: NodeId,
    pub is: T,
    /// It is there, and can be used, whatever anything says: no block, stream
    /// or attribute decides it, not even by a public value. A `<select>` has
    /// two such options, so it can always be changed.
    pub always: bool,
}

/// **What some markup holds**: each control in it, each view it shows there,
/// and each page its `<slot />` may hold, of which it holds one.
#[derive(Debug, Clone, Default)]
pub struct Held {
    pub controls: Vec<Here<Kind>>,
    pub views: Vec<Here<DefId>>,
    pub pages: Vec<Here<DefId>>,
}

/// What an element shows in its place: the view it names, or a page.
#[derive(Debug, Clone, Copy)]
pub enum Shown {
    View(DefId),
    Page(DefId),
}

/// What an element shows, by where it is.
pub type Shows<'a> = &'a dyn Fn(NodeId) -> Vec<Shown>;

impl Held {
    pub fn of(body: &Body, roots: &[NodeId], shows: Shows<'_>) -> Held {
        let mut out = Held::default();
        let mut left: Vec<(NodeId, bool)> = roots.iter().rev().map(|n| (*n, true)).collect();
        while let Some((at, reached)) = left.pop() {
            let (within, children) = match body.node(at) {
                Node::Element {
                    tag,
                    attrs,
                    children,
                    ..
                } => {
                    let one = |k: &Kind| Here {
                        at,
                        is: *k,
                        always: reached
                            && attrs.iter().all(|a| leaves_on(tag, attrs, *k, a))
                            && (tag != "select" || *k == Kind::Focus || {
                                let offers = Held::of(body, children, shows).controls;
                                let always = |o: &&Here<Kind>| o.is == Kind::Option && o.always;
                                offers.iter().filter(always).count() > 1
                            }),
                    };
                    out.controls.extend(Kind::of(tag, attrs).iter().map(one));
                    let shut = matches!(tag.as_str(), "stream" | "dialog")
                        || attrs.iter().any(|a| switches(&a.name));
                    (reached && !shut, children)
                }
                Node::Block { children, .. } => (false, children),
                _ => continue,
            };
            for shown in shows(at) {
                let always = reached;
                match shown {
                    Shown::View(is) => out.views.push(Here { at, is, always }),
                    Shown::Page(is) => out.pages.push(Here { at, is, always }),
                }
            }
            left.extend(children.iter().rev().map(|c| (*c, within)));
        }
        out
    }
}

/// Whether a control of kind `k` can be used whatever this attribute of it
/// says: it says nothing of that, or says as text what leaves it on.
fn leaves_on(tag: &str, attrs: &[Attr], k: Kind, a: &Attr) -> bool {
    !decides_use(tag, attrs, k, &a.name)
        || !matches!(a.value, AttrValue::Expr(_))
            && matches!(
                a.name.as_str(),
                "type" | "required" | "pattern" | "minlength" | "multiple" | "selected"
            )
}

/// **What raises an event**, among the controls in its handler's element.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Raised {
    /// It is the element's own: a press on it, or it lost the focus.
    ByItself,
    /// A control in it was changed.
    ByChanging,
    /// A form was submitted: it, or one in a dialog, which that closed.
    BySubmitting,
    /// It is a modal dialog, which Escape closes whatever is in it (ADR-0141).
    ByDismissing,
    /// Whatever in it has the focus, unless the element itself can.
    ByFocus,
    /// An event this compiler does not know: anything in it.
    Somehow,
}

impl Raised {
    fn of(event: &str, attrs: &[Attr]) -> Raised {
        match event {
            // It does not bubble (ADR-0367).
            "blur" => Raised::ByItself,
            // Wherever in the element the pointer was.
            "press" | "dblclick" => Raised::ByItself,
            "input" | "change" => Raised::ByChanging,
            // One written with `open` is no modal dialog (ADR-0141).
            "close" if attrs.iter().all(|a| a.name != "open") => Raised::ByDismissing,
            "submit" | "close" => Raised::BySubmitting,
            "keydown" => Raised::ByFocus,
            _ => Raised::Somehow,
        }
    }

    /// **The kinds of control that raise it** on an element of `itself`'s
    /// kinds. Those of a later group matter only where none of an earlier is
    /// always there.
    pub fn by(self, itself: &[Kind]) -> &'static [&'static [Kind]] {
        match self {
            Raised::ByItself | Raised::ByDismissing => &[],
            Raised::ByChanging => &[&[Kind::Input, Kind::Choice]],
            // Enter in an `<input>` presses the form's button, and submits a
            // form that has none.
            Raised::BySubmitting => &[&[Kind::Submit], &[Kind::Input]],
            Raised::ByFocus if !itself.is_empty() => &[],
            Raised::ByFocus => &[&[Kind::Focus]],
            Raised::Somehow => &[&Kind::ALL],
        }
    }

    /// The kinds of control whose value the event hands back.
    pub fn hands_back(self, itself: &'static [Kind]) -> &'static [Kind] {
        match self {
            // The element's own, if it has one.
            Raised::ByItself => itself,
            Raised::ByChanging => &[Kind::Input, Kind::Choice],
            Raised::BySubmitting | Raised::ByDismissing => &[Kind::Submit],
            Raised::ByFocus => &[],
            Raised::Somehow => &Kind::ALL,
        }
    }
}

/// One `on:` attribute.
#[derive(Debug, Clone)]
pub struct Handler {
    /// The function it is given: a lambda, or a name (ADR-0199).
    pub at: ExprId,
    pub event: String,
    pub raised: Raised,
}

/// **An element with a handler on it**, and what it holds, itself included.
#[derive(Debug, Clone)]
pub struct Handled {
    pub at: NodeId,
    pub kinds: &'static [Kind],
    pub handlers: Vec<Handler>,
    pub held: Held,
}

/// Every element of `roots` with a handler on it.
pub fn handled(body: &Body, roots: &[NodeId], shows: Shows<'_>) -> Vec<Handled> {
    let all = body.walk_markup(roots);
    let mut out = Vec::new();
    for &n in &all {
        let Node::Element { tag, attrs, .. } = body.node(n) else {
            continue;
        };
        let handlers = attrs.iter().filter_map(|a| {
            let ((event, _), AttrValue::Expr(at)) = (a.event()?, &a.value) else {
                return None;
            };
            Some(Handler {
                at: *at,
                event: event.to_string(),
                raised: Raised::of(event, attrs),
            })
        });
        let handlers: Vec<Handler> = handlers.collect();
        if handlers.is_empty() {
            continue;
        }
        let mut held = Held::of(body, &[n], shows);
        // `form="f"` puts a control in that form, wherever it is.
        let submits = |h: &Handler| h.raised.hands_back(&[]) == [Kind::Submit];
        if handlers.iter().any(submits) {
            let within = body.walk_markup(&[n]);
            for &c in &all {
                if !within.contains(&c)
                    && let Node::Element { attrs, .. } = body.node(c)
                    && let Some(form) = attrs.iter().find(|a| a.name == "form")
                    && within.iter().any(|w| {
                        matches!(body.node(*w), Node::Element { tag, .. } if tag == "form")
                            && named(body, *w, form)
                    })
                {
                    let one = Held::of(body, &[c], shows).controls;
                    held.controls.extend(
                        one.into_iter()
                            .filter(|k| k.at == c)
                            .map(|k| Here { always: false, ..k }),
                    );
                }
            }
        }
        out.push(Handled {
            at: n,
            kinds: Kind::of(tag, attrs),
            handlers,
            held,
        });
    }
    out
}

/// **What each `<select>` offers, and what the `<datalist>` an `<input>` names
/// suggests to it.**
pub fn offered(body: &Body, roots: &[NodeId], shows: Shows<'_>) -> BTreeMap<NodeId, Held> {
    let all = body.walk_markup(roots);
    let mut out = BTreeMap::new();
    for &n in &all {
        let Node::Element {
            tag,
            attrs,
            children,
            ..
        } = body.node(n)
        else {
            continue;
        };
        if tag == "select" {
            out.insert(n, Held::of(body, children, shows));
        }
        if tag == "input"
            && let Some(list) = attrs.iter().find(|a| a.name == "list")
        {
            let lists = all.iter().copied().filter(|d| {
                matches!(body.node(*d), Node::Element { tag, .. } if tag == "datalist")
                    && named(body, *d, list)
            });
            let lists: Vec<NodeId> = lists.collect();
            out.insert(n, Held::of(body, &lists, shows));
        }
    }
    out
}

/// May `n` be the element that `reference` names by its id? Where either is
/// computed, it may.
fn named(body: &Body, n: NodeId, reference: &Attr) -> bool {
    let Node::Element { attrs, .. } = body.node(n) else {
        return false;
    };
    let id = attrs.iter().find(|a| a.name == "id");
    match (id.map(|a| a.value.text()), reference.value.text()) {
        (None, _) => false,
        (Some(Some(id)), Some(named)) => id == named,
        _ => true,
    }
}

/// **Does this attribute decide that a control of kind `k` can be used, or what
/// it may be changed to?** That an event of it ran tells what each says. Not
/// `value`, which is what it hands back.
pub fn decides_use(tag: &str, attrs: &[Attr], k: Kind, name: &str) -> bool {
    match name {
        "disabled" | "hidden" | "inert" => true,
        // A hidden `<input>` never has the focus.
        "type" => true,
        // One that cannot be changed may have it.
        _ if k == Kind::Focus => false,
        // Pressing the radio that is checked, or choosing what is chosen,
        // changes nothing. A checkbox changes whichever it was.
        "checked" => {
            let of = attrs.iter().find(|a| a.name == "type");
            tag == "input" && of.and_then(|a| a.value.text()) != Some("checkbox")
        }
        "selected" | "readonly" | "required" | "min" | "max" | "step" | "minlength"
        | "maxlength" | "pattern" | "multiple" | "form" | "formnovalidate" | "novalidate" => true,
        _ => false,
    }
}

/// **Does this attribute decide that all in its element can be used**, as an
/// `{#if}` around it would?
pub fn switches(name: &str) -> bool {
    matches!(name, "disabled" | "hidden" | "inert" | "open")
}

/// **The child that a switch leaves on**: the first `<legend>` of a `disabled`
/// `<fieldset>`, and the `<summary>` of a `<details>` that is not `open`.
pub fn spared(body: &Body, tag: &str, name: &str, children: &[NodeId]) -> Option<NodeId> {
    let first = match (tag, name) {
        ("fieldset", "disabled") => "legend",
        ("details", "open") => "summary",
        _ => return None,
    };
    for &c in children {
        match body.node(c) {
            Node::Element { tag, .. } if tag == first => return Some(c),
            // It may hold the first.
            Node::Block { .. } => return None,
            Node::Element { tag, .. } if tag.starts_with(|c: char| c.is_ascii_uppercase()) => {
                return None;
            }
            _ => {}
        }
    }
    None
}

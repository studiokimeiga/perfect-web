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
//! What an event is raised by is HTML's, listed here. **What is not listed
//! tells**: an element, an attribute or a `type` that this file does not know
//! to leave a control as it was is taken to decide it. Until 2026-12-30 the
//! lists were of what decides, and a `popover`, a `<noscript>` and `DISABLED`
//! were on none. Which events there are, and what each gives its handler, is
//! `packages/pw-platform-web/events.pw`'s.

use crate::hir::{Attr, AttrValue, Body, ExprId, Node, NodeId};
use crate::resolve::DefId;
use std::collections::{BTreeMap, BTreeSet};

/// What a reader may do with an element, or what it does for another.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// An `<input>` they type in or check.
    Input,
    /// A `<select>`, a `<textarea>` or what is `contenteditable`: Enter in one
    /// submits nothing.
    Choice,
    /// A button that submits its form.
    Submit,
    /// The same, as what Enter in an `<input>` presses: the first there is, one
    /// that is hidden too, and nothing while that is `disabled`. Where each can
    /// be pressed itself while it is not, Enter does nothing more.
    Default,
    /// A field that its form may refuse to be submitted with, whatever is typed
    /// in it.
    Limited,
    /// One that its form refuses until it is filled in, as a reader can.
    Filled,
    /// A button that commands another element: it may close a dialog, with its
    /// own `value`.
    Commands,
    /// An `<option>`: what a `<select>` offers, or a `<datalist>` suggests.
    Option,
    /// What may have the focus.
    Focus,
    /// What takes up room, to be pressed: text, a control, a picture.
    Seen,
    /// What takes up room and does nothing itself when it is pressed: what a
    /// `<label>` is pressed by. A button in one is pressed for itself.
    Text,
    /// What acts on another element, by its `id`: what opens a popover.
    Names,
    /// A `<label>`: pressing it uses what it is a label of.
    Labels,
    /// A radio button. One that is checked changes only once another of its
    /// group is chosen.
    Radio,
    /// A button that submits its form whatever the form refuses.
    Skips,
    /// A `<legend>` of what the body is shown in.
    Heads,
    /// What has an `accesskey` that presses what is around it: a letter of a button.
    /// One on a link in it presses that.
    Key,
    /// What has one, whatever that presses: all that is around it may hear so.
    AnyKey,
}

/// The kinds of a control that submits its form.
const SUBMITS: &[Kind] = &[Kind::Submit, Kind::Default, Kind::Focus, Kind::Seen];

impl Kind {
    pub const ALL: [Kind; 18] = [
        Kind::Input,
        Kind::Choice,
        Kind::Submit,
        Kind::Default,
        Kind::Limited,
        Kind::Filled,
        Kind::Commands,
        Kind::Option,
        Kind::Focus,
        Kind::Seen,
        Kind::Text,
        Kind::Names,
        Kind::Labels,
        Kind::Radio,
        Kind::Skips,
        Kind::Heads,
        Kind::Key,
        Kind::AnyKey,
    ];

    /// What the element is, by its tag, its `type` and what else it says. An
    /// `<input>` whose type is computed may be any.
    pub fn of(tag: &str, attrs: &[Attr]) -> Vec<Kind> {
        let has = |name: &str| attribute(attrs, name).is_some();
        let computed = |name: &str| {
            attribute(attrs, name).is_some_and(|a| matches!(a.value, AttrValue::Expr(_)))
        };
        let of_type = type_of(attrs);
        // HTML reads a tag in any case, and what reads one here does not: what
        // is written so may be any.
        let known = tag.to_ascii_lowercase();
        let mut out = match (tag, of_type.as_str()) {
            _ if is_a_view(tag) => vec![],
            _ if tag != known && !DRAWN.contains(&tag) => Kind::ALL.to_vec(),
            ("input", "hidden") => vec![],
            ("input", "submit" | "image") => SUBMITS.to_vec(),
            ("input" | "button", "button" | "reset") => vec![Kind::Focus, Kind::Seen],
            ("input", _) if computed("type") => [&[Kind::Input], SUBMITS].concat(),
            ("input", _) => vec![Kind::Input, Kind::Focus, Kind::Seen],
            ("button", _) => SUBMITS.to_vec(),
            ("select" | "textarea", _) => vec![Kind::Choice, Kind::Focus, Kind::Seen],
            ("option", _) => vec![Kind::Option],
            // Enter presses a link that has the focus, whatever is in it.
            ("a" | "area", _) if has("href") => vec![Kind::Focus, Kind::Seen],
            ("audio" | "video", _) if has("controls") => vec![Kind::Focus, Kind::Seen],
            ("iframe" | "object" | "embed", _) => vec![Kind::Focus, Kind::Seen],
            // A `<details>` has a summary, whether or not one is written.
            ("summary" | "dialog" | "details", _) => vec![Kind::Focus, Kind::Seen],
            // A vendor's own element holds what it likes.
            _ if tag.contains('-') => [&[Kind::Input, Kind::Choice], SUBMITS].concat(),
            _ if empties(tag) => vec![],
            _ => vec![Kind::Seen],
        };
        let mut also = |k: Kind, is: bool| {
            if is && !out.contains(&k) {
                out.push(k);
            }
        };
        also(Kind::Choice, has("contenteditable"));
        also(Kind::Focus, has("contenteditable") || has("tabindex"));
        // A `range` is always within its own.
        let field = matches!(tag, "input" | "select" | "textarea")
            && !matches!(of_type.as_str(), "hidden" | "range")
            && !(is_typed(tag, attrs) && has("readonly") && !computed("readonly"));
        // No reader can type past a `maxlength`, and what a field was given may
        // be no address.
        let mut limits = LIMITS.iter().filter(|l| **l != "maxlength");
        let address = tag == "input" && (is_an_address(&of_type) || computed("type"));
        if field && (limits.any(|l| has(l)) || address && has("value")) {
            let fills = can_be_filled(tag, attrs);
            also(if fills { Kind::Filled } else { Kind::Limited }, true);
        }
        also(Kind::Limited, tag == "form" && computed("novalidate"));
        // A form of one method closes the dialog it is in, and of another not.
        let closes = tag == "form" && computed("method") || computed("formmethod");
        also(Kind::Commands, has("commandfor") || closes);
        let labels = tag == "label";
        also(Kind::Labels, labels);
        let names = !labels && references(tag, attrs).next().is_some();
        also(Kind::Names, names);
        let radio = tag == "input" && (of_type == "radio" || computed("type"));
        also(Kind::Radio, radio);
        also(Kind::Heads, tag == "legend");
        let submits = out.contains(&Kind::Submit);
        out.extend((submits && has("formnovalidate")).then_some(Kind::Skips));
        let keys = [Kind::Key, Kind::AnyKey];
        out.retain(|k| !keys.contains(k));
        if has("accesskey") && !is_a_view(tag) {
            out.extend(keys);
        }
        out
    }

    /// Is this what HTML makes of any such element, with nothing left to what
    /// a browser, or its reader's, may do otherwise?
    fn sure(self, tag: &str, attrs: &[Attr]) -> bool {
        let control = is_a_control(tag);
        match self {
            Kind::Input | Kind::Submit | Kind::Default => control,
            // A link that Tab passes by is only pressed.
            Kind::Seen => tag == "details" || is_pressed(tag, attrs),
            Kind::Choice => matches!(tag, "select" | "textarea"),
            Kind::Focus => {
                // The runtime opens one as a modal dialog (ADR-0141), which
                // takes the focus.
                let shown = HOLDS.contains(&tag) || SHOWN.contains(&tag);
                control || tag == "dialog" || shown && tabbed(attrs).unwrap_or(tag == "a")
            }
            Kind::Option => tag == "option",
            Kind::Heads => true,
            Kind::Radio => control && type_of(attrs) == "radio",
            Kind::Limited | Kind::Filled | Kind::Commands | Kind::Skips => false,
            Kind::Text | Kind::Names | Kind::Labels => false,
            // One on a date gives it the focus and no more, one on a `<label>` presses
            // another, and one on what is `disabled` does nothing.
            Kind::Key | Kind::AnyKey => {
                tag == "a" || HOLDS.contains(&tag) && !is_interactive(tag, attrs)
            }
        }
    }
}

/// **Those that take up no room where nothing is in them.** A list has a mark
/// for each item, a quotation its quotes and a table its borders.
fn empties(tag: &str) -> bool {
    HOLDS.contains(&tag)
        && !matches!(
            tag,
            "fieldset" | "li" | "q" | "select" | "summary" | "table" | "td" | "th"
        )
        || matches!(
            tag,
            "failed"
                | "optgroup"
                | "option"
                | "placeholder"
                | "script"
                | "slot"
                | "stream"
                | "style"
                | "template"
                | "title"
        )
}

/// Does the tag name a view, `Card` or `store.Card`?
fn is_a_view(tag: &str) -> bool {
    tag.starts_with(|c: char| c.is_ascii_uppercase()) || tag.contains('.')
}

/// SVG's own names in two cases, each of which HTML reads in any.
const DRAWN: &[&str] = &[
    "animateMotion",
    "animateTransform",
    "clipPath",
    "feBlend",
    "feColorMatrix",
    "feComponentTransfer",
    "feComposite",
    "feConvolveMatrix",
    "feDiffuseLighting",
    "feDisplacementMap",
    "feDistantLight",
    "feDropShadow",
    "feFlood",
    "feFuncA",
    "feFuncB",
    "feFuncG",
    "feFuncR",
    "feGaussianBlur",
    "feImage",
    "feMerge",
    "feMergeNode",
    "feMorphology",
    "feOffset",
    "fePointLight",
    "feSpecularLighting",
    "feSpotLight",
    "feTile",
    "feTurbulence",
    "linearGradient",
    "radialGradient",
    "textPath",
];

/// The types of what must be an address, whoever wrote it.
fn is_an_address(of_type: &str) -> bool {
    matches!(of_type, "email" | "url")
}

/// Those that take up room, whatever they hold.
fn is_a_control(tag: &str) -> bool {
    matches!(tag, "input" | "button" | "select" | "textarea")
}

/// **Is it pressed whatever it holds**, wherever it can be used? A button is
/// there with nothing in it, and so is a link, which Enter presses: that what
/// it holds is there says no more of a press. A link that Tab passes by is
/// pressed only where something is in it.
fn is_pressed(tag: &str, attrs: &[Attr]) -> bool {
    let link = tag == "a" && attribute(attrs, "href").is_some();
    is_a_control(tag) || link && tabbed(attrs).unwrap_or(true)
}

/// The same of a node.
pub fn is_there_to_press(body: &Body, n: NodeId) -> bool {
    matches!(body.node(n), Node::Element { tag, attrs, .. } if is_pressed(tag, attrs))
}

/// May a `disabled` `<fieldset>` around it keep it from being pressed? Not a text,
/// nor a link.
pub fn may_be_off(body: &Body, n: NodeId) -> bool {
    matches!(body.node(n), Node::Element { tag, .. } if is_a_control(tag))
}

/// **Does pressing it do what it does itself**, and not what a `<label>` around
/// it would? HTML calls this interactive content.
fn is_interactive(tag: &str, attrs: &[Attr]) -> bool {
    let has = |name: &str| attribute(attrs, name).is_some();
    match tag {
        "a" => has("href"),
        "audio" | "video" => has("controls"),
        "input" => type_of(attrs) != "hidden",
        "details" | "embed" | "iframe" | "label" | "summary" => true,
        _ => is_a_control(tag),
    }
}

/// Does a key on it, or on what is in it, press that and nothing around it? One in
/// what else is interactive may press what is around that or not.
fn keeps_a_key(tag: &str, attrs: &[Attr]) -> bool {
    is_a_control(tag) || tag == "a" && attribute(attrs, "href").is_some()
}

/// What a page shows and `HOLDS` does not name. An `<audio>` with no `controls`
/// is not shown, and what an `<iframe>` is sent stays in it.
const SHOWN: &[&str] = &[
    "canvas", "details", "img", "meter", "output", "progress", "svg", "video",
];

/// **Does its `tabindex`, where it has one, let Tab reach it?** Else it has
/// the focus only once it is pressed, and what is empty cannot be.
fn tabbed(attrs: &[Attr]) -> Option<bool> {
    let stated = attribute(attrs, "tabindex")?.value.text();
    Some(stated.is_some_and(|t| t.trim().parse::<i32>().is_ok_and(|at| at >= 0)))
}

/// A name as HTML reads it: `Value` is `value`, and `bind:value` sets it.
fn html(name: &str) -> String {
    let name = name.strip_prefix("bind:").unwrap_or(name);
    name.to_ascii_lowercase()
}

/// Is `a` the attribute that HTML calls `name`?
pub fn is_named(a: &Attr, name: &str) -> bool {
    a.event().is_none() && html(&a.name) == name
}

pub fn attribute<'a>(attrs: &'a [Attr], name: &str) -> Option<&'a Attr> {
    attrs.iter().find(|a| is_named(a, name))
}

/// The `type` an element states, or nothing where it states none, or computes
/// it.
fn type_of(attrs: &[Attr]) -> String {
    let written = attribute(attrs, "type").and_then(|a| a.value.text());
    written.unwrap_or("").to_ascii_lowercase()
}

/// Is it one that a reader types in, whatever anything says? Its form asks
/// nothing of it while it is `readonly`.
fn is_typed(tag: &str, attrs: &[Attr]) -> bool {
    let computed = |a: &Attr| matches!(a.value, AttrValue::Expr(_));
    let picked = ["checkbox", "radio", "file", "color", "range"];
    tag == "textarea"
        || tag == "input"
            && !picked.contains(&type_of(attrs).as_str())
            && !attribute(attrs, "type").is_some_and(computed)
}

/// What a form may refuse a field by. A `type` is one too, and a reader can
/// always type what it takes.
const LIMITS: &[&str] = &[
    "required",
    "pattern",
    "min",
    "max",
    "step",
    "minlength",
    "maxlength",
];

/// **Can a reader always give a field what its form asks of it**, where they can
/// use it: one that is `required`, a number between two that are written, or a
/// `pattern` it may be left empty for?
fn can_be_filled(tag: &str, attrs: &[Attr]) -> bool {
    let of_type = type_of(attrs);
    let written = |name: &str| attribute(attrs, name).map(|a| a.value.text().map(str::trim));
    let number = |name: &str| match written(name) {
        None => Some(None),
        Some(text) => text?.parse::<f64>().ok().map(Some),
    };
    // Each is a number, and the first no more than the second.
    let between = |least: &str, most: &str| match (number(least), number(most)) {
        (Some(Some(least)), Some(Some(most))) => least <= most,
        (least, most) => least.is_some() && most.is_some(),
    };
    let ranged = || match of_type.as_str() {
        "number" => between("min", "max"),
        // From ten at night to six in the morning is a range of a day.
        "time" => written("min") != Some(None) && written("max") != Some(None),
        // `2026-01-31` is before what follows it as text.
        "date" | "month" | "week" | "datetime-local" => match (written("min"), written("max")) {
            (Some(Some(least)), Some(Some(most))) => {
                let long = match of_type.as_str() {
                    "date" => 10,
                    "month" => 7,
                    "week" => 8,
                    _ => 16,
                };
                least.len() == long && most.len() == long && least <= most
            }
            (least, most) => least != Some(None) && most != Some(None),
        },
        _ => false,
    };
    let stepped = || {
        of_type == "number"
            && written("step").flatten().is_some_and(|by| {
                by.eq_ignore_ascii_case("any") || by.parse::<f64>().is_ok_and(|by| by > 0.0)
            })
    };
    let required = attribute(attrs, "required").is_some();
    // Nobody can say how long an address is that a reader has.
    let long = || !is_an_address(&of_type) && between("minlength", "maxlength");
    matches!(tag, "input" | "textarea")
        && attrs.iter().all(|a| {
            match html(&a.name).as_str() {
                _ if a.event().is_some() => leaves_on(tag, attrs, Kind::Input, a, false),
                // One that is disabled is asked for nothing, nor is one that can
                // only be read; one that is checked need not be; and which form
                // asks it is no matter.
                "disabled" | "required" | "checked" | "form" => true,
                "readonly" => is_typed(tag, attrs),
                "min" | "max" => ranged(),
                "step" => stepped(),
                "maxlength" => long() && number("maxlength") >= Some(Some(1.0)),
                "minlength" => long(),
                "pattern" => !required,
                _ => leaves_on(tag, attrs, Kind::Input, a, false),
            }
        })
}

/// **An attribute that says nothing of whether its element, or what it holds,
/// can be used.** A class or a style may hide it: the decision says so.
fn idle(name: &str) -> bool {
    let of = ["aria-", "data-", "class:", "style:", "item"];
    of.iter().any(|p| name.starts_with(p))
        || matches!(
            name,
            "abbr"
                | "accept"
                | "accept-charset"
                | "action"
                | "align"
                | "alt"
                | "autocapitalize"
                | "autocomplete"
                | "autocorrect"
                | "autofocus"
                | "border"
                | "cite"
                | "class"
                | "cols"
                | "colspan"
                | "crossorigin"
                | "datetime"
                | "decoding"
                | "dir"
                | "dirname"
                | "download"
                | "draggable"
                | "enctype"
                | "enterkeyhint"
                | "fetchpriority"
                | "formaction"
                | "formenctype"
                | "formtarget"
                | "headers"
                | "height"
                | "hreflang"
                | "id"
                | "inputmode"
                | "label"
                | "lang"
                | "list"
                | "loading"
                | "name"
                | "nonce"
                | "part"
                | "placeholder"
                | "referrerpolicy"
                | "rel"
                | "reversed"
                | "role"
                | "rows"
                | "rowspan"
                | "scope"
                | "sizes"
                | "slot"
                | "span"
                | "spellcheck"
                | "src"
                | "srcset"
                | "start"
                | "style"
                | "target"
                | "title"
                | "translate"
                | "value"
                | "width"
                | "wrap"
        )
}

/// **The kinds that an attribute bears on, where it bears on some alone**, and
/// on nothing its element holds.
fn bears_on(name: &str) -> Option<&'static [Kind]> {
    Some(match name {
        "type" => &Kind::ALL,
        // It says so of its element, and nothing of what that holds.
        "accesskey" => &Kind::ALL,
        "tabindex" => &[Kind::Focus],
        "href" => &[Kind::Focus],
        "controls" => &[Kind::Focus, Kind::Seen],
        // Of a radio button that is, `labels` asks who else is in its group.
        "checked" => &[Kind::Input],
        // A reader can choose what is not, and `labels` has it in the value.
        "selected" => &[],
        "readonly" | "multiple" => &[Kind::Input, Kind::Choice, Kind::Limited, Kind::Filled],
        // Of one row, a `<select>` shows its first option as chosen.
        "size" => &[Kind::Choice, Kind::Limited, Kind::Filled],
        "for" => &[Kind::Labels],
        "form" => &[Kind::Input, Kind::Submit, Kind::Default, Kind::Limited],
        "novalidate" => &[Kind::Limited],
        "closedby" | "method" | "formmethod" => &[Kind::Commands],
        "formnovalidate" => &[Kind::Submit, Kind::Skips],
        "command" | "commandfor" | "popovertarget" | "popovertargetaction" | "interestfor" => {
            &[Kind::Submit, Kind::Default, Kind::Commands, Kind::Names]
        }
        // What a form asks of a field is not what may be typed in it.
        "required" | "pattern" | "minlength" => &[Kind::Limited, Kind::Filled],
        _ if LIMITS.contains(&name) => &[Kind::Input, Kind::Choice, Kind::Limited],
        _ => return None,
    })
}

/// A control, or a view or a page whose own controls are there.
#[derive(Debug, Clone, Copy)]
pub struct Here<T> {
    pub at: NodeId,
    pub is: T,
    /// It is there, and can be used, whatever anything says: nothing around
    /// it, and nothing it says, is other than what is known here to leave it
    /// so, not even by a public value. A `<select>` has two such options, so
    /// it can always be changed.
    pub always: bool,
    /// It can be used whenever what `Placed` says of it holds.
    pub able: bool,
    pub around: Place,
}

/// What is around something, and is no block.
#[derive(Debug, Clone, Copy, Default)]
pub struct Place {
    /// It may keep it from being used.
    pub shut: bool,
    /// And from being filled in where its form asks for it all the same. A
    /// field in a `disabled` `<fieldset>` is asked for nothing.
    pub hid: bool,
    /// It is pressed whatever is in it, as a button is.
    pub pressed: bool,
    /// What is pressed there is not a `<label>` around it.
    pub acts: bool,
    /// Nor does a key there press what is around it.
    pub keeps: bool,
    /// Nothing decides that it is in its form. A `disabled` `<fieldset>` leaves
    /// a form its button, which Enter then does not press.
    pub stands: bool,
    /// Something stops what is changed there on its way out (`|stop`).
    pub stops: bool,
    /// It is in a list, where nothing but an `<option>` can be used.
    pub offers: bool,
    /// It is in a `<fieldset>` here, and heads no other.
    pub parted: bool,
}

impl Place {
    /// Is one of `kind` that is always in a view always there where that is
    /// shown so?
    pub fn leaves(&self, kind: Kind) -> bool {
        let offered = kind == Kind::Option || !self.offers;
        offered && self.lets_out(kind) && !(kind == Kind::Key && self.acts)
    }

    /// May pressing one of `kind` there press what is around it?
    pub fn lets_out(&self, kind: Kind) -> bool {
        match kind {
            Kind::Text => !self.acts,
            Kind::Key => !self.keeps,
            _ => true,
        }
    }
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
        Held::within(body, roots, shows, None, false)
    }

    /// The same of the `<label>` `n`, which is not in itself.
    pub fn of_label(body: &Body, n: NodeId, shows: Shows<'_>) -> Held {
        Held::asked(body, &[n], shows, None, false, Some(n))
    }

    /// The same of what is in a `<select>` or a `<datalist>`, where nothing
    /// but an `<option>` can be used.
    fn offered(body: &Body, roots: &[NodeId], shows: Shows<'_>) -> Held {
        Held::within(body, roots, shows, None, true)
    }

    /// The same, less what `known` is told by a handler on it: that it is
    /// there, and that what it does with its own event is no matter.
    fn within(
        body: &Body,
        roots: &[NodeId],
        shows: Shows<'_>,
        known: Option<NodeId>,
        offered: bool,
    ) -> Held {
        Held::asked(body, roots, shows, known, offered, None)
    }

    /// The same, where what the `label` does is asked.
    fn asked(
        body: &Body,
        roots: &[NodeId],
        shows: Shows<'_>,
        known: Option<NodeId>,
        offered: bool,
        label: Option<NodeId>,
    ) -> Held {
        /// Where a node is, by what is around it.
        #[derive(Clone, Copy)]
        struct In {
            /// Nothing decides that it is there.
            reached: bool,
            /// It is in a `<select>` or a `<datalist>`.
            offered: bool,
            around: Place,
        }
        let mut out = Held::default();
        // Once one is always there, what else is says nothing: but a `disabled`
        // `<fieldset>` around leaves a text and a link, and no button.
        let mut enough = BTreeSet::new();
        let top = In {
            reached: true,
            offered,
            around: Place {
                stands: true,
                ..Place::default()
            },
        };
        let mut left: Vec<_> = roots.iter().rev().map(|n| (*n, top)).collect();
        while let Some((at, is_in)) = left.pop() {
            let In {
                reached,
                offered,
                around,
            } = is_in;
            let mut see = |out: &mut Held, always: bool, acts: bool| {
                let node = body.node(at);
                let control =
                    matches!(node, Node::Element { tag, .. } if is_a_control(tag.as_str()));
                // Beside a button in it, what it holds may be there to press.
                let each = [
                    (Kind::Seen, !around.pressed, always),
                    (Kind::Text, true, always && !around.acts && !acts),
                ];
                for (is, counts, always) in each {
                    let is_enough =
                        enough.contains(&(is, false)) || control && enough.contains(&(is, true));
                    if !counts || offered || is_enough {
                        continue;
                    }
                    if always {
                        enough.insert((is, control));
                    }
                    out.controls.push(Here {
                        at,
                        is,
                        always,
                        able: always,
                        around,
                    });
                }
            };
            let (inner, children) = match body.node(at) {
                Node::Element {
                    tag,
                    attrs,
                    children,
                    ..
                } => {
                    let chosen = (tag == "select" && !offered)
                        .then(|| Held::offered(body, children, shows).controls);
                    let options = || {
                        let all = chosen.iter().flatten();
                        all.filter(|o| o.is == Kind::Option && o.always)
                    };
                    for k in Kind::of(tag, attrs) {
                        let uses = |k: Kind| {
                            attrs
                                .iter()
                                .all(|a| leaves_on(tag, attrs, k, a, known == Some(at)))
                        };
                        let there = (reached || k == Kind::Default && around.stands)
                            && (tag != "details" || has_a_summary(body, children, false));
                        let may = (!offered || k == Kind::Option)
                            && (tag != "select" || k != Kind::Choice || options().count() > 1);
                        let always = there
                            && may
                            && k.sure(tag, attrs)
                            && uses(k)
                            && !(k == Kind::Key && around.acts);
                        let able = may && !around.stops && is_able(tag, attrs, k);
                        if k == Kind::Seen {
                            see(&mut out, always, is_interactive(tag, attrs));
                            continue;
                        }
                        if k == Kind::Heads && around.parted
                            || k == Kind::Key && (keeps_a_key(tag, attrs) || !around.lets_out(k))
                        {
                            continue;
                        }
                        let is = match k {
                            // What nobody can reach, nobody can fill in.
                            Kind::Filled if around.hid => Kind::Limited,
                            // One with an answer to choose can be answered.
                            Kind::Limited
                                if tag == "select"
                                    && !around.hid
                                    && uses(Kind::Choice)
                                    && options().any(|o| answers(body, o.at)) =>
                            {
                                Kind::Filled
                            }
                            k => k,
                        };
                        out.controls.push(Here {
                            at,
                            is,
                            always,
                            able,
                            around,
                        });
                    }
                    let own = known == Some(at);
                    let plain = match tag == "optgroup" {
                        true => leaves(tag, attrs, false),
                        // Its handler is told what it says of itself.
                        false => plain(body, at, own) || own && hides(body, at),
                    };
                    let hid = !plain && !only_disables(tag, attrs, own);
                    let itself = label == Some(at);
                    let list = matches!(tag.as_str(), "select" | "datalist" | "optgroup");
                    let inner = In {
                        reached: reached && plain,
                        offered: offered || list,
                        around: Place {
                            shut: around.shut || !plain,
                            hid: around.hid || hid,
                            stands: around.stands && !hid,
                            stops: around.stops || !own && attrs.iter().any(stops_a_change),
                            pressed: around.pressed || is_pressed(tag, attrs),
                            acts: around.acts || is_interactive(tag, attrs) && !itself,
                            keeps: around.keeps || keeps_a_key(tag, attrs),
                            offers: around.offers || list,
                            parted: around.parted || tag == "fieldset",
                        },
                    };
                    (inner, children)
                }
                Node::Block { children, .. } => {
                    let inner = In {
                        reached: false,
                        offered,
                        around: Place {
                            stands: false,
                            ..around
                        },
                    };
                    (inner, children)
                }
                Node::Text(text) => {
                    if !text.trim().is_empty() {
                        see(&mut out, reached, false);
                    }
                    continue;
                }
                Node::Interpolation(e) => {
                    see(&mut out, reached && has_letters(body, *e), false);
                    continue;
                }
                Node::Branch { .. } => continue,
            };
            for shown in shows(at) {
                let always = reached;
                match shown {
                    Shown::View(is) => out.views.push(Here {
                        at,
                        is,
                        always,
                        able: !around.stops,
                        around,
                    }),
                    Shown::Page(is) => out.pages.push(Here {
                        at,
                        is,
                        always,
                        able: !around.stops,
                        around,
                    }),
                }
            }
            let children = children.iter().rev();
            left.extend(children.map(|c| (*c, inner)));
        }
        out
    }
}

/// **Can the `<option>` be chosen wherever it is offered?** One that is
/// `disabled` or `hidden` may be shown as chosen, and no reader can choose it.
pub fn is_choosable(body: &Body, option: &Here<Kind>) -> bool {
    let Node::Element { tag, attrs, .. } = body.node(option.at) else {
        return false;
    };
    let mut attrs_of = attrs.iter();
    !option.around.shut && attrs_of.all(|a| leaves_on(tag, attrs, Kind::Option, a, false))
}

/// **May an `<option>` that no reader can choose be the one that is chosen**, of
/// those in `held`? One is that says so, and one that comes before any other
/// that is not `disabled`; and one of a view may be, in a group that may be
/// `disabled`.
pub fn may_stay(body: &Body, held: &Held) -> bool {
    if held.views.iter().any(|v| v.around.shut) {
        return true;
    }
    let mut before = false;
    for option in held.controls.iter().filter(|c| c.is == Kind::Option) {
        let Node::Element { attrs, .. } = body.node(option.at) else {
            continue;
        };
        if is_choosable(body, option) {
            before |= option.always;
            continue;
        }
        let says = |name: &str| attribute(attrs, name);
        let off = says("disabled").is_some_and(|a| !matches!(a.value, AttrValue::Expr(_)));
        if says("selected").is_some() || !before && !off {
            return true;
        }
    }
    false
}

/// **Does the `<select>` show one of its options as chosen, whatever they say?**
/// One of many rows may show none.
pub fn has_one_row(attrs: &[Attr]) -> bool {
    let Some(size) = attribute(attrs, "size") else {
        return true;
    };
    let size = size.value.text().map(|n| n.trim().parse::<u32>());
    size.is_some_and(|n| n.is_ok_and(|n| n < 2))
}

/// Is `n` a `<form>`, or a `<select>` that names one? What an option in it says
/// is sent.
pub fn sends(body: &Body, n: NodeId) -> bool {
    matches!(body.node(n), Node::Element { tag, attrs, .. }
        if tag == "form" || tag == "select" && attribute(attrs, "form").is_some())
}

/// Is `n` a `<tag>`?
pub fn is_a(body: &Body, n: NodeId, named: &str) -> bool {
    matches!(body.node(n), Node::Element { tag, .. } if tag == named)
}

/// Is `n` an `<option>` that states no value, whose text is its value?
pub fn says_its_value(body: &Body, n: NodeId) -> bool {
    matches!(body.node(n), Node::Element { tag, attrs, .. }
        if tag == "option" && attribute(attrs, "value").is_none())
}

/// Does the `<option>` `n` state a value that is not empty?
fn answers(body: &Body, n: NodeId) -> bool {
    let Node::Element {
        attrs, children, ..
    } = body.node(n)
    else {
        return false;
    };
    match attribute(attrs, "value") {
        Some(a) => a.value.text().is_some_and(|v| !v.is_empty()),
        None => children
            .iter()
            .any(|c| matches!(body.node(*c), Node::Text(t) if !t.trim().is_empty())),
    }
}

/// **Is something of `e` shown, whatever its value is?** It is a string that
/// has a letter or a digit of its own.
fn has_letters(body: &Body, e: ExprId) -> bool {
    let (mut holes, mut skips) = (0, false);
    body.string_text(e).unwrap_or("").chars().any(|c| {
        if std::mem::take(&mut skips) {
            return false;
        }
        match c {
            '\\' => skips = true,
            '{' => holes += 1,
            '}' => holes -= 1,
            _ => return holes == 0 && c.is_alphanumeric(),
        }
        false
    })
}

/// Elements that hold what is in them where anyone can use it. One that is not
/// here may not: a `<template>`, a `<noscript>`, a `<dialog>`.
const HOLDS: &[&str] = &[
    "a",
    "abbr",
    "address",
    "article",
    "aside",
    "b",
    "bdi",
    "bdo",
    "blockquote",
    "caption",
    "cite",
    "code",
    "dd",
    "del",
    "dfn",
    "div",
    "dl",
    "dt",
    "em",
    "fieldset",
    "figcaption",
    "figure",
    "footer",
    "form",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "header",
    "hgroup",
    "i",
    "ins",
    "kbd",
    "label",
    "legend",
    "li",
    "main",
    "mark",
    "menu",
    "nav",
    "ol",
    "p",
    "pre",
    "q",
    "s",
    "samp",
    "search",
    "section",
    "select",
    "small",
    "span",
    "strong",
    "sub",
    "summary",
    "sup",
    "table",
    "tbody",
    "td",
    "tfoot",
    "th",
    "thead",
    "time",
    "tr",
    "u",
    "ul",
    "var",
];

/// **Does the element leave all it holds there to be used**, whatever anything
/// says? `known` is the one with the handler.
fn plain(body: &Body, n: NodeId, known: bool) -> bool {
    let Node::Element {
        tag,
        attrs,
        children,
        ..
    } = body.node(n)
    else {
        return false;
    };
    let holds = match tag.as_str() {
        "details" => opens(body, attrs, children),
        "button" | "dialog" => known,
        tag => HOLDS.contains(&tag),
    };
    holds && leaves(tag, attrs, known)
}

/// Does each attribute leave what its element holds to be used?
fn leaves(tag: &str, attrs: &[Attr], known: bool) -> bool {
    attrs.iter().all(|a| match a.event() {
        Some(_) => !halts(a, known),
        None => !shuts(tag, &html(&a.name)),
    })
}

/// Is it a `<fieldset>` that may be `disabled`, and says nothing else of what it
/// holds?
fn only_disables(tag: &str, attrs: &[Attr], known: bool) -> bool {
    let others = attrs.iter().filter(|a| !is_named(a, "disabled"));
    let others: Vec<Attr> = others.cloned().collect();
    tag == "fieldset" && leaves(tag, &others, known)
}

/// Does the attribute decide that all in its element can be used? A
/// `<details>` is opened by its summary too, which `opens` asks of.
fn shuts(tag: &str, name: &str) -> bool {
    !idle(name) && bears_on(name).is_none() && (tag != "details" || name != "open")
}

/// **Can anyone see what a `<details>` holds?** It is written `open`, or its
/// summary opens it: the first, or a browser's own where it has none.
pub fn opens(body: &Body, attrs: &[Attr], children: &[NodeId]) -> bool {
    let open = attribute(attrs, "open");
    open.is_some_and(|a| !matches!(a.value, AttrValue::Expr(_)))
        || has_a_summary(body, children, true)
}

/// Is there a summary to press in a `<details>` that holds `children`, open or not,
/// for all that is known? What it does with a press of its own is no matter where
/// that is `known`: it opens it all the same.
fn has_a_summary(body: &Body, children: &[NodeId], known: bool) -> bool {
    for &c in children {
        match body.node(c) {
            Node::Element { tag, attrs, .. } if tag == "summary" => {
                return leaves(tag, attrs, known);
            }
            node if shows_more(node) => return false,
            _ => {}
        }
    }
    true
}

/// Each `<summary>` among `children`, and in a block there.
pub fn summaries_in(body: &Body, children: &[NodeId]) -> Vec<NodeId> {
    let mut out = Vec::new();
    for &c in children {
        match body.node(c) {
            Node::Block { children, .. } => out.extend(summaries_in(body, children)),
            _ => out.extend(is_a(body, c, "summary").then_some(c)),
        }
    }
    out
}

/// May the node put another element, or none, where it is?
fn shows_more(node: &Node) -> bool {
    match node {
        Node::Block { .. } => true,
        Node::Element { tag, .. } => {
            is_a_view(tag) || matches!(tag.as_str(), "slot" | "stream" | "placeholder")
        }
        _ => false,
    }
}

/// **What decides that a `<details>` can be opened**: which of its children is the
/// first `<summary>`, and that it can be used. What says so, and the views that may
/// hold it. A second one opens nothing.
pub fn opened_by(body: &Body, n: NodeId, heads: Heads<'_>) -> (Vec<ExprId>, Vec<NodeId>) {
    let Node::Element {
        tag,
        attrs,
        children,
        ..
    } = body.node(n)
    else {
        return Default::default();
    };
    if tag != "details" || opens(body, attrs, children) {
        return Default::default();
    }
    let (mut by, views) = which_is_first(body, children, "summary", heads);
    // One that a summary may not open is pressed only where it is.
    if let Some(open) = attribute(attrs, "open")
        && let AttrValue::Expr(e) = open.value
    {
        by.insert(0, e);
    }
    (by, views)
}

/// Is it a `<fieldset>` that may be `disabled`, but for its first `<legend>`?
pub fn leaves_its_legend(body: &Body, n: NodeId) -> bool {
    matches!(body.node(n), Node::Element { tag, attrs, .. }
        if tag == "fieldset" && attribute(attrs, "disabled").is_some())
}

/// **What decides which of `children` is the first `<legend>` or `<summary>`**, and
/// that it can be used: what says so, and the views that may hold it.
pub fn which_is_first(
    body: &Body,
    children: &[NodeId],
    first: &str,
    heads: Heads<'_>,
) -> (Vec<ExprId>, Vec<NodeId>) {
    let (mut by, mut views) = (Vec::new(), Vec::new());
    let is = |n: NodeId| matches!(body.node(n), Node::Element { tag, .. } if tag == first);
    let views_or_first = |n: NodeId| {
        let node = body.node(n);
        is(n) || !matches!(node, Node::Block { .. }) && shows_more(node) && heads(n)
    };
    let mut left: Vec<NodeId> = children.iter().rev().copied().collect();
    let direct: BTreeSet<NodeId> = children.iter().copied().collect();
    while let Some(c) = left.pop() {
        match body.node(c) {
            Node::Element { attrs, .. } if is(c) => {
                let shut = attrs
                    .iter()
                    .filter(|a| a.event().is_none() && shuts(first, &html(&a.name)));
                by.extend(shut.filter_map(|a| match a.value {
                    AttrValue::Expr(e) => Some(e),
                    _ => None,
                }));
                if direct.contains(&c) {
                    break;
                }
            }
            node @ Node::Element { children, .. } if shows_more(node) && heads(c) => {
                views.push(c);
                left.extend(children.iter().rev());
            }
            node @ Node::Block { children, .. }
                if body.walk_markup(children).into_iter().any(views_or_first) =>
            {
                by.extend(node.exprs().into_iter().map(|(_, e)| e));
                left.extend(children.iter().rev());
            }
            node @ Node::Branch { .. } => by.extend(node.exprs().into_iter().map(|(_, e)| e)),
            _ => {}
        }
    }
    (by, views)
}

/// **Does the element leave all it holds to be used, or none of it?** A closed
/// dialog has nothing to press. A `disabled` `<fieldset>` has what is not a
/// control.
pub fn leaves_alike(body: &Body, n: NodeId) -> bool {
    leaves_all(body, n, &["hidden", "inert", "open", "popover", "closedby"])
}

/// **Does it, but for one that is `disabled`?** What else is known here leaves
/// all it holds to be used, or none of it.
pub fn is_known(body: &Body, n: NodeId) -> bool {
    let shut = ["hidden", "inert", "open", "popover", "closedby", "disabled"];
    leaves_all(body, n, &shut)
}

/// Is it a `<stream>` or what one shows, which decides what is there as a block
/// does?
fn is_a_part(tag: &str) -> bool {
    matches!(tag, "stream" | "placeholder" | "ready" | "failed")
}

/// The same, whatever its attributes `shut` say.
fn leaves_all(body: &Body, n: NodeId, shut: &[&str]) -> bool {
    let Node::Element { tag, attrs, .. } = body.node(n) else {
        return true;
    };
    let others = attrs
        .iter()
        .filter(|a| !shut.iter().any(|s| is_named(a, s)));
    let others: Vec<Attr> = others.cloned().collect();
    is_a_part(tag)
        || (HOLDS.contains(&tag.as_str())
            || matches!(tag.as_str(), "button" | "details" | "dialog"))
            && leaves(tag, &others, true)
}

/// **May the element, which is no control, keep all it holds from being used or
/// none of it**, by what it says of itself?
fn hides(body: &Body, n: NodeId) -> bool {
    let holds = |tag: &str| HOLDS.contains(&tag) || tag == "button";
    matches!(body.node(n), Node::Element { tag, .. } if holds(tag))
        && leaves_alike(body, n)
        && !plain(body, n, true)
}

/// **May the element keep all it holds from being used?** One that a reader
/// opens does until they have.
pub fn may_shut(body: &Body, n: NodeId) -> bool {
    match body.node(n) {
        Node::Element { tag, .. } if tag == "dialog" => true,
        Node::Element { tag, .. } if is_a_part(tag) => false,
        Node::Element { .. } => !plain(body, n, true),
        _ => false,
    }
}

/// The same, less a `disabled` `<fieldset>`: a form asks nothing of a field that
/// is in one.
pub fn may_hide(body: &Body, n: NodeId) -> bool {
    may_shut(body, n)
        && !matches!(body.node(n), Node::Element { tag, attrs, .. }
            if only_disables(tag, attrs, true))
}

/// **What is shut in the form it is in**, or in no form: Enter in a field there
/// presses a button that nobody sees.
pub fn unseen(body: &Body, roots: &[NodeId]) -> BTreeSet<NodeId> {
    let mut out = BTreeSet::new();
    let mut left: Vec<_> = roots.iter().map(|n| (*n, false)).collect();
    while let Some((n, shut)) = left.pop() {
        let (itself, within, children) = match body.node(n) {
            Node::Element {
                tag,
                attrs,
                children,
                ..
            } => {
                let hides = |a: &Attr| {
                    let name = html(&a.name);
                    a.event().is_none() && name != "disabled" && shuts(tag, &name)
                };
                let within = tag != "form" && (shut || may_shut(body, n));
                (attrs.iter().any(hides), within, children)
            }
            Node::Block { children, .. } => (false, shut, children),
            _ => continue,
        };
        if shut || itself {
            out.insert(n);
        }
        left.extend(children.iter().map(|c| (*c, within)));
    }
    out
}

/// All that is inside an element that `holder` says is one to look in.
pub fn within(body: &Body, holder: impl Fn(NodeId) -> bool) -> BTreeSet<NodeId> {
    let mut out = BTreeSet::new();
    for n in body.walk_markup(&body.markup()) {
        if let Node::Element { children, .. } = body.node(n)
            && holder(n)
        {
            out.extend(body.walk_markup(children));
        }
    }
    out
}

/// **What each node is in that may keep it from use, and not all beside that**:
/// what may shut it, and a `<legend>` or a `<summary>`.
pub fn parts_around(body: &Body) -> BTreeMap<NodeId, Vec<NodeId>> {
    let mut out: BTreeMap<NodeId, Vec<NodeId>> = BTreeMap::new();
    for n in body.walk_markup(&body.markup()) {
        let heads = is_a(body, n, "legend") || is_a(body, n, "summary");
        if heads || may_shut(body, n) {
            for at in body.walk_markup(&[n]).into_iter().filter(|at| *at != n) {
                out.entry(at).or_default().push(n);
            }
        }
    }
    out
}

/// **Does this `on:` attribute stop what is done inside from having its
/// effect** outside the element: a key's, a press's? A form whose own
/// submission is prevented was submitted.
fn halts(a: &Attr, known: bool) -> bool {
    a.event().is_some_and(|(event, modifiers)| {
        modifiers.contains(&"stop") && !known || modifiers.contains(&"prevent") && event != "submit"
    })
}

/// Does it stop what is changed inside on its way out?
fn stops_a_change(a: &Attr) -> bool {
    a.event().is_some_and(|(event, modifiers)| {
        matches!(event, "change" | "input") && modifiers.contains(&"stop")
    })
}

/// **Can it be used as `k` whenever what `Placed` says of it holds?** That is all
/// it says of what may keep it from use, but that a radio button is `checked`,
/// which who else is in its group decides.
pub fn is_able(tag: &str, attrs: &[Attr], k: Kind) -> bool {
    let said = ["hidden", "inert", "disabled", "checked"];
    Kind::of(tag, attrs).contains(&k)
        && k.sure(tag, attrs)
        && (attrs.iter()).all(|a| {
            said.iter().any(|name| is_named(a, name)) || leaves_on(tag, attrs, k, a, false)
        })
}

/// **May it be used where a control beside it cannot?** A `disabled` `<fieldset>`
/// leaves a text that can be edited on.
pub fn is_loose(body: &Body, n: NodeId) -> bool {
    let Node::Element { tag, attrs, .. } = body.node(n) else {
        return false;
    };
    Kind::of(tag, attrs).contains(&Kind::Choice) && !is_a_control(tag)
}

/// May it be a radio button?
pub fn is_a_radio(body: &Body, n: NodeId) -> bool {
    matches!(body.node(n), Node::Element { tag, attrs, .. }
        if Kind::of(tag, attrs).contains(&Kind::Radio))
}

/// The `<legend>` or `<summary>` that `n` is in.
pub fn heads_over(body: &Body, n: NodeId) -> Option<NodeId> {
    let own = within(body, |n| {
        is_a(body, n, "fieldset") || is_a(body, n, "details")
    });
    let is_one = |at: &NodeId| is_a(body, *at, "legend") || is_a(body, *at, "summary");
    let all = body.walk_markup(&body.markup()).into_iter().filter(is_one);
    let mut all = all.filter(|at| !own.contains(at));
    all.find(|at| body.walk_markup(&[*at]).contains(&n))
}

/// Does it have an `accesskey`?
pub fn has_a_key(body: &Body, n: NodeId) -> bool {
    says(body, n, "accesskey")
}

/// Has the element an attribute of that name?
pub fn says(body: &Body, n: NodeId, name: &str) -> bool {
    matches!(body.node(n), Node::Element { attrs, .. } if attribute(attrs, name).is_some())
}

/// The same, and one that a browser takes for a key: a single letter.
pub fn always_has_a_key(body: &Body, n: NodeId) -> bool {
    matches!(body.node(n), Node::Element { attrs, .. }
        if attribute(attrs, "accesskey").is_some_and(is_a_key))
}

fn is_a_key(a: &Attr) -> bool {
    let mut key = a.value.text().unwrap_or("").chars();
    key.next().is_some_and(|c| !c.is_whitespace()) && key.next().is_none()
}

/// Whether a control of kind `k` can be used whatever this attribute of it
/// says: it says nothing of that, or says as text what leaves it on.
fn leaves_on(tag: &str, attrs: &[Attr], k: Kind, a: &Attr, known: bool) -> bool {
    if let Some((event, modifiers)) = a.event() {
        // A press that is told to nobody else still submits.
        let pressed = event == "press" && !modifiers.contains(&"prevent");
        let submits = matches!(k, Kind::Submit | Kind::Default | Kind::Skips);
        return submits && pressed || !halts(a, known);
    }
    let name = html(&a.name);
    // Pressing the radio button that is checked changes nothing.
    if name == "checked" && k == Kind::Input && tag == "input" && type_of(attrs) != "checkbox" {
        return false;
    }
    if a.value.text().is_none() && !matches!(a.value, AttrValue::None) {
        return !decides_use(tag, attrs, k, &a.name);
    }
    match name.as_str() {
        // Which form it is of is asked of what submits one.
        "form" => !matches!(k, Kind::Submit | Kind::Default | Kind::Skips),
        "type" => match k {
            Kind::Submit | Kind::Default => matches!(type_of(attrs).as_str(), "submit" | "image"),
            Kind::Input => TYPES.contains(&type_of(attrs).as_str()),
            _ => true,
        },
        "accesskey" => !matches!(k, Kind::Key | Kind::AnyKey) || is_a_key(a),
        "tabindex" | "href" | "required" | "pattern" | "minlength" | "multiple" | "selected"
        | "size" | "formnovalidate" | "name" => true,
        "maxlength" => a.value.text().is_some_and(|n| {
            let n = n.trim().parse::<u32>();
            n.is_ok_and(|n| n > 0)
        }),
        "min" | "max" | "step" if type_of(attrs) != "range" => {
            // Of a day from one to the same, a browser lets none be typed.
            let of = |name: &str| attribute(attrs, name).map(|a| a.value.text().map(str::trim));
            name == "step" || of("min") != of("max")
        }
        name => !decides_use(tag, attrs, k, name),
    }
}

/// The types of an `<input>` that a reader can always change.
const TYPES: &[&str] = &[
    "text",
    "search",
    "tel",
    "url",
    "email",
    "password",
    "number",
    "date",
    "month",
    "week",
    "time",
    "datetime-local",
    "color",
    "checkbox",
    "radio",
    "range",
];

/// **What raises an event**, among the controls in its handler's element.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Raised {
    /// It was pressed: something in it is there to press.
    ByPressing,
    /// The same, twice with a mouse: no key does that.
    ByPressingTwice,
    /// It lost the focus, which it can always have.
    ByLeaving,
    /// A control in it was changed.
    ByChanging,
    /// A form was submitted, with nothing in it that it refuses.
    BySubmitting,
    /// It is a modal dialog, which Escape closes whatever is in it (ADR-0141).
    ByDismissing,
    /// It is a dialog that something in it closed.
    ByClosing,
    /// Whatever in it has the focus, itself where it can.
    ByFocus,
    /// An event this compiler does not know, or one that lost a focus it may
    /// never have had: anything in it.
    Somehow,
}

impl Raised {
    fn of(event: &str, tag: &str, attrs: &[Attr]) -> Raised {
        match event {
            "blur" if is_a_control(tag) || tabbed(attrs).unwrap_or(tag != "dialog") => {
                Raised::ByLeaving
            }
            "press" => Raised::ByPressing,
            "dblclick" => Raised::ByPressingTwice,
            "input" | "change" => Raised::ByChanging,
            // One written with `open` is no modal dialog (ADR-0141), and
            // `closedby="none"` is not closed by Escape.
            "close"
                if tag == "dialog"
                    && attrs.iter().all(|a| match a.event() {
                        Some(_) => !halts(a, true),
                        None => {
                            let by = a.value.text().unwrap_or("").to_ascii_lowercase();
                            idle(&html(&a.name))
                                || is_named(a, "tabindex")
                                || is_named(a, "closedby")
                                    && matches!(by.as_str(), "any" | "closerequest")
                        }
                    }) =>
            {
                Raised::ByDismissing
            }
            "close" if tag == "dialog" => Raised::ByClosing,
            "submit" => Raised::BySubmitting,
            "keydown" => Raised::ByFocus,
            _ => Raised::Somehow,
        }
    }

    /// **The kinds of control that raise it.** Those of a later group matter
    /// only where none of an earlier is always there.
    pub fn by(self) -> &'static [&'static [Kind]] {
        match self {
            Raised::ByLeaving | Raised::ByDismissing => &[],
            Raised::ByPressing | Raised::ByPressingTwice => &[&[Kind::Seen]],
            Raised::ByChanging => &[&[Kind::Input, Kind::Choice]],
            // Enter in an `<input>` submits a form that has no button: one with
            // a single such input, so that there is another decides it too.
            Raised::BySubmitting => &[&[Kind::Submit], &[Kind::Default], &[Kind::Input]],
            // Pressing what is there gives the focus to what it is in.
            Raised::ByFocus => &[&[Kind::Focus], &[Kind::Seen]],
            // A button that commands it, or a form in it that is sent.
            Raised::ByClosing => &[&[
                Kind::Submit,
                Kind::Default,
                Kind::Input,
                Kind::Commands,
                Kind::Limited,
                Kind::Filled,
                Kind::Skips,
            ]],
            Raised::Somehow => &[&Kind::ALL],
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

impl Handler {
    /// **The kinds of control whose value the event hands back**, of all that
    /// `of` is: the element's own where it lost the focus, and what closed a
    /// dialog.
    pub fn hands_back(&self, of: &[Kind]) -> Vec<Kind> {
        match self.raised {
            Raised::ByLeaving => {
                let not = [
                    Kind::Limited,
                    Kind::Filled,
                    Kind::Commands,
                    Kind::Names,
                    Kind::Labels,
                    Kind::Seen,
                    Kind::Text,
                    Kind::Radio,
                    Kind::Skips,
                ];
                of.iter().copied().filter(|k| !not.contains(k)).collect()
            }
            Raised::ByChanging => vec![Kind::Input, Kind::Choice],
            _ if self.event == "close" => vec![Kind::Submit, Kind::Commands],
            Raised::Somehow => Kind::ALL.to_vec(),
            _ => vec![],
        }
    }
}

/// **An element with a handler on it**, and what it holds, itself included.
#[derive(Debug, Clone)]
pub struct Handled {
    pub at: NodeId,
    pub kinds: Vec<Kind>,
    pub handlers: Vec<Handler>,
    pub held: Held,
    /// Something around it may keep some of what it holds from use, and leave
    /// the rest: that a control in it is there is not that it can be used.
    pub apart: bool,
    /// The same of something that is not known here, which may leave a form its
    /// button and not its fields.
    pub odd: bool,
    /// It is a form: a button in it submits it.
    pub form: bool,
    /// It is one that refuses no field.
    pub takes_all: bool,
    /// What names it, or a form in it, from outside: another form's button is
    /// that one's.
    pub names: Vec<Called>,
}

/// Every element of `roots` with a handler on it.
pub fn handled(body: &Body, roots: &[NodeId], shows: Shows<'_>) -> Vec<Handled> {
    let all = body.walk_markup(roots);
    let apart = within(body, |n| !leaves_alike(body, n));
    let odd = within(body, |n| !is_known(body, n));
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
                raised: Raised::of(event, tag, attrs),
            })
        });
        let handlers: Vec<Handler> = handlers.collect();
        if handlers.is_empty() {
            continue;
        }
        let held = Held::within(body, &[n], shows, Some(n), false);
        let mut names: Vec<Called> = Vec::from_iter(name_of(body, n));
        if tag != "form" {
            let within = body.walk_markup(&[n]).into_iter();
            let within = within
                .filter(|w| matches!(body.node(*w), Node::Element { tag, .. } if tag == "form"));
            names.extend(within.filter_map(|w| name_of(body, w)));
            // What a view or a page there calls its own is not read here.
            if !held.views.is_empty() || !held.pages.is_empty() {
                names.push(Called::by(Name::Id(None)));
            }
        }
        out.push(Handled {
            at: n,
            kinds: Kind::of(tag, attrs),
            handlers,
            held,
            apart: apart.contains(&n),
            odd: odd.contains(&n),
            form: tag == "form",
            takes_all: attribute(attrs, "novalidate")
                .is_some_and(|a| !matches!(a.value, AttrValue::Expr(_))),
            names,
        });
    }
    out
}

/// **How one element finds another**: what it calls it by.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Name {
    /// Its `id`: `None` where that is computed, and may be any.
    Id(Option<String>),
    /// The `name` that the radio buttons of a group have.
    Group(Option<String>),
    /// That it is in a `<label>`: one here, or one around a use of the view.
    Label(Option<DefId>),
    /// That it is in a `<form>`, the same.
    Form(Option<DefId>),
    /// The `id` of the `<form>` that it is one of, wherever that is.
    Of(Option<String>),
}

/// What an element is called, and what computes that.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Called {
    pub name: Name,
    pub from: Option<ExprId>,
}

impl Called {
    pub fn by(name: Name) -> Called {
        Called { name, from: None }
    }

    /// What `a` calls it, as a name of the kind that `of` makes.
    pub fn as_written(a: &Attr, of: impl Fn(Option<String>) -> Name) -> Called {
        match a.value {
            AttrValue::Expr(e) => Called {
                name: of(None),
                from: Some(e),
            },
            _ => Called::by(of(a.value.text().map(str::to_string))),
        }
    }
}

/// May `a` be what `b` names?
pub fn meets(a: &Name, b: &Name) -> bool {
    match (a, b) {
        (Name::Id(a), Name::Id(b))
        | (Name::Group(a), Name::Group(b))
        | (Name::Of(a), Name::Of(b)) => a.is_none() || b.is_none() || a == b,
        (a, b) => a == b,
    }
}

/// What `n` is called, where it has an `id`.
pub fn name_of(body: &Body, n: NodeId) -> Option<Called> {
    match body.node(n) {
        Node::Element { attrs, .. } => {
            attribute(attrs, "id").map(|a| Called::as_written(a, Name::Id))
        }
        _ => None,
    }
}

/// The group that a radio button is one of. One with an empty name is alone.
pub fn group_of(attrs: &[Attr]) -> Option<Called> {
    let named = attribute(attrs, "name").map(|a| Called::as_written(a, Name::Group));
    named.filter(|a| a.from.is_some() || !matches!(&a.name, Name::Group(Some(n)) if n.is_empty()))
}

/// What says that a checkbox or a radio button is checked, and the group of that
/// one, or of what may be one.
pub fn checks<'a>(tag: &str, attrs: &'a [Attr]) -> Option<(Option<&'a Attr>, Option<Called>)> {
    let radio = Kind::of(tag, attrs).contains(&Kind::Radio);
    (radio || tag == "input" && type_of(attrs) == "checkbox").then(|| {
        let group = group_of(attrs).filter(|_| radio);
        (attribute(attrs, "checked"), group)
    })
}

/// **What must hold for an element to be used where it is**, by what is around
/// it and what it says of itself; and the form it is in.
#[derive(Debug, Clone)]
pub struct Placed {
    /// That it is there: the branch of each block it is in.
    there: BTreeSet<Need>,
    /// That it is not `disabled`, which a `<label>` of it needs as well.
    on: BTreeSet<Need>,
    /// That it is seen, which that does not.
    seen: BTreeSet<Need>,
    /// Whatever else may keep it from use.
    odd: BTreeSet<Need>,
    /// It is in something that is not known here, which may leave another beside
    /// it and not this.
    alone: bool,
    form: Option<Of>,
}

/// One thing that must hold.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Need {
    /// That a branch of a block is shown, or that an element leaves what it
    /// holds to be used. A `<fieldset>` leaves its first `<legend>` on, so what
    /// may be that is told from the rest.
    In(NodeId, usize),
    /// That what `written` says is false.
    Not(String),
    /// Something that is asked of it alone.
    Own(NodeId),
    /// That a key passes the other: a popover that is shut does not keep one from
    /// what is in it.
    ByAKey(Box<Need>),
}

/// Whose control it is, where that is known.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Of {
    Form(NodeId),
    /// The form that this body is in, or none.
    Around,
    /// One that it names, which is not here.
    Named(String),
}

impl Placed {
    /// What it needs to be used itself.
    pub fn itself(&self) -> BTreeSet<Need> {
        let all = [&self.there, &self.on, &self.seen, &self.odd];
        all.into_iter().flatten().cloned().collect()
    }

    /// What it needs to be used by a `<label>`: at least, or whatever else may
    /// keep it from use.
    pub fn labelled(&self, surely: bool) -> BTreeSet<Need> {
        let odd = surely.then_some(&self.odd);
        let all = [Some(&self.there), Some(&self.on), odd];
        all.into_iter().flatten().flatten().cloned().collect()
    }

    /// What a `<label>` needs to be pressed, or anything else that nothing
    /// disables to be used.
    pub fn pressed(&self) -> BTreeSet<Need> {
        let all = [&self.there, &self.seen, &self.odd];
        all.into_iter().flatten().cloned().collect()
    }

    /// What it needs to be used by a key: what may keep one key from it keeps any
    /// other from what is beside it.
    pub fn by_a_key(&self) -> BTreeSet<Need> {
        let odd = self.odd.iter().cloned();
        let odd = odd.map(|need| Need::ByAKey(Box::new(need)));
        let all = [&self.there, &self.on].into_iter().flatten().cloned();
        all.chain(odd).collect()
    }

    /// What it needs to be in the page, and used by a key on an option of it.
    pub fn there(&self) -> BTreeSet<Need> {
        self.there.clone()
    }

    /// What it needs where it is there, but that it is not `disabled`: a form
    /// asks nothing of a field that is.
    pub fn shown(&self) -> BTreeSet<Need> {
        self.seen.iter().chain(&self.odd).cloned().collect()
    }

    /// May it be in the page and off?
    pub fn is_off(&self) -> bool {
        !self.on.is_empty()
    }

    /// Is it off whenever `other` is? What may be the first `<legend>` of a
    /// `disabled` `<fieldset>`, and may not, is off for what is `odd` in it.
    pub fn is_off_with(&self, other: &Placed) -> bool {
        other.on.is_subset(&self.on) && other.odd.is_subset(&self.odd)
    }

    /// Is it one of the same form as `other`, where that is known?
    pub fn is_beside(&self, other: &Placed) -> Option<bool> {
        match (&self.form, &other.form) {
            (Some(a), Some(b)) if a == b => Some(true),
            (None | Some(Of::Named(_)), _) | (_, None | Some(Of::Named(_))) => None,
            _ => Some(false),
        }
    }
}

/// **Where each element of `roots` is.** `written` is what an expression says,
/// where two that are written the same say the same.
pub fn placed(
    body: &Body,
    roots: &[NodeId],
    written: &dyn Fn(ExprId) -> Option<String>,
    heads: Heads<'_>,
) -> BTreeMap<NodeId, Placed> {
    // The one form of each `id`, which two branches of a block may share.
    let mut forms: BTreeMap<Option<String>, Vec<NodeId>> = BTreeMap::new();
    for n in body.walk_markup(roots) {
        if let Node::Element { tag, attrs, .. } = body.node(n)
            && tag == "form"
            && let Some(id) = attribute(attrs, "id")
        {
            let id = id.value.text().map(str::to_string);
            forms.entry(id).or_default().push(n);
        }
    }
    let form_of = |id: &str| match forms.get(&Some(id.to_string())).map(Vec::as_slice) {
        Some([form]) if !forms.contains_key(&None) => Of::Form(*form),
        _ => Of::Named(id.to_string()),
    };
    let top = Placed {
        there: BTreeSet::new(),
        on: BTreeSet::new(),
        seen: BTreeSet::new(),
        odd: BTreeSet::new(),
        alone: false,
        form: Some(Of::Around),
    };
    let mut out = BTreeMap::new();
    let mut left: Vec<(NodeId, Placed)> = roots.iter().map(|n| (*n, top.clone())).collect();
    while let Some((n, is)) = left.pop() {
        match body.node(n) {
            Node::Element {
                tag,
                attrs,
                children,
                ..
            } => {
                let says = |a: &Attr| match a.value {
                    AttrValue::Expr(e) => written(e).map(Need::Not),
                    _ => None,
                };
                let kinds = Kind::of(tag, attrs);
                let used = [Kind::Submit, Kind::Choice, Kind::Input];
                let used = used.into_iter().find(|k| kinds.contains(k));
                let used = used.filter(|_| is_a_control(tag));
                // What it says of its own use, and of that of all it holds.
                let (mut own, mut inner) = (is.clone(), is.clone());
                inner.alone |= !is_known(body, n);
                if is.alone {
                    own.odd.insert(Need::Own(n));
                }
                let keeps = tag == "dialog" || tag == "details" && !opens(body, attrs, children);
                for a in attrs {
                    let need = || says(a).unwrap_or(Need::Own(n));
                    if is_named(a, "hidden") || is_named(a, "inert") {
                        own.seen.insert(need());
                        inner.seen.insert(need());
                    } else if is_named(a, "disabled") && is_a_control(tag) {
                        own.on.insert(need());
                    } else if is_named(a, "disabled") && tag == "fieldset" {
                        inner.on.insert(need());
                    } else {
                        let leaves = match (used, a.event()) {
                            // `labels` asks which form it is of, and who else is in
                            // its group.
                            (Some(k), _) => {
                                is_named(a, "checked")
                                    || is_named(a, "form")
                                    || leaves_on(tag, attrs, k, a, false)
                            }
                            (None, Some(_)) => !halts(a, true),
                            (None, None) => !shuts(tag, &html(&a.name)),
                        };
                        if !leaves {
                            own.odd.insert(Need::Own(n));
                        }
                    }
                }
                // Where it is not there to use, neither is what it holds.
                if own.odd.contains(&Need::Own(n)) {
                    inner.odd.insert(Need::Own(n));
                }
                if let Some(a) = attribute(attrs, "form") {
                    own.form = a.value.text().map(form_of);
                }
                if tag == "form" {
                    inner.form = Some(Of::Form(n));
                }
                // Those after the one that is always the first are like any other.
                let (mut before, mut headed) = (false, false);
                for (i, &c) in children.iter().enumerate() {
                    let mut inner = inner.clone();
                    let first = match tag == "fieldset" {
                        true => "legend",
                        false => "summary",
                    };
                    let apart = !headed && may_be_first(body, c, first, heads);
                    headed |= is_a(body, c, first);
                    let is_first = headed && !before;
                    before |= apart;
                    let at = if apart { i + 1 } else { 0 };
                    if tag == "fieldset" && apart && inner.on != is.on {
                        inner.on = is.on.clone();
                        if !is_first {
                            inner.odd.insert(Need::In(n, at));
                        }
                    }
                    if keeps {
                        inner.odd.insert(Need::In(n, at));
                    }
                    if is_a_part(tag) {
                        inner.there.insert(Need::In(n, 0));
                    }
                    left.push((c, inner));
                }
                out.insert(n, own);
            }
            Node::Block { children, .. } => {
                let mut branch = 0;
                for &c in children {
                    if matches!(body.node(c), Node::Branch { .. }) {
                        branch += 1;
                        continue;
                    }
                    let mut inner = is.clone();
                    inner.there.insert(Need::In(n, branch));
                    left.push((c, inner));
                }
            }
            _ => {}
        }
    }
    out
}

/// May what the view, or the slot, at a node shows be a `<legend>` or a
/// `<summary>` of the element that is in? One that is not known may be.
pub type Heads<'a> = &'a dyn Fn(NodeId) -> bool;

/// May `n`, or what a block or a view shows in its place, be a `<first>`?
pub fn may_be_first(body: &Body, n: NodeId, first: &str, heads: Heads<'_>) -> bool {
    match body.node(n) {
        Node::Block { children, .. } => {
            let mut children = children.iter();
            children.any(|c| may_be_first(body, *c, first, heads))
        }
        node => is_a(body, n, first) || shows_more(node) && heads(n),
    }
}

/// May the markup of `body` be the `<legend>` or the `<summary>` of what it is
/// shown in?
pub fn may_head(body: &Body, heads: Heads<'_>) -> bool {
    let first = ["legend", "summary"].into_iter();
    let mut first = first.flat_map(|first| body.markup().into_iter().map(move |n| (first, n)));
    first.any(|(first, n)| may_be_first(body, n, first, heads))
}

/// **What a `<label>` around it is of**: the first control in it, whatever that
/// is. Is it `n`, wherever `n` is there?
pub fn is_first_in(body: &Body, label: NodeId, n: NodeId) -> bool {
    before_in(body, Some(label), n).is_empty()
}

/// What may be before `n` in the `<label>`, which is then of that; in all of this
/// body, where the `<label>` is around the view.
pub fn before_in(body: &Body, label: Option<NodeId>, n: NodeId) -> Vec<NodeId> {
    let within = match label {
        Some(label) => body.walk_markup(&[label]),
        None => body.walk_markup(&body.markup()),
    };
    let before = within.into_iter().filter(|at| Some(*at) != label);
    let before = before.take_while(|at| *at != n);
    let may_be = |at: &NodeId| match body.node(*at) {
        Node::Element { tag, attrs, .. } => {
            is_a_control(tag) && type_of(attrs) != "hidden"
                || is_a_view(tag)
                || tag.contains('-')
                || matches!(tag.as_str(), "meter" | "output" | "progress" | "slot")
        }
        _ => false,
    };
    before.filter(may_be).collect()
}

/// **The elements that this one acts on**, by `id`: the form it is in, what it
/// opens or closes, what it is a label of.
fn references<'a>(tag: &'a str, attrs: &'a [Attr]) -> impl Iterator<Item = Called> + 'a {
    attrs.iter().filter_map(move |a| {
        let acts = match html(&a.name).as_str() {
            "form" | "commandfor" | "popovertarget" | "interestfor" => true,
            "for" => tag == "label",
            _ => false,
        };
        (acts && a.event().is_none()).then(|| Called::as_written(a, Name::Id))
    })
}

/// **May pressing a `<label>` of `n` press it, or change it, and is it sure to?**
/// Any control is pressed. A box is changed, and so is a file chosen; a browser
/// may open a colour's own box, and any other field has the focus, where it can.
pub fn by_a_label(body: &Body, n: NodeId, changes: bool) -> Option<bool> {
    let Node::Element { tag, attrs, .. } = body.node(n) else {
        return None;
    };
    let computed = attribute(attrs, "type").is_some_and(|a| matches!(a.value, AttrValue::Expr(_)));
    let of_type = type_of(attrs);
    match of_type.as_str() {
        of if computed || !is_a_control(tag) || of == "hidden" => Some(false),
        _ if !changes => Some(true),
        "checkbox" | "radio" | "file" => Some(true),
        "color" => Some(false),
        _ => None,
    }
}

/// Does Enter in the `<input>` `n` submit its form? A browser opens a colour's
/// own box.
pub fn is_entered(body: &Body, n: NodeId) -> bool {
    matches!(body.node(n), Node::Element { attrs, .. } if type_of(attrs) != "color")
}

/// **What `n` acts on**, by what it calls it: `references`, the other radio
/// buttons of its group, and what is in it, as a `<label>` or a `<form>`.
pub fn acts_on(body: &Body, n: NodeId) -> Vec<Called> {
    let Node::Element { tag, attrs, .. } = body.node(n) else {
        return Vec::new();
    };
    let mut out: Vec<Called> = references(tag, attrs).collect();
    if Kind::of(tag, attrs).contains(&Kind::Radio) {
        out.extend(group_of(attrs));
    }
    if tag == "label" && attribute(attrs, "for").is_none() {
        out.push(Called::by(Name::Label(None)));
    }
    if tag == "form" {
        out.push(Called::by(Name::Form(None)));
        out.extend(attribute(attrs, "id").map(|a| Called::as_written(a, Name::Of)));
    }
    out
}

/// **Can a reader use the field to change what it was given?** Else its form
/// takes that, or refuses it.
pub fn is_open(tag: &str, attrs: &[Attr]) -> bool {
    let k = if tag == "select" {
        Kind::Choice
    } else {
        Kind::Input
    };
    attrs
        .iter()
        .all(|a| LIMITS.contains(&html(&a.name).as_str()) || leaves_on(tag, attrs, k, a, false))
}

/// **Does the button open what it names, wherever it can be pressed?** One that
/// submits a form, or resets it, does that and no more.
pub fn opens_another(tag: &str, attrs: &[Attr], in_a_form: bool) -> bool {
    let of_type = type_of(attrs);
    let is = match tag {
        "button" => of_type == "button" || !in_a_form,
        "input" => {
            of_type == "button"
                || !in_a_form && matches!(of_type.as_str(), "submit" | "image" | "reset")
        }
        _ => false,
    };
    is && attribute(attrs, "popovertarget").is_some()
        && attrs.iter().all(|a| match a.event() {
            Some(_) => !halts(a, true),
            None => {
                let name = html(&a.name);
                idle(&name) || matches!(name.as_str(), "type" | "tabindex" | "popovertarget")
            }
        })
}

/// Is `n` a popover or a dialog: shut until something that names it opens it,
/// or a dialog's own `open` does?
pub fn is_opened(body: &Body, n: NodeId) -> bool {
    matches!(body.node(n), Node::Element { tag, attrs, .. }
        if tag == "dialog" || attribute(attrs, "popover").is_some())
}

/// **Can the control be used as `k` wherever it is**, by all it says but which
/// form it is of?
pub fn is_sent(tag: &str, attrs: &[Attr], k: Kind) -> bool {
    matches!(k, Kind::Submit | Kind::Default | Kind::Skips)
        && Kind::of(tag, attrs).contains(&k)
        && k.sure(tag, attrs)
        && (attrs.iter()).all(|a| is_named(a, "form") || leaves_on(tag, attrs, k, a, false))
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
            out.insert(n, Held::offered(body, children, shows));
        }
        if tag == "input"
            && let Some(list) = attribute(attrs, "list")
        {
            let list = Called::as_written(list, Name::Id).name;
            let lists = all.iter().copied().filter(|d| {
                matches!(body.node(*d), Node::Element { tag, .. } if tag == "datalist")
                    && name_of(body, *d).is_some_and(|id| meets(&id.name, &list))
            });
            let lists: Vec<NodeId> = lists.collect();
            out.insert(n, Held::offered(body, &lists, shows));
        }
    }
    out
}

/// **Does this attribute decide that a control of kind `k` can be used, or what
/// it may be changed to?** That an event of it ran tells what each says. Not
/// `value`, which is what it hands back.
pub fn decides_use(tag: &str, attrs: &[Attr], k: Kind, name: &str) -> bool {
    let name = html(name);
    if k == Kind::Radio && name == "name" {
        return true;
    }
    if idle(&name) || k == Kind::Default && name == "disabled" {
        return false;
    }
    // A checkbox changes whichever it was, one of a group once another of it is
    // chosen, which `labels` asks of, and a `<details>` is itself there to
    // press, open or not.
    if name == "checked"
        && tag == "input"
        && matches!(type_of(attrs).as_str(), "checkbox" | "radio")
        || name == "open" && tag == "details"
    {
        return false;
    }
    bears_on(&name).is_none_or(|kinds| kinds.contains(&k))
}

/// **Does this attribute of `n` decide that all in it can be used**, as an
/// `{#if}` around it would? `opened_by` says when a `<details>`'s `open` does.
pub fn switches(body: &Body, n: NodeId, name: &str) -> bool {
    matches!(body.node(n), Node::Element { tag, .. } if shuts(tag, &html(name)))
}

/// **The child that a switch leaves on**: the first `<legend>` of a `disabled`
/// `<fieldset>`, and the `<summary>` of a `<details>` that is not `open`.
pub fn spared(body: &Body, tag: &str, name: &str, children: &[NodeId]) -> Option<NodeId> {
    let first = match (tag, html(name).as_str()) {
        ("fieldset", "disabled") => "legend",
        ("details", "open") => "summary",
        _ => return None,
    };
    for &c in children {
        match body.node(c) {
            Node::Element { tag, .. } if tag == first => return Some(c),
            // It may hold the first.
            node if shows_more(node) => return None,
            _ => {}
        }
    }
    None
}

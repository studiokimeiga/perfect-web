//! **An attribute is one its element has** (ADR-0471).
//!
//! PW5054 refuses an attribute HTML does not give the element it is written on:
//! `<p className="big">`, `<img scr="/a.png">`, `<button href="/x">`. Each was
//! sent as written until 2026-12-27, and did nothing.
//!
//! Which attributes an element has is [`crate::html_attributes`]', made from
//! the standard's index. Beside it an element takes what the language writes in
//! a tag, `on:press` and `style:width`, and what a few other standards add to
//! HTML ([`ELSEWHERE`], RDFa).
//!
//! **A name is read as HTML reads it, whatever its case** (ADR-0095):
//! `tabIndex` and `readOnly` are sent as they are written, and work.
//!
//! **What is not known is not judged**: a component's props, a custom element's
//! attributes, an element HTML does not list, and what a drawing holds. In a
//! drawing a name React or Vue reads is refused, which no standard has.

use std::collections::BTreeSet;

use pw_syntax::habits;

use crate::codes;
use crate::diagnostics::{Detector, Diagnostic, Related, Repair, Severity};
use crate::hir::{Attr, AttrValue, Body, Expr, Hir, Node, NodeId};
use crate::html_attributes::{ATTRIBUTES, ELEMENTS, GLOBAL, TAKE_ANY};

/// **What other standards add to HTML**, that a browser reads from markup, each
/// with the elements it is for (none is every element) and where it was read,
/// on 2026-12-27. Refused, each would be told that it does nothing. Some are
/// read by one browser alone, which is more than none.
const ELSEWHERE: &[(&str, &[&str])] = &[
    // WebKit's list of the attributes it reads, https://github.com/WebKit/WebKit/
    // blob/main/Source/WebCore/html/HTMLAttributeNames.in
    ("autopictureinpicture", &["video"]),
    ("x-webkit-airplay", &["audio", "video"]),
    // HTML Media Capture, https://www.w3.org/TR/html-media-capture/
    ("capture", &["input"]),
    // Controls List API, https://wicg.github.io/controls-list/
    ("controlslist", &["audio", "video"]),
    // Iframe credentialless, https://wicg.github.io/anonymous-iframe/
    ("credentialless", &["iframe"]),
    // CSP: Embedded Enforcement, https://w3c.github.io/webappsec-cspee/
    ("csp", &["iframe"]),
    // Picture-in-Picture, https://www.w3.org/TR/picture-in-picture/
    ("disablepictureinpicture", &["video"]),
    // Remote Playback API, https://www.w3.org/TR/remote-playback/
    ("disableremoteplayback", &["audio", "video"]),
    // Element Timing API, https://w3c.github.io/element-timing/
    ("elementtiming", &[]),
    // CSS Shadow Module, https://drafts.csswg.org/css-shadow-1/
    ("exportparts", &[]),
    ("part", &[]),
    // Scoped focusgroup, https://open-ui.org/components/scoped-focusgroup.explainer/
    ("focusgroup", &[]),
    // Interest invokers, https://open-ui.org/components/interest-invokers.explainer/
    ("interestfor", &["a", "area", "button"]),
    // VirtualKeyboard API, https://www.w3.org/TR/virtual-keyboard/
    ("virtualkeyboardpolicy", &[]),
    // File and Directory Entries API, https://wicg.github.io/entries-api/
    ("webkitdirectory", &["input"]),
];

/// Those of [`ELSEWHERE`] whose presence is their value, whatever it says.
pub(crate) const BOOLEAN_ELSEWHERE: &[&str] = &[
    "autopictureinpicture",
    "credentialless",
    "disablepictureinpicture",
    "disableremoteplayback",
    "webkitdirectory",
];

/// Those whose presence is their value on a custom element too: every element's, and those
/// that a component of anyone's means so, as `<my-dialog open={shown}>`. Another that a
/// standard gives one or two elements, `alpha` or `credentialless`, is its author's there,
/// a text if a text is given. So is one that a table above gains, until it is put here.
pub(crate) const BOOLEAN_ON_A_CUSTOM_ELEMENT: &[&str] = &[
    "allowfullscreen",
    "async",
    "autofocus",
    "autoplay",
    "checked",
    "controls",
    "customelementregistry",
    "default",
    "defer",
    "disabled",
    "formnovalidate",
    "headingreset",
    "hidden",
    "inert",
    "ismap",
    "itemscope",
    "loop",
    "multiple",
    "muted",
    "nomodule",
    "novalidate",
    "open",
    "playsinline",
    "readonly",
    "required",
    "reversed",
    "selected",
];

/// **SVG's elements**, but those HTML has too (`a`, `script`, `style` and
/// `title`), in lower case: SVG 2, <https://www.w3.org/TR/SVG2/eltindex.html>,
/// read on 2026-12-27. A view may hold a part of a drawing, `<g>..</g>`.
const DRAWING: &[&str] = &[
    "animate",
    "animatemotion",
    "animatetransform",
    "circle",
    "clippath",
    "defs",
    "desc",
    "ellipse",
    "feblend",
    "fecolormatrix",
    "fecomponenttransfer",
    "fecomposite",
    "feconvolvematrix",
    "fediffuselighting",
    "fedisplacementmap",
    "fedistantlight",
    "fedropshadow",
    "feflood",
    "fefunca",
    "fefuncb",
    "fefuncg",
    "fefuncr",
    "fegaussianblur",
    "feimage",
    "femerge",
    "femergenode",
    "femorphology",
    "feoffset",
    "fepointlight",
    "fespecularlighting",
    "fespotlight",
    "fetile",
    "feturbulence",
    "filter",
    "foreignobject",
    "g",
    "image",
    "line",
    "lineargradient",
    "marker",
    "mask",
    "metadata",
    "mpath",
    "path",
    "pattern",
    "polygon",
    "polyline",
    "radialgradient",
    "rect",
    "set",
    "stop",
    "switch",
    "symbol",
    "text",
    "textpath",
    "tspan",
    "use",
    "view",
];

/// **SVG's presentation attributes that have a hyphen**, which React writes as
/// one word, `strokeWidth`, and a browser then does not know: SVG 2,
/// <https://www.w3.org/TR/SVG2/styling.html>, read on 2026-12-27.
const HYPHENATED: &[&str] = &[
    "alignment-baseline",
    "baseline-shift",
    "clip-path",
    "clip-rule",
    "color-interpolation",
    "color-interpolation-filters",
    "dominant-baseline",
    "fill-opacity",
    "fill-rule",
    "flood-color",
    "flood-opacity",
    "font-family",
    "font-size",
    "font-size-adjust",
    "font-stretch",
    "font-style",
    "font-variant",
    "font-weight",
    "glyph-orientation-vertical",
    "image-rendering",
    "letter-spacing",
    "lighting-color",
    "marker-end",
    "marker-mid",
    "marker-start",
    "mask-type",
    "paint-order",
    "pointer-events",
    "shape-rendering",
    "stop-color",
    "stop-opacity",
    "stroke-dasharray",
    "stroke-dashoffset",
    "stroke-linecap",
    "stroke-linejoin",
    "stroke-miterlimit",
    "stroke-opacity",
    "stroke-width",
    "text-anchor",
    "text-decoration",
    "text-overflow",
    "text-rendering",
    "transform-origin",
    "unicode-bidi",
    "vector-effect",
    "white-space",
    "word-spacing",
    "writing-mode",
];

/// **RDFa's attributes, which any element may have**: HTML+RDFa 1.1,
/// <https://www.w3.org/TR/html-rdfa/>, read on 2026-12-27.
const RDFA: &[&str] = &[
    "about", "datatype", "inlist", "prefix", "property", "resource", "typeof", "vocab",
];

/// And those that are words of HTML's too. Without one of [`RDFA`]'s beside it,
/// each is HTML's: `<p rel="author">` says nothing.
const RDFA_BESIDE: &[&str] = &["content", "rel", "rev"];

/// **What HTML took out and left to CSS**, and the elements it was on: what the
/// standard's list of them ends with "Use CSS instead", at
/// <https://html.spec.whatwg.org/multipage/obsolete.html>, read on 2026-12-27.
/// A browser reads most of them still. The standard says no page may write one.
const LEFT_TO_CSS: &[(&str, &[&str])] = &[
    (
        "align",
        &[
            "caption", "col", "div", "embed", "h1", "h2", "h3", "h4", "h5", "h6", "hr", "iframe",
            "img", "input", "legend", "object", "p", "table", "tbody", "td", "tfoot", "th",
            "thead", "tr",
        ],
    ),
    ("alink", &["body"]),
    ("allowtransparency", &["iframe"]),
    (
        "background",
        &["body", "table", "tbody", "td", "tfoot", "th", "thead", "tr"],
    ),
    ("bgcolor", &["body", "table", "td", "th", "tr"]),
    ("border", &["img", "input", "object", "table"]),
    ("bordercolor", &["table"]),
    ("bottommargin", &["body"]),
    ("cellpadding", &["table"]),
    ("cellspacing", &["table"]),
    (
        "char",
        &["col", "tbody", "td", "tfoot", "th", "thead", "tr"],
    ),
    (
        "charoff",
        &["col", "tbody", "td", "tfoot", "th", "thead", "tr"],
    ),
    ("clear", &["br"]),
    ("color", &["hr"]),
    ("compact", &["dl", "menu", "ol", "ul"]),
    ("frame", &["table"]),
    ("frameborder", &["iframe"]),
    ("framespacing", &["iframe"]),
    (
        "height",
        &["table", "tbody", "td", "tfoot", "th", "thead", "tr"],
    ),
    ("hspace", &["embed", "iframe", "img", "input", "object"]),
    ("leftmargin", &["body"]),
    ("link", &["body"]),
    ("marginheight", &["body", "iframe"]),
    ("marginwidth", &["body", "iframe"]),
    ("noshade", &["hr"]),
    ("nowrap", &["td", "th"]),
    ("rightmargin", &["body"]),
    ("rules", &["table"]),
    ("scrolling", &["iframe"]),
    ("size", &["hr"]),
    ("text", &["body"]),
    ("topmargin", &["body"]),
    ("type", &["li", "ul"]),
    (
        "valign",
        &["col", "tbody", "td", "tfoot", "th", "thead", "tr"],
    ),
    ("vlink", &["body"]),
    ("vspace", &["embed", "iframe", "img", "input", "object"]),
    ("width", &["col", "hr", "pre", "table", "td", "th"]),
];

/// And those of them that say how a thing looks, on whatever they are written.
const LOOKS: &[&str] = &[
    "align",
    "background",
    "bgcolor",
    "border",
    "bordercolor",
    "cellpadding",
    "cellspacing",
    "hspace",
    "nowrap",
    "valign",
    "vspace",
];

/// **What HTML took out for something else of its own**, from the same page,
/// where one sentence can say what: not `datasrc`, whose answer is a program.
const REPLACED: &[(&str, &[&str], &str)] = &[
    (
        "axis",
        &["td", "th"],
        "write `scope` on the `<th>` it belongs to",
    ),
    (
        "charset",
        &["a", "link"],
        "take it out: the file it links to says its own as it is served",
    ),
    (
        "coords",
        &["a"],
        "write it on an `<area>`, in the image's `<map>`",
    ),
    (
        "longdesc",
        &["iframe", "img"],
        "link to the description beside it, with an `<a>`",
    ),
    ("name", &["a", "embed", "img", "option"], "write `id`"),
    ("rev", &["a", "link"], "write `rel`, with the opposite word"),
    (
        "shape",
        &["a"],
        "write it on an `<area>`, in the image's `<map>`",
    ),
    ("summary", &["table"], "write it as the table's `<caption>`"),
];

/// The elements no template writes, or whose attributes are another rule's to
/// judge, so nobody is sent there: a page's metadata is PW5034's, and code and
/// a document's base PW5023's and PW5024's.
const NOT_WRITTEN: &[&str] = &["base", "script", "slot"];

/// Each attribute in `hir`'s markup that its element does not have.
pub fn check(hir: &Hir) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    for (decl_id, decl) in hir.all_decls() {
        let Some(body_id) = decl.body else { continue };
        let body = hir.body(body_id);
        let markup = Markup::of(body);
        for n in body.walk_markup(&markup.roots) {
            let Node::Element { tag, attrs, .. } = body.node(n) else {
                continue;
            };
            for a in markup.wrong(n) {
                let written = match markup.drawn.contains(&n) {
                    true => {
                        of_a_drawing(&a.name).map(|name| format!("write `{name}`, as SVG does"))
                    }
                    false => None,
                };
                let instead = written.unwrap_or_else(|| instead(body, tag, attrs, a));
                out.push(refused(hir, decl_id, &decl.name, tag, instead, a));
            }
        }
    }
    out
}

/// The markup of one declaration, and what of it HTML's table does not judge.
struct Markup<'a> {
    body: &'a Body,
    roots: Vec<NodeId>,
    /// Every node of a drawing: what `<svg>` and `<math>` hold, and those tags.
    drawn: BTreeSet<NodeId>,
    /// What the declaration animates, so that `animation={pulse}` is taken.
    animated: BTreeSet<&'a str>,
}

impl<'a> Markup<'a> {
    fn of(body: &'a Body) -> Self {
        let mut roots = Vec::new();
        let mut animated = BTreeSet::new();
        for e in body.walk() {
            match body.expr(e) {
                Expr::Template { roots: r, .. } => roots.extend(r.iter().copied()),
                Expr::Keyword {
                    keyword, modifiers, ..
                } if keyword == "animate" => {
                    animated.extend(modifiers.iter().map(String::as_str));
                }
                _ => {}
            }
        }
        let drawn = drawn(body, &roots);
        Self {
            body,
            roots,
            drawn,
            animated,
        }
    }

    /// The attributes the element `n` is given and does not have.
    fn wrong(&self, n: NodeId) -> impl Iterator<Item = &'a Attr> {
        let (element, attrs) = match self.body.node(n) {
            Node::Element { tag, attrs, .. } => (tag.to_ascii_lowercase(), attrs.as_slice()),
            _ => (String::new(), &[][..]),
        };
        let drawn = self.drawn.contains(&n);
        let judged =
            !names_its_own(self.body, n) && (drawn || is_judged(self.body, n, &element, attrs));
        attrs.iter().filter(move |a| {
            judged
                && match drawn {
                    // No drawing's standard has a name of React's or Vue's.
                    true => of_a_drawing(&a.name).is_some() || habits::attribute(&a.name).is_some(),
                    false => !self.animates(a) && !takes(&element, attrs, a),
                }
        })
    }

    /// `animation={pulse}`, where the declaration animates `pulse`.
    fn animates(&self, a: &Attr) -> bool {
        a.name == "animation"
            && matches!(&a.value, AttrValue::Expr(e)
                if matches!(self.body.expr(*e), Expr::Name(n) if self.animated.contains(n.as_str())))
    }
}

/// Every node of a drawing: `<svg>`, `<math>` and what they hold, whose
/// elements and attributes are other standards': `<a>`, `<style>` and `<title>`
/// are SVG's too. So is a part of one that a view has alone: an element of
/// [`DRAWING`], and an `<a>` that holds one.
fn drawn(body: &Body, roots: &[NodeId]) -> BTreeSet<NodeId> {
    let mut out = BTreeSet::new();
    for n in body.walk_markup(roots) {
        let Node::Element { tag, children, .. } = body.node(n) else {
            continue;
        };
        let begins = match tag.to_ascii_lowercase().as_str() {
            "svg" | "math" => true,
            "a" => holds_a_part(body, children),
            tag => DRAWING.contains(&tag),
        };
        let mut inside = if begins { vec![n] } else { Vec::new() };
        while let Some(n) = inside.pop() {
            if !out.insert(n) {
                continue;
            }
            match body.node(n) {
                Node::Element { children, .. } | Node::Block { children, .. } => {
                    inside.extend(children.iter().copied());
                }
                // Markup a value chooses: `{if big { <circle /> } else { .. }}`.
                Node::Interpolation(e) => {
                    for e in body.walk_from(*e) {
                        if let Expr::Template { roots, .. } = body.expr(e) {
                            inside.extend(roots.iter().copied());
                        }
                    }
                }
                Node::Text(_) | Node::Branch { .. } => {}
            }
        }
    }
    out
}

/// Is one of `nodes`, or one in a block of theirs, an element only SVG has?
fn holds_a_part(body: &Body, nodes: &[NodeId]) -> bool {
    nodes.iter().any(|n| match body.node(*n) {
        Node::Element { tag, .. } => DRAWING.contains(&tag.to_ascii_lowercase().as_str()),
        Node::Block { children, .. } => holds_a_part(body, children),
        _ => false,
    })
}

/// What SVG calls what React writes as `written`: `strokeWidth`, `xlinkHref`.
/// `fontstyle`, with no capital, is a name MathML had.
fn of_a_drawing(written: &str) -> Option<&'static str> {
    if !written.contains(|c: char| c.is_ascii_uppercase()) {
        return None;
    }
    let whole = |h: &&&str| {
        let letters = h.bytes().filter(|b| *b != b'-');
        letters.eq(written.bytes().map(|b| b.to_ascii_lowercase()))
    };
    let href = written.eq_ignore_ascii_case("xlinkHref").then_some("href");
    href.or_else(|| HYPHENATED.iter().find(whole).copied())
}

/// Is what this element is given its own to name? A component's props are, a
/// custom element's attributes, and what stands beside a resource:
/// `<Bar strokeWidth={w} />` in an `<svg>` is right.
fn names_its_own(body: &Body, n: NodeId) -> bool {
    matches!(body.node(n), Node::Element { tag, attrs, .. }
        if tag.contains(['-', '.'])
            || tag.starts_with(|c: char| c.is_ascii_uppercase())
            || attrs.iter().any(crate::template_ir::mounts))
}

/// Is what this element is given HTML's to say, and this rule's?
fn is_judged(body: &Body, n: NodeId, element: &str, attrs: &[Attr]) -> bool {
    // A `<stream>`'s parts are in no list.
    ELEMENTS.contains(&element)
        && !TAKE_ANY.contains(&element)
        && !NOT_WRITTEN.contains(&element)
        // A page's metadata and its canonical address are the host's to write,
        // and PW5034 and PW5035 say which attributes it writes.
        && (element != "meta" || attrs.iter().any(|a| a.name == "itemprop"))
        && !crate::canonical::is_canonical_link(body, n)
}

/// Does `element`, given `attrs`, take `a`?
fn takes(element: &str, attrs: &[Attr], a: &Attr) -> bool {
    let name = a.name.to_ascii_lowercase();
    let beside = |names: &[&str]| {
        attrs
            .iter()
            .any(|a| names.contains(&a.name.to_ascii_lowercase().as_str()))
    };
    match name.as_str() {
        // The language's own, in its own case: an event, a frame's value, and
        // a `bind:` that is not `bind:value`, which PW5304 answers.
        _ if ["on:", "style:", "bind:"]
            .iter()
            .any(|p| a.name.starts_with(p)) =>
        {
            true
        }
        // PW5033 knows which of these there are.
        _ if name.starts_with("aria-") => true,
        _ if name.starts_with("data-") => true,
        "role" => true,
        // The language's: written as the textarea's text (PW5036).
        "value" if element == "textarea" => true,
        // As HTML once had it. PW5023 answers a type that is not CSS's.
        "type" if element == "style" => true,
        // HTML allows it beside `lang`, for what reads the page as XML.
        "xml:lang" => beside(&["lang"]),
        // Which HTML allows with this one value, and reads nothing from.
        "xmlns" => a.value.text() == Some("http://www.w3.org/1999/xhtml"),
        _ if RDFA.contains(&name.as_str()) => true,
        _ if RDFA_BESIDE.contains(&name.as_str()) && beside(RDFA) => true,
        _ => has(element, &name),
    }
}

/// Does a standard give `element` the attribute `name`, both in lower case?
pub(crate) fn has(element: &str, name: &str) -> bool {
    let on = |table: &[(&str, &[&str])], every: bool| {
        table
            .iter()
            .any(|(a, on)| *a == name && (on.contains(&element) || every && on.is_empty()))
    };
    GLOBAL.contains(&name) || on(ATTRIBUTES, false) || on(ELSEWHERE, true)
}

/// **The attribute of `n` that was meant for `name`**, which its element has and
/// it is not: `<img atl="A cat">` is one mistake, told once, so PW5053 does not
/// ask such an `<img>` for its `alt` too. None where this rule says nothing of
/// it, as in a drawing: the other rule's answer is then the only one.
///
/// The rest of the page is read only for one that is near it, and not for one
/// that is it: each `<form method="post">` read the whole of its page.
pub(crate) fn meant<'a>(body: &'a Body, n: NodeId, name: &str) -> Option<&'a Attr> {
    let Node::Element { tag, attrs, .. } = body.node(n) else {
        return None;
    };
    let near = |a: &&Attr| {
        let written = a.name.to_ascii_lowercase();
        name == "for" && written == "htmlfor"
            || written != name && nearest(&tag.to_ascii_lowercase(), &written).contains(&name)
    };
    attrs.iter().find(near)?;
    Markup::of(body).wrong(n).find(near)
}

fn refused(
    hir: &Hir,
    decl_id: crate::hir::DeclId,
    decl: &str,
    tag: &str,
    instead: String,
    a: &Attr,
) -> Diagnostic {
    let code = codes::UNKNOWN_ATTRIBUTE;
    Diagnostic {
        code: code.id,
        invariant: code.invariant,
        reason: "unknown_attribute",
        detector: Detector::DeclarationRule,
        severity: Severity::Error,
        message: format!("`<{tag}>` has no attribute `{}`", a.name),
        primary_span: a.span.start..a.span.start + a.name.len(),
        related: vec![Related::new(
            hir.decl_span(decl_id),
            format!("`{decl}` renders this"),
        )],
        explanation: Some(
            "Which attributes an element has is the HTML standard's to say. A browser keeps one \
             it does not know and does nothing with it, so a name mistyped, or one another \
             framework reads, is a page that does less than it says, and nobody is told."
                .to_string(),
        ),
        repairs: vec![Repair {
            description: instead,
            replacement: None,
        }],
    }
}

/// What to write instead of `a`, which `tag`, given `attrs`, does not have. A
/// habit of another framework's is answered after this (`crate::habits`).
fn instead(body: &Body, tag: &str, attrs: &[Attr], a: &Attr) -> String {
    let (element, written) = (&*tag.to_ascii_lowercase(), &*a.name);
    let name = written.to_ascii_lowercase();
    let computed = match &a.value {
        AttrValue::Expr(e) => !matches!(body.expr(*e), Expr::Literal(_)),
        AttrValue::Static(_) | AttrValue::None => false,
    };
    // No `style` holds a value the page computes, and a class may.
    let in_css = match computed {
        true => {
            "take it out, and choose a class whose CSS says it, as \
                 `class={if wide { \"wide\" } else { \"\" }}`"
        }
        false => "take it out, and say it in CSS, in a `<style>` or the element's `style`",
    };
    let on = |(a, on): &(&str, &[&str])| *a == name && on.contains(&element);
    if LEFT_TO_CSS.iter().any(on) || LOOKS.contains(&&*name) {
        return in_css.into();
    }
    if name == "content"
        && attrs
            .iter()
            .any(|a| a.name.eq_ignore_ascii_case("itemprop"))
    {
        return "write both on a `<meta>` beside it, as \
                `<meta itemprop=\"price\" content=\"10.00\" />`"
            .into();
    }
    let replaced = |(a, on, _): &&(&str, &[&str], &str)| *a == name && on.contains(&element);
    if let Some((_, _, help)) = REPLACED.iter().find(replaced) {
        return (*help).to_string();
    }
    if let Some(on) = elements_with(&name) {
        // A colour or a size is CSS's, but for what is drawn or loaded.
        return match name.as_str() {
            "color" | "height" | "width" => in_css.into(),
            _ if on.is_empty() => "take it out".into(),
            _ => format!(
                "take it out, or write it on an element that has it: {}",
                either(on.iter().map(|e| format!("`<{e}>`")).collect())
            ),
        };
    }
    let near = nearest(element, &name);
    if !near.is_empty() {
        return format!(
            "write {}, the nearest {} `<{element}>` has",
            either(near.iter().map(|n| format!("`{n}`")).collect()),
            if near.len() == 1 { "name" } else { "names" }
        );
    }
    match name.split_once(':') {
        Some(("xml" | "xlink", local)) if has(element, local) => {
            format!("write `{local}`, which HTML reads without the prefix")
        }
        Some(("xml" | "xlink" | "xmlns", _)) => "take it out".into(),
        Some(_) => "take it out: an event is written `on:press={() => ..}`, and a field's value \
                    `bind:value={name}`"
            .into(),
        None => format!(
            "take it out, or write a name of your own as `data-{}`",
            own(written)
        ),
    }
}

/// The elements a template can write that have the attribute `name`, where HTML
/// has it at all. `srcdoc` is no template's to write (PW5023).
fn elements_with(name: &str) -> Option<Vec<&'static str>> {
    let mut tables = ATTRIBUTES.iter().chain(ELSEWHERE);
    let (_, on) = tables.find(|(a, _)| *a == name)?;
    let written = |e: &&&str| {
        let host = **e == "meta" && matches!(name, "charset" | "http-equiv" | "media");
        !NOT_WRITTEN.contains(e) && !host && name != "srcdoc"
    };
    Some(on.iter().filter(written).copied().collect())
}

/// `a`, `a or b`, `a, b or c`.
fn either(names: Vec<String>) -> String {
    match names.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} or {last}", rest.join(", ")),
        _ => names.concat(),
    }
}

/// Words that are a letter from an attribute's name and mean another thing: a
/// place's `lat` and `lng`, a table's `tile`, and `ref`, which React and Vue read.
const WORDS: &[&str] = &[
    "from", "insert", "lat", "lng", "none", "ref", "refer", "score", "sites", "tile",
];

/// **The names `element` has that are nearest to `name`**, a slip of the hand
/// away: one letter left out, added, changed or changed places with the next,
/// or two of them in a name of eight letters or more. None where nothing is
/// that near, or where more than three are.
///
/// **In four letters or fewer, another letter is another word**: `row` is not
/// `rel`, nor `rule` a `role`. Nor is one of [`WORDS`] a slip. What begins with
/// `no` or `un` is the opposite of what does not: `validate` is no
/// `novalidate`, and `unchecked` no `checked`. And a
/// name of two letters, `id`, is near too many: `idx`, `pid`, `sid`.
fn nearest(element: &str, name: &str) -> Vec<&'static str> {
    let letters = name.len();
    let far = match letters {
        0..3 => return Vec::new(),
        _ if WORDS.contains(&name) => return Vec::new(),
        3..8 => 1,
        _ => 2,
    };
    let own = ATTRIBUTES
        .iter()
        .filter(|(a, on)| on.contains(&element) && *a != "srcdoc")
        .map(|(a, _)| *a);
    let aria = crate::check::ARIA_ATTRIBUTES.iter().map(|(a, _)| *a);
    let mut found: Vec<(usize, &str)> = own
        .chain(GLOBAL.iter().copied())
        .chain(["role"])
        .chain(aria)
        .filter(|a| {
            let sorted = |s: &str| {
                let mut b = s.as_bytes().to_vec();
                b.sort_unstable();
                b
            };
            a.len() > 2
                && a.starts_with("no") == name.starts_with("no")
                && !name.starts_with("un")
                && (letters > 4 || a.len() != letters || sorted(a) == sorted(name))
        })
        .map(|a| (slips(name, a), a))
        .filter(|(n, _)| *n <= far)
        .collect();
    let least = found.iter().map(|(n, _)| *n).min();
    found.retain(|(n, _)| Some(*n) == least);
    found.sort_unstable();
    match found.len() {
        0..=3 => found.into_iter().map(|(_, a)| a).collect(),
        _ => Vec::new(),
    }
}

/// How many slips make `b` of `a`: a letter left out, added, changed, or
/// changed places with the next, each letter in one at most.
fn slips(a: &str, b: &str) -> usize {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let mut rows = vec![(0..=b.len()).collect::<Vec<usize>>()];
    for i in 1..=a.len() {
        let mut row = vec![i];
        for j in 1..=b.len() {
            let changed = rows[i - 1][j - 1] + usize::from(a[i - 1] != b[j - 1]);
            let mut least = changed.min(rows[i - 1][j] + 1).min(row[j - 1] + 1);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                least = least.min(rows[i - 2][j - 2] + 1);
            }
            row.push(least);
        }
        rows.push(row);
    }
    rows[a.len()][b.len()]
}

/// `written` as the rest of a `data-` name, which holds no capital: `userId` is
/// `user-id`. `..` where it holds what is no letter, digit or hyphen.
fn own(written: &str) -> String {
    let mut out = String::new();
    let mut after = '-';
    for c in written.chars() {
        if !(c.is_ascii_alphanumeric() || c == '-') {
            return "..".to_string();
        }
        if c.is_ascii_uppercase() && !(after.is_ascii_uppercase() || after == '-') {
            out.push('-');
        }
        out.push(c.to_ascii_lowercase());
        after = c;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{own, slips};

    #[test]
    fn a_slip_is_one_letter_or_two_that_changed_places() {
        for (a, b, n) in [
            ("class", "class", 0),
            ("clas", "class", 1),
            ("classs", "class", 1),
            ("clads", "class", 1),
            ("scr", "src", 1),
            ("herf", "href", 1),
            ("tabidx", "tabindex", 2),
            ("", "src", 3),
        ] {
            assert_eq!(slips(a, b), n, "{a} {b}");
            assert_eq!(slips(b, a), n, "{b} {a}");
        }
    }

    #[test]
    fn a_name_of_ones_own_holds_no_capital() {
        for (written, name) in [
            ("foo", "foo"),
            ("userId", "user-id"),
            ("UserID", "user-id"),
            ("innerHTML", "inner-html"),
            ("hx-get", "hx-get"),
            ("a.b", ".."),
        ] {
            assert_eq!(own(written), name, "{written}");
        }
    }
}

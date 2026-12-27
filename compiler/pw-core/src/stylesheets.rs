//! **A `<style>` is CSS, as it is written** (ADR-0464).
//!
//! Its text is one text (`pw_syntax::stylesheet`): no hole opens in it, so no
//! value of a program is ever in a stylesheet. Two things are asked of it:
//!
//! - PW5023: it holds nothing written for a value. `<style>{css}</style>` was
//!   refused for the value it wrote; as text it would be sent as it is, and a
//!   browser would drop it and say nothing. Braces that are no CSS are
//!   refused, and so is a name the program has, in braces in a string.
//!   An attribute that nothing here reads, `lang="scss"` or `scoped`, is told
//!   too.
//! - PW5052: what it fetches is this origin's, as what the markup around it
//!   fetches is (ADR-0333): the page's policy would refuse it.

use std::collections::BTreeSet;

use crate::codes;
use crate::diagnostics::{Detector, Diagnostic, Related, Repair, Severity};
use crate::hir::{Attr, AttrValue, Body, Decl, DeclKind, Expr, Hir, Node, Pattern, Span};
use pw_syntax::stylesheet;

/// What is wrong in `hir`'s `<style>` elements.
pub fn check(hir: &Hir) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    for (decl_id, decl) in hir.all_decls() {
        let Some(body_id) = decl.body else { continue };
        let body = hir.body(body_id);
        let mut roots = Vec::new();
        for e in body.walk() {
            if let Expr::Template { roots: r, .. } = body.expr(e) {
                roots.extend(r.iter().copied());
            }
        }
        for n in body.walk_markup(&roots) {
            let Node::Element {
                tag,
                attrs,
                children,
                ..
            } = body.node(n)
            else {
                continue;
            };
            if !stylesheet::is_style(tag) {
                continue;
            }
            out.extend(
                attrs
                    .iter()
                    .filter_map(|a| read_by_nothing(hir, decl_id, a)),
            );
            for c in children {
                let Node::Text(css) = body.node(*c) else {
                    continue;
                };
                let start = body.node_span(*c).start;
                let at = |r: &Span| start + r.start..start + r.end;
                let sheet = stylesheet::read(css);
                out.extend(value(hir, decl_id, decl, body, css, &sheet, at));
                for (place, address) in &sheet.addresses {
                    let Some(origin) = crate::origins::another_origin(address) else {
                        continue;
                    };
                    let mut refused = crate::origins::diagnostic(
                        hir,
                        decl_id,
                        &decl.name,
                        decl.kind,
                        at(place),
                        format!(
                            "a `<style>` in `{}` loads from `{origin}`, another origin: a page \
                             loads from its own",
                            decl.name
                        ),
                    );
                    if origin == "data:" {
                        // The policy allows a stylesheet file's `data:` images,
                        // and no font or stylesheet written so (ADR-0466).
                        let read: String = address.split_whitespace().collect();
                        let image = read.to_ascii_lowercase().starts_with("data:image/");
                        let offered = Repair {
                            description: match image {
                                true => {
                                    "or draw it from a stylesheet file the build ships, whose \
                                     `data:` images its pages are allowed"
                                }
                                false => {
                                    "ship it as a file of its own, and write its path here \
                                     (`url(/title.woff2)`)"
                                }
                            }
                            .to_string(),
                            replacement: None,
                        };
                        match image {
                            true => refused.repairs.push(offered),
                            false => refused.repairs = vec![offered],
                        }
                    }
                    out.push(refused);
                }
            }
        }
    }
    out
}

/// **An attribute another framework reads, or HTML once did.** The page would
/// build, and be shown without what it asks for.
fn read_by_nothing(hir: &Hir, decl_id: crate::hir::DeclId, attr: &Attr) -> Option<Diagnostic> {
    let written = match &attr.value {
        AttrValue::Static(text) => text.trim_matches(['"', '\'']).trim().to_ascii_lowercase(),
        AttrValue::Expr(_) | AttrValue::None => String::new(),
    };
    let (message, help) = match attr.name.to_ascii_lowercase().as_str() {
        "lang" if OTHER_LANGUAGES.contains(&written.as_str()) => (
            format!("a `<style>` is CSS, and nothing here reads `{written}`"),
            "take `lang` out and write it as CSS, which nests rules too; or make a CSS file of \
             it, and link that",
        ),
        "type" if !matches!(written.as_str(), "" | "text/css") => (
            format!("a browser applies no `<style>` whose `type` is `{written}`"),
            "take `type` out, and write it as CSS",
        ),
        "scoped" => (
            "`scoped` does nothing: a `<style>`'s rules apply to the whole page".to_string(),
            "take it out, and give what the rules are for a class of its own",
        ),
        "src" | "href" => (
            format!("a `<style>` loads nothing by its `{}`", attr.name),
            "link the file: `<link rel=\"stylesheet\" href=\"/app.css\">`",
        ),
        _ => return None,
    };
    Some(Diagnostic {
        code: codes::CODE_IN_MARKUP.id,
        invariant: codes::CODE_IN_MARKUP.invariant,
        reason: "code_in_markup",
        detector: Detector::DeclarationRule,
        severity: Severity::Error,
        message,
        primary_span: attr.span.clone(),
        related: vec![Related::new(
            hir.decl_span(decl_id),
            format!("`{}` renders this", hir.decl(decl_id).name),
        )],
        explanation: Some(
            "A `<style>`'s text is sent as it is written, and a browser reads it as CSS or \
             not at all. It says nothing of an attribute it does not know."
                .to_string(),
        ),
        repairs: vec![Repair {
            description: help.to_string(),
            replacement: None,
        }],
    })
}

/// What a `<style>` is written in elsewhere, as its `lang` names it.
const OTHER_LANGUAGES: &[&str] = &["less", "postcss", "pcss", "sass", "scss", "styl", "stylus"];

/// **What was written for a value**, once for a stylesheet: at the first
/// place, and each other beside it.
fn value(
    hir: &Hir,
    decl_id: crate::hir::DeclId,
    decl: &Decl,
    body: &Body,
    css: &str,
    sheet: &stylesheet::Sheet,
    at: impl Fn(&Span) -> Span,
) -> Option<Diagnostic> {
    // In a string any text is CSS, `"{x}"` among them, so only a name the
    // program has is taken for one.
    let bound = names(hir, decl, body);
    let quoted = sheet.quoted.iter().filter(|r| {
        stylesheet::names_read(&css[r.start + 1..r.end - 1]).any(|name| bound.contains(name))
    });
    let mut places: Vec<&Span> = sheet.holes.iter().chain(quoted).collect();
    places.sort_by_key(|r| r.start);
    let (first, others) = places.split_first()?;
    let written = shown(&css[(*first).clone()]);
    let hole = sheet.holes.contains(first);
    let mut related: Vec<Related> = others
        .iter()
        .map(|r| Related::new(at(r), "and here"))
        .collect();
    related.push(Related::new(
        hir.decl_span(decl_id),
        format!("`{}` renders this", decl.name),
    ));
    Some(Diagnostic {
        code: codes::CODE_IN_MARKUP.id,
        invariant: codes::CODE_IN_MARKUP.invariant,
        reason: "code_in_markup",
        detector: Detector::DeclarationRule,
        severity: Severity::Error,
        message: match hole {
            true => format!(
                "`{written}` in a `<style>` is no CSS: no value is written into a stylesheet"
            ),
            false => format!(
                "`{written}` in a CSS string is that text, and not the value: no value is \
                 written into a stylesheet"
            ),
        },
        primary_span: at(first),
        related,
        explanation: Some(
            "A `<style>`'s text is CSS as it is written, and its braces are CSS's. A value in \
             it could restyle the page and read out what it shows, and no escaping makes one \
             harmless there, so none can be given to it."
                .to_string(),
        ),
        repairs: [
            "write a rule for each class here, and let the value choose the element's: \
             `class={if dark { \"dark\" } else { \"light\" }}`",
            "or give the element whole declarations as its `style`, `style={css}`, which is \
             escaped as a style; a signal chooses a class, and no `style`",
            "or, where the text is meant, write its `{` as `\\{`, which CSS reads the same",
        ]
        .iter()
        .take(if hole { 2 } else { 3 })
        .map(|said| Repair {
            description: said.to_string(),
            replacement: None,
        })
        .collect(),
    })
}

/// Every name `decl`'s markup can read a value by: what its module declares
/// one with and imports, its parameters, what its body binds, and what its
/// markup's loops and matches do.
fn names<'h>(hir: &'h Hir, decl: &'h Decl, body: &'h Body) -> BTreeSet<&'h str> {
    let mut out: BTreeSet<&str> = decl.params.iter().map(|p| p.name.as_str()).collect();
    for (_, d) in hir.all_decls() {
        if matches!(d.kind, DeclKind::Fn | DeclKind::Let | DeclKind::Signal) {
            out.insert(&d.name);
        }
        out.extend(d.imports.iter().map(String::as_str));
    }
    out.extend(body.pats.iter().filter_map(|(_, p, _)| match p {
        Pattern::Bind { name, .. } => Some(name.as_str()),
        _ => None,
    }));
    for (_, node, _) in body.nodes.iter() {
        match node {
            Node::Block {
                each: Some(head), ..
            } => {
                out.insert(&head.binder);
            }
            Node::Branch { arm: Some(arm), .. } => {
                out.extend(arm.bindings.iter().map(String::as_str));
            }
            _ => {}
        }
    }
    out
}

/// `text` on one line, and not the whole of a long one.
fn shown(text: &str) -> String {
    const MOST: usize = 40;
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    match line.char_indices().nth(MOST) {
        Some((cut, _)) => format!("{}\u{2026}}}", &line[..cut]),
        None => line,
    }
}

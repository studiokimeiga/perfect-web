//! **A `<style>` is CSS, as it is written** (ADR-0464).
//!
//! Its text is one text (`pw_syntax::stylesheet`): no hole opens in it, so no
//! value of a program is ever in a stylesheet. Two things are asked of it:
//!
//! - PW5023: it holds nothing written for a value. `<style>{css}</style>` was
//!   refused for the value it wrote; as text it would be sent as it is, and a
//!   browser would drop it and say nothing. Braces that are no CSS are
//!   refused, and so is a name the program has, in braces in a string.
//! - PW5052: what it fetches is this origin's, as what the markup around it
//!   fetches is (ADR-0333): the page's policy would refuse it.

use std::collections::BTreeSet;

use crate::codes;
use crate::diagnostics::{Detector, Diagnostic, Related, Repair, Severity};
use crate::hir::{Body, Decl, Expr, Hir, Node, Pattern, Span};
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
            let Node::Element { tag, children, .. } = body.node(n) else {
                continue;
            };
            if !stylesheet::is_style(tag) {
                continue;
            }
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
                        refused.repairs.push(Repair {
                            description: "or draw it from a stylesheet file the build ships, \
                                          whose `data:` images its pages are allowed"
                                .to_string(),
                            replacement: None,
                        });
                    }
                    out.push(refused);
                }
            }
        }
    }
    out
}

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
    let bound = names(decl, body);
    let quoted = sheet.quoted.iter().filter(|r| {
        let path = css[r.start + 1..r.end - 1].trim();
        bound.contains(path.split('.').next().unwrap_or(path))
    });
    let mut places: Vec<&Span> = sheet.holes.iter().chain(quoted).collect();
    places.sort_by_key(|r| r.start);
    let (first, others) = places.split_first()?;
    let written = shown(&css[(*first).clone()]);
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
        message: match sheet.holes.contains(first) {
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
        repairs: vec![
            Repair {
                description: "write a rule for each class here, and let the value choose the \
                              element's: `class={if dark { \"dark\" } else { \"light\" }}`"
                    .to_string(),
                replacement: None,
            },
            Repair {
                description: "or give the element whole declarations as its `style`, \
                              `style={css}`, which is escaped as a style; a signal chooses a \
                              class, and no `style`"
                    .to_string(),
                replacement: None,
            },
        ],
    })
}

/// Every name `decl` binds: its parameters, what its body does, and what its
/// markup's loops and matches do.
fn names<'h>(decl: &'h Decl, body: &'h Body) -> BTreeSet<&'h str> {
    let mut out: BTreeSet<&str> = decl.params.iter().map(|p| p.name.as_str()).collect();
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

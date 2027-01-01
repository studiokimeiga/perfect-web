//! What a file declares, for an editor's outline (ADR-0459).

use std::collections::BTreeSet;

use pw_core::hir::{Decl, DeclId, DeclKind, Hir, Param};
use serde_json::{Value, json};

use super::text::range;

/// Each declaration the program wrote, with those in it, a record's fields and
/// a type's cases. Of a text that does not parse, what can still be read: an
/// outline that went at each half-typed word would be no use.
pub fn of(text: &str) -> Vec<Value> {
    let hir = pw_core::lower::lower_file(text, &pw_syntax::parse_tree(text).green);
    let nested: BTreeSet<DeclId> = hir
        .all_decls()
        .flat_map(|(_, decl)| decl.children.iter().copied())
        .collect();
    hir.all_decls()
        .filter(|(id, _)| !nested.contains(id))
        .filter_map(|(id, decl)| symbol(text, &hir, id, decl))
        .collect()
}

/// Did the compiler write this declaration, for a table or an upload?
pub fn is_generated(hir: &Hir, id: DeclId) -> bool {
    hir.generated.contains_key(&id) || hir.generated_uploads.contains_key(&id)
}

/// What the protocol calls each kind: the number, and the word an outline
/// shows beside the name.
fn kind(decl: &Decl) -> Option<(u8, &'static str)> {
    const FUNCTION: u8 = 12;
    const CLASS: u8 = 5;
    const STRUCT: u8 = 23;
    Some(match decl.kind {
        DeclKind::Fn => (FUNCTION, "fn"),
        DeclKind::Query => (FUNCTION, "query"),
        DeclKind::Command => (FUNCTION, "command"),
        DeclKind::Subscription => (FUNCTION, "subscription"),
        DeclKind::Resource => (FUNCTION, "resource"),
        DeclKind::Materialize => (FUNCTION, "materialize"),
        DeclKind::Task => (FUNCTION, "task"),
        DeclKind::Test => (FUNCTION, "test"),
        DeclKind::Predicate => (FUNCTION, "predicate"),
        DeclKind::View => (CLASS, "view"),
        DeclKind::Component => (CLASS, "component"),
        DeclKind::Page => (CLASS, "page"),
        DeclKind::Layout => (CLASS, "layout"),
        DeclKind::Type if decl.variants.is_some() => (10, "type"),
        DeclKind::Type => (STRUCT, "type"),
        DeclKind::Opaque => (STRUCT, "opaque type"),
        DeclKind::Table => (STRUCT, "table"),
        DeclKind::Source => (STRUCT, "source"),
        DeclKind::Upload => (STRUCT, "upload"),
        DeclKind::Event => (24, "event"),
        DeclKind::Effect => (11, "effect"),
        DeclKind::Let => (13, "let"),
        DeclKind::Signal => (13, "signal"),
        DeclKind::Import | DeclKind::Prelude | DeclKind::Other => return None,
    })
}

/// The word a declaration of this kind begins with.
pub fn word(decl: &Decl) -> Option<&'static str> {
    kind(decl).map(|(_, word)| word)
}

fn symbol(text: &str, hir: &Hir, id: DeclId, decl: &Decl) -> Option<Value> {
    if decl.name.is_empty() || is_generated(hir, id) {
        return None;
    }
    let (kind, word) = kind(decl)?;
    let part = |name: &str, kind: u8, span: &pw_core::hir::Span| {
        let at = range(text, span);
        json!({ "name": name, "kind": kind, "range": at, "selectionRange": at })
    };
    let fields = decl.fields.iter().flatten();
    let fields = fields.map(|Param { name, span, .. }| part(name, 8, span));
    let cases = decl.variants.iter().flatten();
    let cases = cases.map(|case| part(&case.name, 22, &case.span));
    let own = decl.children.iter();
    let own = own.filter_map(|child| symbol(text, hir, *child, hir.decl(*child)));
    let children: Vec<Value> = fields.chain(cases).chain(own).collect();
    Some(json!({
        "name": decl.name,
        "detail": word,
        "kind": kind,
        "range": range(text, &hir.decl_span(id)),
        "selectionRange": range(text, &decl.name_span),
        "children": children,
    }))
}

//! **What a habit is written as, where a check refuses it** (ADR-0463).
//!
//! `pw_syntax::habits` holds the table, and gives the parser's errors theirs.
//! This gives a check's: it reads the diagnostics once every check has
//! written its own, and changes the repair of one whose program wrote a habit
//! there. No code, message or place changes.
//!
//! **What a refusal is about is read from its `reason` and its message**, since
//! a diagnostic holds nothing else of it. A message reworded no longer matches,
//! and its habit is then told what it was before: `pw-core/tests/habits.rs`
//! fails for each that is read here.

use std::collections::BTreeSet;

use pw_syntax::habits::{Place, attribute, name, of};

use crate::diagnostics::{Diagnostic, Repair};
use crate::hir::{Body, Decl, DeclKind, Expr, Hir, Node};

/// `found`, the diagnostics of the file `src`, each given its habit's help.
/// `hir` is that file's, and `hirs` the whole program's.
pub(crate) fn advise(found: &mut [Diagnostic], hirs: &[&Hir], hir: &Hir, src: &str) {
    let ends: Vec<usize> = src.match_indices('\n').map(|(at, _)| at).collect();
    let line = |d: &Diagnostic| ends.partition_point(|&end| end < d.primary_span.start);
    // `"a " + ratio`: a `Float` or a list has no text form in a string either,
    // and is refused on the right.
    let textless = |d: &&Diagnostic| {
        d.reason == SIDES
            && quoted(d, 1) == Some("String")
            && !matches!(quoted(d, 2), Some("Int" | "Bool"))
    };
    let textless: BTreeSet<usize> = found.iter().filter(textless).map(line).collect();
    for d in found {
        let help =
            help(d, hirs, hir, src).filter(|_| d.reason != SIDES || !textless.contains(&line(d)));
        if let Some(help) = help {
            d.repairs = vec![Repair {
                description: help.to_string(),
                replacement: None,
            }];
        }
    }
}

/// The two sides of an operator are of two types.
const SIDES: &str = "operand_type_disagrees_with_operator";

/// **What the backend's refusal says to do.** Each of these is a member
/// function read or called through its value, `names.length` or `name.trim()`,
/// and it has a name to be called by, whoever declares it.
pub(crate) fn refusal(message: &str) -> Option<&'static str> {
    let member = [
        "a local member used as a callable",
        "a field of something that is not a record",
        "through a member function in a text part",
        "`.length` is read from",
    ];
    let read = member.iter().any(|m| message.contains(m));
    of(Place::Value, ".length").filter(|_| read)
}

/// The `n`th name a message quotes: `` `a` has no member `b` ``.
fn quoted(d: &Diagnostic, n: usize) -> Option<&str> {
    d.message.split('`').nth(2 * n + 1)
}

fn help(d: &Diagnostic, hirs: &[&Hir], hir: &Hir, src: &str) -> Option<&'static str> {
    let at = d.primary_span.start;
    let word = |s: &str| {
        s.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .unwrap_or(s.len())
    };
    match d.reason {
        "unresolved_name" | "unresolved_bare_call" | "unresolved_use" => {
            let written = src.get(at..)?;
            let head = &written[..word(written)];
            // The platform has a module `document`, which is not the program's.
            name(written).filter(|_| head == "document" || !declares(hirs, head))
        }
        "written_type_does_not_resolve" => {
            let last = d.message.matches('`').count() / 2;
            let ty = quoted(d, last.checked_sub(1)?)?;
            // `decode.string`, the platform's, is a function, and no type.
            let types =
                |x: &Decl| matches!(x.kind, DeclKind::Type | DeclKind::Opaque) && x.name == ty;
            let own = hirs.iter().any(|h| h.all_decls().any(|(_, x)| types(x)));
            of(Place::Type, ty).filter(|_| !own)
        }
        "member_not_declared_by_type" => {
            let (on, member) = (quoted(d, 0)?.split('<').next()?, quoted(d, 1)?);
            // `e.target` is told by what is read from it: `.checked`, or `.value`
            // of an event that has one. A key's or a press's has none.
            let event = on.strip_prefix("events.").filter(|_| member == "target");
            let (on, member) = match event {
                Some(event) => {
                    let read = src.get(d.primary_span.end..)?.strip_prefix('.')?;
                    let read = &read[..word(read)];
                    let holds = ["InputEvent", "ChangeEvent", "BlurEvent"].contains(&event);
                    ("target", Some(read).filter(|r| holds || *r != "value")?)
                }
                None => (on, member),
            };
            of(Place::Member, &format!("{on}.{member}")).filter(|_| !declares(hirs, member))
        }
        "unknown_event" => of(Place::Event, quoted(d, 0)?.strip_prefix("on:")?),
        "code_in_markup" => {
            let event = quoted(d, 0)?.to_ascii_lowercase();
            of(Place::Event, event.strip_prefix("on")?)
        }
        // Each is read against its element, which has what the help says to
        // write: `for` is a `<label>`'s, and a field a person types in alone
        // is bound to a signal.
        "unknown_attribute" => {
            let tag = quoted(d, 0)?.trim_matches(['<', '>']).to_ascii_lowercase();
            let written = quoted(d, 1)?.to_ascii_lowercase();
            let help = attribute(quoted(d, 1)?)?;
            match written.split('.').next()? {
                "htmlfor" => matches!(tag.as_str(), "label" | "output").then_some(help),
                "defaultchecked" => (tag == "input").then_some(help),
                "defaultvalue" => match tag.as_str() {
                    "input" | "textarea" => Some(help),
                    // As PW5036 answers a `value` on one.
                    "select" => Some("mark the chosen `<option>` with `selected={..}`"),
                    _ => None,
                },
                "v-model" | "x-model" => {
                    let picked = ["checkbox", "radio"].contains(&&*type_of(hir, at)?);
                    match tag.as_str() {
                        "textarea" => Some(help),
                        "input" if !picked => Some(help),
                        // What is chosen and not typed is a handler's to read.
                        "input" | "select" => of(Place::Event, "change"),
                        _ => None,
                    }
                }
                _ => Some(help),
            }
        }
        // Text on either side is text joined, `"Hello " + count`, and both of its
        // errors say so. `count + name` is left alone: which of the two is wrong
        // is not known. A string in an attribute or a prop holds no signal's
        // value, so there `"Hello {name}"` is refused too.
        SIDES => {
            let sides = [quoted(d, 0)?, quoted(d, 1)?, quoted(d, 2)?];
            let from = d.related.iter().map(|r| r.span.start).min().unwrap_or(at);
            let attribute = src.get(..from.min(at))?.trim_end().ends_with("={");
            let joined = match sides {
                ["+", "Int or Float", "String"] | ["+", "String", "Int" | "Bool"] => true,
                ["+", "Int", "String"] => src.get(at..)?.starts_with('"'),
                _ => false,
            };
            of(Place::Value, "\"\" +").filter(|_| joined && !attribute)
        }
        // A list between tags, and not an attribute's or a string's.
        "template_value_has_no_text_form" => of(Place::Value, "{list}").filter(|_| {
            quoted(d, 0) == Some("{..}") && quoted(d, 1).is_some_and(|t| t.starts_with("List<"))
        }),
        "malformed_template_block" => {
            of(Place::Shape, "/*").filter(|_| quoted(d, 0).is_some_and(|b| b.starts_with("{/*")))
        }
        _ => None,
    }
}

/// The `type` of the element of `hir` that is given an attribute at `at`, in
/// lower case, and empty where it has none.
fn type_of(hir: &Hir, at: usize) -> Option<String> {
    let given = |body: &Body| {
        let templates = body.exprs().filter_map(|(_, e, _)| match e {
            Expr::Template { roots, .. } => Some(roots),
            _ => None,
        });
        let mut nodes = templates.flat_map(|roots| body.walk_markup(roots));
        nodes.find_map(|n| match body.node(n) {
            Node::Element { attrs, .. } if attrs.iter().any(|a| a.span.start == at) => {
                let own = attrs.iter().find(|a| a.name.eq_ignore_ascii_case("type"));
                let own = own.and_then(|a| a.value.text()).unwrap_or_default();
                Some(own.to_ascii_lowercase())
            }
            _ => None,
        })
    };
    hir.all_decls().find_map(|(_, d)| given(hir.body(d.body?)))
}

/// **Does the program declare `name`**, as a module or in one, in this file or
/// another? `fetch` that it declares is a name to import, and its help says so.
fn declares(hirs: &[&Hir], name: &str) -> bool {
    hirs.iter().any(|hir| {
        let module = |m: &str| m.rsplit('.').next() == Some(name);
        hir.modules.iter().any(|(_, m, _)| module(&m.name))
            || hir
                .all_decls()
                .any(|(_, d)| d.kind != DeclKind::Import && d.name == name)
    })
}

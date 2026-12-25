//! **A program's routes are its own** (ADR-0396): no page's route and no
//! upload's path is one the platform's host answers itself (PW7001).
//!
//! The host answers its own routes before any page's: its runtime's
//! subscription and reads, its build's modules, its commands, its health
//! and metrics, the relying party's sign-in. A page declared at
//! one of them would never be served, or worse, an upload at `/stream`
//! would take the subscription from every page; and a production host,
//! which serves only the program's routes and the platform's own, would
//! refuse a page under a development server's test controls (`/bench/…`)
//! that a development server had served. So `pw check` refuses each.

use crate::codes;
use crate::diagnostics::{Detector, Diagnostic, Related, Repair, Severity};
use crate::hir::{DeclKind, Hir};

/// **The paths the platform's host answers itself**: each alone, or, where it
/// ends with `/`, every path under it. `/stream` is the host's, and
/// `/stream/{id}` a program's. The host reads this list, and a test there
/// holds every route it answers itself to it. A development server's own
/// routes elsewhere (`/menu`, `/menu-entry`, `/page/…`) yield to a page a
/// program declares there, and are not among them: `/menu` is a restaurant's.
pub const RESERVED: &[&str] = &[
    "/_pw/",
    "/bench/",
    "/bundle/",
    "/command/",
    "/computed/",
    "/dev-idp/",
    "/handler/",
    "/metrics",
    "/payments/webhook",
    "/pw-handlers",
    "/pw-read",
    "/pw-render.wasm",
    "/pw-resume.wasm",
    "/pw-runtime-device.mjs",
    "/pw-runtime.mjs",
    "/sign-in",
    "/sign-in/callback",
    "/sign-out",
    "/sign-up",
    "/speculation/",
    "/StorePage.html",
    "/stream",
];

/// **The reserved path that has `path`**, where one does: its query part
/// aside (`/stream{?doc}` is `/stream`).
pub fn reserved_by(path: &str) -> Option<&'static str> {
    let path = crate::routes::route_parts(path).0;
    let has = |r: &&str| path == *r || (r.ends_with('/') && path.starts_with(r));
    RESERVED.iter().copied().find(has)
}

/// **The reserved path an upload at `path` would take**, where there is one:
/// it answers at `path` and at every path under it.
fn taken_by(path: &str) -> Option<&'static str> {
    let under = format!("{}/", path.trim_end_matches('/'));
    let takes = |r: &&str| r.starts_with(&under);
    reserved_by(path).or_else(|| RESERVED.iter().copied().find(takes))
}

/// **What `hir` declares at a reserved path** (PW7001): each page's route
/// and each upload's route and the path it serves at.
pub fn check(hir: &Hir) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    for (id, decl) in hir.all_decls() {
        let at = hir.decl_span(id);
        let declared: Vec<(&str, String, crate::hir::Span)> = match decl.kind {
            DeclKind::Page => crate::routes::declared_route(hir, decl)
                .map(|route| ("route", route, at.clone()))
                .into_iter()
                .collect(),
            DeclKind::Upload => ["route", "serves"]
                .into_iter()
                .filter_map(|head| {
                    let p = decl.policy(head)?;
                    Some((
                        head,
                        p.value.trim().trim_matches('"').to_string(),
                        p.span.clone(),
                    ))
                })
                .collect(),
            _ => Vec::new(),
        };
        for (head, path, span) in declared {
            let reserved = match decl.kind {
                DeclKind::Upload => taken_by(&path),
                _ => reserved_by(&path),
            };
            let Some(reserved) = reserved else {
                continue;
            };
            let code = codes::ROUTE_RESERVED;
            out.push(Diagnostic {
                code: code.id,
                invariant: code.invariant,
                reason: "route_reserved",
                detector: Detector::DeclarationRule,
                severity: Severity::Error,
                message: format!(
                    "`{}` is declared at `{head} \"{path}\"`, and the platform's host answers \
                     `{reserved}` itself",
                    decl.name
                ),
                primary_span: span,
                related: if decl.kind == DeclKind::Upload {
                    vec![Related::new(
                        at.clone(),
                        format!("the upload `{}`", decl.name),
                    )]
                } else {
                    Vec::new()
                },
                explanation: Some(
                    "The host answers its own routes before any page's or upload's: its \
                     runtime's subscription and reads, its build's modules, its commands, its \
                     health and metrics, the relying party's sign-in, and a \
                     development server's test controls. A program declared there would \
                     never be served, or would take a route every page needs, and a \
                     production host serves only the program's routes and the platform's \
                     own."
                        .to_string(),
                ),
                repairs: vec![Repair {
                    description: format!("declare `{}` at another path", decl.name),
                    replacement: None,
                }],
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// **A path is reserved where the host answers it**, its query part
    /// aside; one that only begins with the same letters is the program's,
    /// and so is one under a route the host answers alone.
    #[test]
    fn a_path_is_reserved_where_the_host_answers_it() {
        for (path, by) in [
            ("/_pw/health", "/_pw/"),
            ("/bench/clock", "/bench/"),
            ("/command/attach", "/command/"),
            ("/stream", "/stream"),
            ("/stream{?doc}", "/stream"),
            ("/sign-in/callback", "/sign-in/callback"),
            ("/pw-runtime.mjs", "/pw-runtime.mjs"),
            ("/dev-idp/authorize", "/dev-idp/"),
            ("/handler/{id}", "/handler/"),
            ("/payments/webhook", "/payments/webhook"),
        ] {
            assert_eq!(reserved_by(path), Some(by), "{path}");
        }
        for path in [
            "/",
            "/benchmark",
            "/commands",
            "/menu",
            "/page/{slug}",
            "/menus/{name}",
            "/streams",
            "/stream/{id}",
            "/payments",
            "/payments/history",
            "/bench",
            "/sign-in/help",
            "/stores/{id}",
            "/uploads/post-image",
            "/images",
            "/_pwx",
            "/word/{word}",
            "/search{?q}",
        ] {
            assert_eq!(reserved_by(path), None, "{path}");
        }
    }
}

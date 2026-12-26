//! **What a finding looks like, printed**: the report `pw check` writes, in
//! one place, so whatever shows a finding says it in the same words. Until
//! 2026-12-25 it was the command's own, and the site's compiler, which runs
//! in a browser (`compiler/pw-playground`), would have needed a second.

use crate::diagnostics::{Diagnostic, Severity};
use annotate_snippets::{AnnotationKind, Group, Level, Renderer, Snippet};

/// Each syntax error of the file `path`, whose text is `source`.
pub fn render(source: &str, path: &str, errors: &[pw_syntax::SyntaxError], styled: bool) -> String {
    let renderer = if styled {
        Renderer::styled()
    } else {
        Renderer::plain()
    };
    let mut out = String::new();
    for e in errors {
        let snippet = Snippet::source(source).path(path).line_start(1).annotation(
            AnnotationKind::Primary
                .span(e.span.clone())
                .label(&e.message),
        );
        let mut group = Level::ERROR
            .primary_title(format!("[{}] {}", e.code, e.message))
            .element(snippet);
        if let Some(h) = &e.help {
            group = group.element(Level::HELP.message(h.as_str()));
        }
        out.push_str(&renderer.render(&[group]));
        out.push('\n');
    }
    out
}

/// **Is `span` a range of `source` a renderer can read?** Within it, at
/// character boundaries. A span that is not is a checker's defect, rendered
/// as a note rather than allowed to stop `pw check` (ADR-0321): until
/// 2026-10-12 one past a file's end did, as an internal error.
fn readable(source: &str, span: &std::ops::Range<usize>) -> bool {
    span.start <= span.end
        && span.end <= source.len()
        && source.is_char_boundary(span.start)
        && source.is_char_boundary(span.end)
}

/// `found`, each diagnostic of the file `path`, whose text is `source`.
/// `files` is every file checked, by the name it is shown by, so a related
/// note in another file is shown in that file (ADR-0321).
pub fn render_findings(
    source: &str,
    path: &str,
    found: &[Diagnostic],
    files: &[(String, String)],
    styled: bool,
) -> String {
    let renderer = if styled {
        Renderer::styled()
    } else {
        Renderer::plain()
    };
    let mut out = String::new();
    for f in found {
        let level = if f.severity == Severity::Error {
            Level::ERROR
        } else {
            Level::WARNING
        };
        let mut snippet = Snippet::source(source).path(path).line_start(1);
        // Whether the file's own snippet marks anything: one that marks
        // nothing is not shown.
        let mut marked = false;
        let mut unread = Vec::new();
        if readable(source, &f.primary_span) {
            marked = true;
            snippet = snippet.annotation(
                AnnotationKind::Primary
                    .span(f.primary_span.clone())
                    .label(&f.message),
            );
        } else {
            unread.push(format!(
                "{path}, bytes {}..{}: {}",
                f.primary_span.start, f.primary_span.end, f.message
            ));
        }
        // Charter §16.3: name where the conflicting property originated, not
        // only where the rule fired. A note in another file is shown in it.
        let mut elsewhere = Vec::new();
        for r in &f.related {
            match &r.file {
                None if readable(source, &r.span) => {
                    marked = true;
                    snippet = snippet
                        .annotation(AnnotationKind::Context.span(r.span.clone()).label(&r.label));
                }
                None => unread.push(format!(
                    "{path}, bytes {}..{}: {}",
                    r.span.start, r.span.end, r.label
                )),
                Some(other) => match files.iter().find(|(name, _)| name == other) {
                    Some((name, text)) if readable(text, &r.span) => elsewhere.push(
                        Snippet::source(text.as_str())
                            .path(name.as_str())
                            .line_start(1)
                            .annotation(
                                AnnotationKind::Context.span(r.span.clone()).label(&r.label),
                            ),
                    ),
                    _ => unread.push(format!(
                        "{other}, bytes {}..{}: {}",
                        r.span.start, r.span.end, r.label
                    )),
                },
            }
        }
        let mut group =
            Group::with_title(level.primary_title(format!("[{}] {}", f.code, f.message)));
        if marked {
            group = group.element(snippet);
        }
        for other in elsewhere {
            group = group.element(other);
        }
        for note in &unread {
            group = group.element(Level::NOTE.message(note.as_str()));
        }
        if let Some(n) = &f.explanation {
            group = group.element(Level::NOTE.message(n.as_str()));
        }
        for r in &f.repairs {
            group = group.element(Level::HELP.message(r.description.as_str()));
        }
        out.push_str(&renderer.render(&[group]));
        out.push('\n');
    }
    out
}

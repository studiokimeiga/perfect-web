//! **The compiler, in a browser** (ADR-0448, the site teaches by running the
//! compiler): one program in, what `pw check` says of it out, and the page
//! as a server first sends it.
//!
//! The site's build runs this module to write each lesson's refusal and
//! page, and a reader's browser runs the same one when they edit a program.
//! It is `pw-core` and `pw-render`, not a copy of either: the findings are
//! printed by [`pw_core::report`], which prints `pw check`'s, and a test
//! holds the two to the same bytes.
//!
//! It reads nothing but its arguments and reaches nothing: a pure function
//! of a program's text.

use serde::Serialize;
use serde_json::Value as Json;

include!(concat!(env!("OUT_DIR"), "/packages.rs"));

/// What the compiler says of a program.
#[derive(Debug, Serialize)]
pub struct Answer {
    /// Whether it holds: `pw check` reports no error.
    pub ok: bool,
    /// The findings, as `pw check --plain` prints them, less its count.
    pub printed: String,
    pub findings: Vec<Finding>,
    /// The first page's document, where the program holds and what the page
    /// shows was given.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page: Option<Page>,
}

/// One finding. Every place is a range of UTF-16 units, as a browser counts
/// a string.
#[derive(Debug, Serialize)]
pub struct Finding {
    pub code: String,
    pub error: bool,
    pub message: String,
    pub start: usize,
    pub end: usize,
    /// Where else it points, in this program.
    pub related: Vec<Place>,
    pub why: Option<String>,
    pub help: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct Place {
    pub start: usize,
    pub end: usize,
    pub label: String,
}

/// A page as a server first sends it: its title and its markup, without the
/// comments that mark its parts.
#[derive(Debug, Serialize)]
pub struct Page {
    pub path: String,
    pub html: String,
}

/// `offset`, a byte of `source`, in UTF-16 units. One past the end, or
/// inside a character, is the nearest place before it.
fn units(source: &str, offset: usize) -> usize {
    let mut at = offset.min(source.len());
    while !source.is_char_boundary(at) {
        at -= 1;
    }
    source[..at].encode_utf16().count()
}

/// The name `pw check` is given a program under: its module's last segment,
/// as the guide's examples are named (`compiler/pw-cli/tests/guide.rs`).
pub fn file_name(source: &str) -> String {
    let module = source
        .lines()
        .find_map(|l| l.trim().strip_prefix("module "))
        .and_then(|m| m.split_whitespace().next())
        .and_then(|m| m.rsplit('.').next())
        .filter(|m| m.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
        .unwrap_or("app");
    format!("{module}.pw")
}

/// **Check `source`**, one whole program, with the standard packages. With
/// `shown`, the values its first page shows by name, that page is rendered.
pub fn check(source: &str, shown: Option<&Json>) -> Answer {
    let name = file_name(source);
    let parsed = pw_syntax::parse_tree(source);
    if !parsed.errors.is_empty() {
        return Answer {
            ok: false,
            printed: pw_core::report::render(source, &name, &parsed.errors, false),
            findings: parsed
                .errors
                .iter()
                .map(|e| Finding {
                    code: e.code.to_string(),
                    error: true,
                    message: e.message.clone(),
                    start: units(source, e.span.start),
                    end: units(source, e.span.end),
                    related: Vec::new(),
                    why: None,
                    help: e.help.clone().into_iter().collect(),
                })
                .collect(),
            page: None,
        };
    }
    let mut files: Vec<(String, String)> = PACKAGES
        .iter()
        .map(|(name, text)| (name.to_string(), text.to_string()))
        .collect();
    files.push((name.clone(), source.to_string()));
    let mut validation = pw_core::program::validate_sources(&files);
    let mut found = validation
        .diagnostics
        .iter_mut()
        .find(|(file, _)| *file == name)
        .map(|(_, found)| std::mem::take(found))
        .unwrap_or_default();
    found.sort_by_key(|d| d.primary_span.start);
    let findings: Vec<Finding> = found
        .iter()
        .map(|d| Finding {
            code: d.code.to_string(),
            error: d.is_error(),
            message: d.message.clone(),
            start: units(source, d.primary_span.start),
            end: units(source, d.primary_span.end),
            related: d
                .related
                .iter()
                .filter(|r| r.file.is_none())
                .map(|r| Place {
                    start: units(source, r.span.start),
                    end: units(source, r.span.end),
                    label: r.label.clone(),
                })
                .collect(),
            why: d.explanation.clone(),
            help: d.repairs.iter().map(|r| r.description.clone()).collect(),
        })
        .collect();
    let printed = pw_core::report::render_findings(source, &name, &found, &files, false);
    let ok = !findings.iter().any(|f| f.error);
    let page = shown
        .filter(|_| ok)
        .and_then(|shown| first_page(validation.into_build().ok()?, shown));
    Answer {
        ok,
        printed,
        findings,
        page,
    }
}

/// The page `shown` names by `"page"`, or the program's first, rendered with
/// its signals' first values and the values `shown` gives. None where it
/// reads a value neither gives, which only a server has.
fn first_page(build: pw_core::build::Build, shown: &Json) -> Option<Page> {
    let named = shown.get("page").and_then(Json::as_str);
    let planned = build.pages.iter().find(|p| match named {
        Some(name) => p.page.ends_with(&format!(".{name}~ui")),
        None => true,
    })?;
    let plan = planned.plan.as_ref().ok()?;
    let templates: Vec<pw_render::Template> = build
        .templates
        .iter()
        .map(|t| serde_json::from_value(serde_json::to_value(t).ok()?).ok())
        .collect::<Option<_>>()?;
    let page = templates.iter().find(|t| t.path == planned.page)?;
    let mut env = pw_render::Env::new();
    for s in &plan.signals {
        env = env.set(&s.name, pw_render::Value::from_wire(&s.initial).ok()?);
    }
    for (name, value) in shown.as_object()? {
        env = env.set(name, pw_render::Value::from_wire(value).ok()?);
    }
    let html = pw_render::render(page, &env, &templates).ok()?;
    Some(Page {
        path: planned.page.clone(),
        html: without_comments(&html),
    })
}

/// `html` without its comments, which mark where a page's parts begin and
/// end for the runtime, and which a renderer writes nowhere else.
fn without_comments(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(at) = rest.find("<!--") {
        out.push_str(&rest[..at]);
        rest = match rest[at..].find("-->") {
            Some(end) => &rest[at + end + 3..],
            None => "",
        };
    }
    out.push_str(rest);
    out
}

/// What the module exports: `pw_alloc` gives room for the arguments,
/// `pw_check` reads the program and the values its page shows (each UTF-8,
/// the second empty for none), and answers the address and length of an
/// [`Answer`] in JSON, which `pw_free` takes back.
#[cfg(target_family = "wasm")]
mod abi {
    fn taken(at: *mut u8, len: usize) -> String {
        // SAFETY: `at` is what `pw_alloc(len)` returned, given back once.
        let bytes = unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(at, len)) };
        String::from_utf8_lossy(&bytes).into_owned()
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn pw_alloc(len: usize) -> *mut u8 {
        Box::into_raw(vec![0u8; len].into_boxed_slice()).cast()
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn pw_free(at: *mut u8, len: usize) {
        drop(taken(at, len));
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn pw_check(
        source: *mut u8,
        source_len: usize,
        shown: *mut u8,
        shown_len: usize,
    ) -> u64 {
        let source = taken(source, source_len);
        let shown = serde_json::from_str(&taken(shown, shown_len)).ok();
        let answer = serde_json::to_vec(&super::check(&source, shown.as_ref()))
            .unwrap_or_default()
            .into_boxed_slice();
        let len = answer.len() as u64;
        ((Box::into_raw(answer).cast::<u8>() as u64) << 32) | len
    }
}

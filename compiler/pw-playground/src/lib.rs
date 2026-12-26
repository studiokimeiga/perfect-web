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
//! It reads nothing but its arguments: an answer is a function of a
//! program's text. It asks one thing of what runs it, which is to run what
//! the program's page works out ([`page`]), since a WebAssembly module
//! cannot run another.

mod page;

use serde::Serialize;
use serde_json::Value as Json;

pub use page::{Call, Kind, Page, Run};

include!(concat!(env!("OUT_DIR"), "/packages.rs"));

/// What the compiler says of a program.
#[derive(Debug, Serialize)]
pub struct Answer {
    /// Whether it holds: `pw check` reports no error.
    pub ok: bool,
    /// The findings, as `pw check --plain` prints them, less its count.
    pub printed: String,
    pub findings: Vec<Finding>,
    /// The first page's document, where the program holds and it could be
    /// drawn.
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
/// `given`, what only a server has of its first page, by name, that page is
/// drawn, and what it works out is run by `run`.
pub fn check(source: &str, given: Option<&Json>, run: Run) -> Answer {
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
    let page = given
        .filter(|_| ok)
        .and_then(|given| page::first_page(&validation.into_build().ok()?, given, run));
    Answer {
        ok,
        printed,
        findings,
        page,
    }
}

/// What the module exports: `pw_alloc` gives room for the arguments,
/// `pw_check` reads the program and what its page is given (each UTF-8, the
/// second empty for none), and answers the address and length of an
/// [`Answer`] in JSON, which `pw_free` takes back. And what it imports:
/// `run`, given a [`Call`]'s module and the rest of it in JSON, which answers
/// the address and length of a value in JSON, in room `pw_alloc` gave, or 0.
#[cfg(target_family = "wasm")]
mod abi {
    use super::{Call, Json};

    #[link(wasm_import_module = "host")]
    unsafe extern "C" {
        fn run(module: *const u8, module_len: usize, call: *const u8, call_len: usize) -> u64;
    }

    fn taken(at: *mut u8, len: usize) -> String {
        // SAFETY: `at` is what `pw_alloc(len)` returned, given back once.
        let bytes = unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(at, len)) };
        String::from_utf8_lossy(&bytes).into_owned()
    }

    fn run_by_host(call: &Call) -> Option<Json> {
        let said = serde_json::to_vec(call).ok()?;
        // SAFETY: the host reads both ranges and keeps neither.
        let answer = unsafe {
            run(
                call.module.as_ptr(),
                call.module.len(),
                said.as_ptr(),
                said.len(),
            )
        };
        if answer == 0 {
            return None;
        }
        let (at, len) = ((answer >> 32) as usize, answer as u32 as usize);
        serde_json::from_str(&taken(at as *mut u8, len)).ok()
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
        given: *mut u8,
        given_len: usize,
    ) -> u64 {
        let source = taken(source, source_len);
        let given = serde_json::from_str(&taken(given, given_len)).ok();
        let answer = serde_json::to_vec(&super::check(&source, given.as_ref(), &run_by_host))
            .unwrap_or_default()
            .into_boxed_slice();
        let len = answer.len() as u64;
        ((Box::into_raw(answer).cast::<u8>() as u64) << 32) | len
    }
}

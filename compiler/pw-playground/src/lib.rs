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

pub mod meter;
mod page;

use std::cell::RefCell;
use std::rc::Rc;

use pw_core::build::Build;
use serde::Serialize;

pub use page::{Call, Kind, Lesson, Page, Run};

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
    /// What it asks for that only a server has, where that is why it could
    /// not: a query's answer, by the name its page or layout gives it, or a
    /// predicate.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub needs: Option<String>,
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
/// `lesson`, what only a server has, its first page is drawn, and what that
/// page works out is run by `run`.
pub fn check(source: &str, lesson: Option<&Lesson>, run: Run) -> Answer {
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
            needs: None,
        };
    }
    let files = with_packages(&name, source);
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
    let drawn = match lesson.filter(|_| ok) {
        Some(lesson) => first_page(source, validation, lesson, run),
        None => Err(None),
    };
    let (page, needs) = match drawn {
        Ok(page) => (Some(page), None),
        Err(needs) => (None, needs),
    };
    Answer {
        ok,
        printed,
        findings,
        page,
        needs,
    }
}

/// The files `pw check` is given: the standard packages, and `source`.
fn with_packages(name: &str, source: &str) -> Vec<(String, String)> {
    PACKAGES
        .iter()
        .chain([&(name, source)])
        .map(|(name, text)| (name.to_string(), text.to_string()))
        .collect()
}

/// `source`'s first page, beside the lesson's own program where they differ.
fn first_page(
    source: &str,
    validation: pw_core::program::Validation,
    lesson: &Lesson,
    run: Run,
) -> Result<Page, Option<String>> {
    let build = validation.into_build().map_err(|_| None)?;
    let own = match lesson.program == source {
        true => None,
        false => Some(own_build(&lesson.program).ok_or(None)?),
    };
    page::first_page(&build, own.as_deref(), lesson, run)
}

thread_local! {
    /// The last lesson's program, and what it builds: a reader changes the
    /// same one many times.
    static OWN: RefCell<Option<(String, Rc<Build>)>> = const { RefCell::new(None) };
}

/// `program`, a lesson's own, built. None where it does not compile.
fn own_build(program: &str) -> Option<Rc<Build>> {
    OWN.with_borrow_mut(|own| {
        if let Some((_, build)) = own.as_ref().filter(|(of, _)| of == program) {
            return Some(build.clone());
        }
        let files = with_packages(&file_name(program), program);
        let built = pw_core::program::validate_sources(&files).into_build();
        let build = Rc::new(built.ok()?);
        *own = Some((program.to_string(), build.clone()));
        Some(build)
    })
}

/// What the module exports: `pw_alloc` gives room for the arguments,
/// `pw_check` reads the program and its [`Lesson`] in JSON (each UTF-8, the
/// second empty for none), and answers the address and length of an
/// [`Answer`] in JSON, which `pw_free` takes back. And what it imports:
/// `run`, given a [`Call`]'s module and the rest of it in JSON, which answers
/// the address and length of a value in JSON, in room `pw_alloc` gave, or 0.
#[cfg(target_family = "wasm")]
mod abi {
    use serde_json::Value as Json;

    use super::Call;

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
        lesson: *mut u8,
        lesson_len: usize,
    ) -> u64 {
        let source = taken(source, source_len);
        let lesson = serde_json::from_str(&taken(lesson, lesson_len)).ok();
        let answer = serde_json::to_vec(&super::check(&source, lesson.as_ref(), &run_by_host))
            .unwrap_or_default()
            .into_boxed_slice();
        let len = answer.len() as u64;
        ((Box::into_raw(answer).cast::<u8>() as u64) << 32) | len
    }
}

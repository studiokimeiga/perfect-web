//! **`pw-test DIR [--only WORDS]`: run an app's own tests** (ADR-0465).
//!
//! `DIR` is what `pw test` wrote: `tests.json`, and each test's component.
//! `pw test` starts this, and answers what it answers:
//!
//! ```text
//! 0  every test ran and passed, and at least one did
//! 1  a test failed, stopped, checked nothing, or could not be run
//! 2  nothing was run: no test, none by those words, or no suite to read
//! ```

mod run;
mod shown;

use std::process::ExitCode;

use pw_core::testing::{Suite, Test};
use run::{Missed, Outcome};

fn main() -> ExitCode {
    let mut dir = None;
    let mut only = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--only" => only = args.next(),
            _ => dir = Some(arg),
        }
    }
    let Some(dir) = dir else {
        eprintln!("usage: pw-test DIR [--only WORDS], as `pw test` starts it");
        return ExitCode::from(2);
    };
    let dir = std::path::Path::new(&dir);
    match Suite::read(dir) {
        Ok(suite) => ExitCode::from(tell(dir, &suite, only.as_deref())),
        Err(e) => {
            eprintln!("pw test: the compiled tests could not be read: {e}");
            ExitCode::from(2)
        }
    }
}

/// Run what `only` picks, tell of each, and answer the process's code.
fn tell(dir: &std::path::Path, suite: &Suite, only: Option<&str>) -> u8 {
    if suite.tests.is_empty() {
        println!("no tests: these files declare none, so nothing was checked");
        println!("write one beside the code it is about: test \"..\" {{ expect .. }}");
        return 2;
    }
    let picked: Vec<&Test> = suite
        .tests
        .iter()
        .filter(|t| only.is_none_or(|words| t.name.contains(words)))
        .collect();
    if picked.is_empty() {
        println!(
            "no test's name has \"{}\" in it, of {}, so nothing was checked",
            on_its_line(only.unwrap_or_default()),
            counted(suite.tests.len(), "test")
        );
        return 2;
    }
    let mut file = "";
    let mut passed = 0usize;
    for test in &picked {
        if test.file != file {
            file = &test.file;
            println!("{}", on_its_line(&near(file)));
        }
        let outcome = run::run(dir, test);
        if matches!(outcome, Outcome::Passed { .. }) {
            passed += 1;
        }
        for line in told(test, &outcome) {
            println!("{}", on_its_line(&line));
        }
    }
    println!();
    let left = match suite.tests.len() - picked.len() {
        0 => String::new(),
        n => format!(" ({} not picked by --only)", counted(n, "test")),
    };
    match picked.len() - passed {
        0 => {
            println!("{} passed{left}", counted(passed, "test"));
            0
        }
        missed => {
            println!(
                "{missed} of {} did not pass{left}",
                counted(picked.len(), "test")
            );
            1
        }
    }
}

/// One test's lines.
fn told(test: &Test, outcome: &Outcome) -> Vec<String> {
    let heading = |word: &str| format!("  {word:<8}{}", test.name);
    let of = |file: &str, line: usize| format!("{}:{line}", near(file));
    let at = |line: usize| of(&test.file, line);
    let misses = |missed: &[Missed]| {
        let mut out = Vec::new();
        for m in missed {
            out.push(format!("            {}  expect {}", at(m.line), m.text));
            match &m.values {
                Some((came, wanted)) => {
                    out.push(format!("              came      {came}"));
                    out.push(format!(
                        "              expected  {}{wanted}",
                        match m.compares.as_deref() {
                            Some("==") | None => String::new(),
                            Some("!=") => "anything but ".to_string(),
                            Some(op) => format!("{op} "),
                        }
                    ));
                }
                None => out.push("              came      false".to_string()),
            }
            if m.reached > 1 {
                out.push(format!(
                    "              {} of the {} times it was reached; the first is shown",
                    m.times, m.reached
                ));
            }
        }
        out
    };
    match outcome {
        Outcome::Passed { unreached } => {
            let mut out = heading("ok");
            out.push_str(&match unreached.as_slice() {
                [] => String::new(),
                [line] => format!(" (line {line}'s `expect` not reached)"),
                many => {
                    let lines: Vec<_> = many.iter().map(usize::to_string).collect();
                    format!(" (lines {}: `expect` not reached)", lines.join(", "))
                }
            });
            vec![out]
        }
        Outcome::Failed(missed) => {
            let mut out = vec![heading("FAILED")];
            out.extend(misses(missed));
            out
        }
        Outcome::Stopped { why, after, missed } => {
            let mut out = vec![heading("STOPPED")];
            out.extend(misses(missed));
            out.push(format!("            {}  {}", at(test.line), stopped(why)));
            out.push(match after {
                // One it missed it did not pass, though it reached it.
                Some(line) if missed.iter().any(|m| m.line == *line) => {
                    format!("              it had reached line {line}'s `expect`")
                }
                Some(line) => format!("              it had passed line {line}'s `expect`"),
                None => "              it had reached no `expect`".to_string(),
            });
            out
        }
        Outcome::CheckedNothing => vec![
            heading("NOTHING"),
            format!(
                "            {}  it ran to its end and reached no `expect`, so it checked nothing",
                at(test.line)
            ),
        ],
        Outcome::NotRun { file, line, why } => vec![
            heading("NOT RUN"),
            format!("            {}  {why}", of(file, *line)),
        ],
    }
}

/// Why it stopped, in a person's words: the engine's cause, and for a test
/// that never ends, that it does not.
fn stopped(why: &str) -> String {
    let Some(cause) = why.strip_prefix("stopped: ") else {
        return format!("the program stopped: {why}");
    };
    match cause.split_once(": ").map_or(cause, |(words, _)| words) {
        "out of fuel" => "it did not end within what an app's host lets one call do; does a \
                          loop or a recursion never finish?"
            .to_string(),
        words => format!("the program stopped: {words}"),
    }
}

/// **One line, whatever is in it**: a test's name, and what it expects, are
/// the program's own text, and a line break or a terminal's code there would
/// print a line this did not say.
fn on_its_line(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            c if c.is_control() => c.escape_default().to_string(),
            c => c.to_string(),
        })
        .collect()
}

/// A path as a person in this directory writes it.
fn near(file: &str) -> String {
    std::env::current_dir()
        .ok()
        .and_then(|here| here.canonicalize().ok())
        .and_then(|here| {
            std::path::Path::new(file)
                .strip_prefix(here)
                .ok()
                .map(|p| p.display().to_string())
        })
        .unwrap_or_else(|| file.to_string())
}

fn counted(n: usize, what: &str) -> String {
    match n {
        1 => format!("1 {what}"),
        n => format!("{n} {what}s"),
    }
}

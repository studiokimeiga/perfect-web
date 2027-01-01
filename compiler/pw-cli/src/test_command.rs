//! **`pw test`: run the tests an app's author wrote** (ADR-0465).
//!
//! It checks the app as `pw check` does, compiles each `test` to a component,
//! writes them to a directory of their own, and starts `pw-test`, the host
//! that runs them. `pw` links no engine, so what it compiles it does not run;
//! and a run that did not happen is told as one, never as a pass.

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use pw_core::report::{render, render_findings};
use pw_core::tables::Schema;

const USAGE: &str = "usage: pw test [--only WORDS] [--plain] <app path>...\n\n  \
     runs each `test \"..\" { expect .. }` of the app: its .pw files, or a directory of them\n  \
     --only WORDS  only the tests whose name has WORDS in it";

/// The host that runs what this compiles, a file beside `pw`.
const RUNNER: &str = "pw-test";

struct Asked<'a> {
    paths: Vec<&'a String>,
    only: Option<&'a String>,
    plain: bool,
}

/// `pw test`, given what follows the command's name.
pub fn run(args: &[String]) -> ExitCode {
    let nothing_ran = |why: String| {
        eprintln!("pw test: {why}");
        ExitCode::from(2)
    };
    let asked = match asked(args) {
        Ok(asked) => asked,
        Err(why) => return nothing_ran(format!("{why}\n{USAGE}")),
    };
    let (sources, released) = match app(&asked.paths) {
        Ok(app) => app,
        Err(why) => return nothing_ran(why),
    };
    if refused(&sources, released.as_ref(), asked.plain) {
        println!("pw test: the program is refused, so no test ran");
        return ExitCode::from(1);
    }
    let suite = match pw_core::testing::compile(&sources) {
        Ok(suite) => suite,
        Err(why) => return nothing_ran(format!("the tests were not compiled: {why}")),
    };
    let dir = match Scratch::new() {
        Ok(dir) => dir,
        Err(why) => return nothing_ran(format!("a directory for the compiled tests: {why}")),
    };
    if let Err(why) = suite.write(&dir.0) {
        return nothing_ran(format!("the compiled tests were not written: {why}"));
    }
    let Some(runner) = runner() else {
        return nothing_ran(format!(
            "no test ran: `{RUNNER}`, the program that runs them, is not beside `pw`; build it \
             with `cargo build -p {RUNNER}`"
        ));
    };
    let mut command = Command::new(&runner);
    command.arg(&dir.0);
    if let Some(words) = asked.only {
        command.arg("--only").arg(words);
    }
    match command.status() {
        Ok(status) => ended(status.code()),
        Err(why) => nothing_ran(format!("no test ran: {}: {why}", runner.display())),
    }
}

/// **What the runner's end says.** It answers 0, 1 or 2 and nothing else, so
/// any other end, a signal among them, is a run that did not finish.
fn ended(code: Option<i32>) -> ExitCode {
    match code {
        Some(code @ 0..=2) => ExitCode::from(code as u8),
        code => {
            eprintln!(
                "pw test: `{RUNNER}` did not finish ({}), so the tests did not pass",
                code.map_or("it was killed".to_string(), |c| format!("it exited {c}"))
            );
            ExitCode::from(1)
        }
    }
}

fn asked(args: &[String]) -> Result<Asked<'_>, String> {
    let mut asked = Asked {
        paths: Vec::new(),
        only: None,
        plain: false,
    };
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--plain" => asked.plain = true,
            "--only" => match args.next() {
                Some(words) if !words.is_empty() => asked.only = Some(words),
                _ => return Err("--only needs words of a test's name".to_string()),
            },
            flag if flag.starts_with("--") => return Err(format!("no option `{flag}`")),
            _ => asked.paths.push(arg),
        }
    }
    Ok(asked)
}

/// The app's sources, each path with what it holds, and the schema released
/// that its project names.
type App = (Vec<(String, String)>, Option<Schema>);

/// **Which files are the app** is asked of the one way `pw` has of finding
/// them, which reads the app's project file (ADR-0459).
fn app(paths: &[&String]) -> Result<App, String> {
    let app = crate::app_sources_of(paths)?;
    let released = app
        .schema_lock
        .as_ref()
        .map(|lock| crate::project::released(lock))
        .transpose()?;
    let sources = app
        .sources
        .into_iter()
        .map(|path| match std::fs::read_to_string(&path) {
            Ok(source) => Ok((path, source)),
            Err(why) => Err(format!("cannot read {path}: {why}")),
        })
        .collect::<Result<_, _>>()?;
    Ok((sources, released))
}

/// **Does the compiler refuse the program?** What it says is printed, as
/// `pw check` prints it: a test of a program that does not build would be of
/// some other program.
fn refused(sources: &[(String, String)], released: Option<&Schema>, plain: bool) -> bool {
    let mut errors = 0usize;
    for (path, source) in sources {
        let parsed = pw_syntax::parse_tree(source);
        if !parsed.ok() {
            print!("{}", render(source, path, &parsed.errors, !plain));
            errors += parsed.errors.len();
        }
    }
    if errors > 0 {
        return true;
    }
    let validation = pw_core::program::validate_for_cli(sources, released);
    for ((path, source), (_, found)) in sources.iter().zip(&validation.diagnostics) {
        if !found.is_empty() {
            print!("{}", render_findings(source, path, found, sources, !plain));
        }
    }
    validation.into_build().is_err()
}

/// `pw-test`, where it is beside this program.
fn runner() -> Option<PathBuf> {
    let beside = std::env::current_exe().ok()?;
    let runner = beside
        .parent()?
        .join(format!("{RUNNER}{}", std::env::consts::EXE_SUFFIX));
    runner.is_file().then_some(runner)
}

/// A directory of this run's own, gone when the run ends.
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> std::io::Result<Scratch> {
        let at = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let dir = std::env::temp_dir().join(format!("pw-test-{}-{at}", std::process::id()));
        // Its own: one already there is somebody else's, and is an error.
        std::fs::create_dir(&dir)?;
        Ok(Scratch(dir))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(Path::new(&self.0));
    }
}

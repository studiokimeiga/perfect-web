//! What is open, which programs those files are, and what the check says of
//! each (ADR-0459).

use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};

use pw_core::diagnostics::Diagnostic;
use pw_core::hir::Hir;
use pw_core::program::CheckSession;
use pw_core::resolve::Workspace;
use pw_core::signatures::Signatures;
use pw_core::tables::Schema;
use pw_syntax::SyntaxError;
use serde_json::{Value, json};

use super::names::{Found, Names};
use super::text::{offset, path_of, range, uri_of};
use super::{format, symbols};
use crate::project::{self, canonical, is_source, passed_by};

/// A file as the editor holds it, which is not how the disk does.
struct Open {
    /// Its one name on disk; none for a buffer that has none.
    path: Option<PathBuf>,
    text: String,
    version: Option<i64>,
}

/// Which program an open file is part of.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Which {
    /// What the project file in this directory names.
    Project(PathBuf),
    /// The `.pw` files of this directory, and not of those under it: nothing
    /// says that they are one program.
    Directory(PathBuf),
    /// One buffer alone, by its URI.
    Alone(String),
}

/// What a check reads: each file by its path, and the schema released.
#[derive(Clone, PartialEq)]
struct Inputs {
    files: Vec<(String, String)>,
    released: Option<Schema>,
}

/// A file's text as it was last read, and the last of its texts that parsed.
struct Read {
    text: String,
    errors: Vec<SyntaxError>,
    parsed: Option<String>,
}

/// The files of each project looked at, read once for all that is open; none
/// for one that cannot be read.
type Projects = BTreeMap<PathBuf, Option<Vec<PathBuf>>>;

/// Each file's findings, by its path.
type Findings = BTreeMap<String, Vec<Value>>;

/// An edit that puts a finding right, as the checker wrote it.
struct Fix {
    found: Value,
    title: String,
    span: Range<usize>,
    text: String,
}

#[derive(Default)]
struct Program {
    session: CheckSession,
    read: BTreeMap<String, Read>,
    checked: Option<Inputs>,
    /// Why the last check stopped, where it did.
    stopped: Option<String>,
    found: Findings,
    /// Each file's findings that have a fix, by its path.
    fixes: BTreeMap<String, Vec<Fix>>,
    /// What the names of the program checked mean, worked out where it is first
    /// asked. It remembers bodies by where they are in memory, so it is dropped
    /// before the session changes one.
    sigs: OnceCell<Signatures>,
}

#[derive(Default)]
pub struct Programs {
    open: BTreeMap<String, Open>,
    programs: BTreeMap<Which, Program>,
    /// The directory of each project a file was opened under, and the sources
    /// its file named when it was last read. One may name files that are not
    /// under it, and no project file above those says so.
    projects: BTreeMap<PathBuf, Vec<PathBuf>>,
    /// Whether the editor reads Markdown over a name.
    pub markdown: bool,
    /// What the editor was last told of each file.
    told: BTreeMap<String, (Option<i64>, Vec<Value>)>,
}

/// The nearest directory above `path` that holds a project file.
fn project_above(path: &Path) -> Option<&Path> {
    path.ancestors()
        .skip(1)
        .find(|dir| dir.join(project::FILE).is_file())
}

/// Is `path` one of what the directory `source` is read for?
fn is_within(path: &Path, source: &Path) -> bool {
    path.strip_prefix(source)
        .is_ok_and(|rest| source.is_dir() && !rest.iter().any(passed_by))
}

/// Is this asked of a program as it is checked, and not of one file's text?
pub fn is_of_a_program(method: &str) -> bool {
    matches!(
        method,
        "textDocument/codeAction" | "textDocument/hover" | "textDocument/definition"
    )
}

/// A finding with each note's file as an editor names it.
fn located(finding: &Value, uri_for: impl Fn(&str) -> String) -> Value {
    let mut finding = finding.clone();
    let related = finding.get_mut("relatedInformation");
    for note in related.and_then(Value::as_array_mut).into_iter().flatten() {
        let uri = note["location"]["uri"].as_str().map(&uri_for);
        note["location"]["uri"] = json!(uri);
    }
    finding
}

/// Whether two ranges of the protocol's touch, as a cursor touches the word it
/// is at the end of.
fn touch(one: &Value, other: &Value) -> bool {
    let place = |at: &Value| (at["line"].as_u64(), at["character"].as_u64());
    place(&one["start"]) <= place(&other["end"]) && place(&other["start"]) <= place(&one["end"])
}

impl Programs {
    pub fn open(&mut self, uri: String, version: Option<i64>, text: String) {
        let path = path_of(&uri).map(canonical);
        self.open.insert(
            uri,
            Open {
                path,
                text,
                version,
            },
        );
    }

    pub fn change(&mut self, uri: &str, version: Option<i64>, text: String) {
        if let Some(open) = self.open.get_mut(uri) {
            open.version = version;
            open.text = text;
        }
    }

    pub fn close(&mut self, uri: &str) {
        self.open.remove(uri);
    }

    /// The open files that `within` takes, each by its path.
    fn open_in(&self, within: impl Fn(&Path) -> bool) -> impl Iterator<Item = &PathBuf> {
        self.open
            .values()
            .filter_map(|open| open.path.as_ref())
            .filter(move |path| is_source(path) && within(path))
    }

    /// The files of the project in `dir`: those its file names, and those open
    /// that are to be saved in a directory it names.
    fn of_project(&self, dir: &Path) -> Result<(Vec<PathBuf>, Option<PathBuf>), String> {
        let project = project::Project::of(dir)?
            .ok_or_else(|| format!("{} holds no project file", dir.display()))?;
        let mut files = project.files()?;
        let sources: Vec<PathBuf> = project.sources.into_iter().map(canonical).collect();
        files.extend(
            self.open_in(|path| sources.iter().any(|source| is_within(path, source)))
                .cloned(),
        );
        Ok((files.into_iter().collect(), project.schema_lock))
    }

    /// Which program an open file is part of: the nearest project's above it,
    /// where that names it; else another's that a file was opened under and
    /// that names it; else one's that cannot be read and last did, or that is
    /// the nearest and never could be; and else its directory's.
    fn which(&self, uri: &str, open: &Open, projects: &mut Projects) -> Option<Which> {
        let Some(path) = &open.path else {
            return Some(Which::Alone(uri.to_string()));
        };
        if path.file_name().is_some_and(|name| name == project::FILE) {
            return None;
        }
        if !is_source(path) {
            return Some(Which::Alone(uri.to_string()));
        }
        self.part_of(path, projects)
    }

    fn part_of(&self, path: &PathBuf, projects: &mut Projects) -> Option<Which> {
        let mut files_of = |dir: &Path| {
            projects
                .entry(dir.to_path_buf())
                .or_insert_with(|| self.of_project(dir).ok().map(|(files, _)| files))
                .as_ref()
                .map(|files| files.contains(path))
        };
        let above = project_above(path);
        if let Some(dir) = above
            && files_of(dir) == Some(true)
        {
            return Some(Which::Project(dir.to_path_buf()));
        }
        // One that can be read says that it names the file; of one that cannot,
        // what it last named is known.
        let mut dirs = self.projects.keys();
        let named = |source: &PathBuf| source == path || is_within(path, source);
        let known = dirs.find(|dir| files_of(dir) == Some(true)).or_else(|| {
            let mut unread = self
                .projects
                .iter()
                .filter(|(dir, _)| files_of(dir).is_none());
            // Nothing is known of what the nearest names, where it never said.
            let never = |dir: &Path, sources: &[PathBuf]| sources.is_empty() && above == Some(dir);
            let last = unread.find(|(dir, sources)| {
                sources.iter().any(named) || never(dir.as_path(), sources.as_slice())
            });
            last.map(|(dir, _)| dir)
        });
        if let Some(dir) = known {
            return Some(Which::Project(dir.clone()));
        }
        path.parent().map(|dir| Which::Directory(dir.to_path_buf()))
    }

    /// Each program with a file open, and the open files of each.
    fn which_are_open(&self) -> BTreeMap<Which, Vec<String>> {
        let mut out: BTreeMap<Which, Vec<String>> = BTreeMap::new();
        let mut projects = Projects::new();
        for (uri, open) in &self.open {
            if let Some(which) = self.which(uri, open, &mut projects) {
                out.entry(which).or_default().push(name_of(uri, open));
            }
        }
        out
    }

    /// The standard packages, then the program's own files, each as the editor
    /// holds it where it is open and as the disk does where it is not.
    fn inputs(&self, which: &Which) -> Result<Inputs, String> {
        let mut lock = None;
        let mut paths = project::package_files()?;
        match which {
            Which::Project(dir) => {
                let (files, schema_lock) = self.of_project(dir)?;
                paths.extend(files);
                lock = schema_lock;
            }
            Which::Directory(dir) => {
                let listed = std::fs::read_dir(dir).into_iter().flatten().flatten();
                let mut files: BTreeSet<PathBuf> = listed
                    .filter(|entry| !passed_by(&entry.file_name()))
                    .map(|entry| canonical(entry.path()))
                    .filter(|path| is_source(path) && path.is_file())
                    .collect();
                files.extend(self.open_in(|path| path.parent() == Some(dir)).cloned());
                paths.extend(files);
            }
            Which::Alone(_) => {}
        }
        let mut seen = BTreeSet::new();
        paths.retain(|path| seen.insert(path.clone()));
        let mut files = Vec::new();
        for path in paths {
            let held = self
                .open
                .values()
                .find(|open| open.path.as_ref() == Some(&path));
            let text = match held {
                Some(open) => open.text.clone(),
                None => std::fs::read_to_string(&path)
                    .map_err(|e| format!("cannot read {}: {e}", path.display()))?,
            };
            files.push((path.display().to_string(), text));
        }
        if let Which::Alone(uri) = which {
            files.extend(self.open.get(uri).map(|o| (uri.clone(), o.text.clone())));
        }
        let released = lock
            .map(|lock| project::released(&lock.display().to_string()))
            .transpose()?;
        Ok(Inputs { files, released })
    }

    /// **Check one program that is open and has changed**; false where none
    /// has. One at a time, so that what was typed meanwhile is read between.
    pub fn check_one(&mut self) -> bool {
        let paths = self.open.values().filter_map(|open| open.path.as_deref());
        let above = paths.filter_map(project_above).map(Path::to_path_buf);
        for dir in above.collect::<Vec<_>>() {
            self.projects.entry(dir).or_default();
        }
        for (dir, sources) in &mut self.projects {
            // One that is wrong says no more what it names, and named it before.
            if let Ok(project) = project::Project::of(dir) {
                let named = project.map(|project| project.sources).unwrap_or_default();
                *sources = named.into_iter().map(canonical).collect();
            }
        }
        let open = self.which_are_open();
        self.programs.retain(|which, _| open.contains_key(which));
        for (which, own) in open {
            let inputs = self.inputs(&which);
            let program = self.programs.entry(which).or_default();
            let ran = match inputs {
                Ok(inputs) if program.checked.as_ref() == Some(&inputs) => false,
                Ok(inputs) => {
                    match guarded(|| program.check(&inputs)) {
                        Ok(found) => {
                            program.found = found;
                            program.stopped = None;
                        }
                        Err(why) => {
                            // Whatever it held may be half changed.
                            *program = Program::default();
                            program.stopped = Some(why);
                        }
                    }
                    program.checked = Some(inputs);
                    true
                }
                Err(why) => {
                    program.checked = None;
                    program.stopped = Some(why);
                    false
                }
            };
            // Said in each open file, in one opened since too: an editor that
            // showed nothing would be read as one that found nothing.
            if let Some(why) = &program.stopped {
                program.found = own
                    .into_iter()
                    .map(|name| (name, vec![not_checked(why)]))
                    .collect();
            }
            if ran {
                return true;
            }
        }
        false
    }

    /// What was asked of an open file, or why there is no answer; `None` for a
    /// question this server does not know. A file that is not open has none.
    pub fn answer(&mut self, method: &str, params: &Value) -> Option<Result<Value, String>> {
        let uri = params["textDocument"]["uri"].as_str().unwrap_or_default();
        let text = self.open.get(uri).map(|open| open.text.as_str());
        Some(match method {
            "textDocument/documentSymbol" => Ok(json!(text.map(symbols::of))),
            "textDocument/formatting" => match text.map(format::edits) {
                Some(edits) => edits.map(|edits| json!(edits)),
                None => Ok(Value::Null),
            },
            "textDocument/codeAction" => Ok(json!(self.fixes(uri, params))),
            "textDocument/hover" => Ok(json!(self.hover(uri, params))),
            "textDocument/definition" => Ok(json!(self.definition(uri, params))),
            _ => return None,
        })
    }

    /// The program an open file is part of, where it was checked with the text
    /// the editor shows; and what the checker calls the file.
    fn checked(&self, uri: &str) -> Option<(&Program, String)> {
        let open = self.open.get(uri)?;
        let which = self.which(uri, open, &mut Projects::new())?;
        let program = self.programs.get(&which)?;
        let name = name_of(uri, open);
        let read = program.read.get(&name)?;
        (read.errors.is_empty() && read.text == open.text).then_some((program, name))
    }

    /// What `of` says of the name at a place in an open file.
    fn of_a_name<T>(
        &self,
        uri: &str,
        params: &Value,
        of: impl FnOnce(&Program, &Names, &Found) -> Option<T>,
    ) -> Option<T> {
        let (program, name) = self.checked(uri)?;
        let units = program.session.units();
        let unit = units.iter().position(|unit| unit.path == name)?;
        let hirs: Vec<&Hir> = units.iter().map(|unit| &unit.hir).collect();
        let sigs = program
            .sigs
            .get_or_init(|| Signatures::build(&Workspace::build(&hirs), &hirs));
        let names = Names {
            units,
            hirs: &hirs,
            sigs,
        };
        let at = offset(&units[unit].src, &params["position"])?;
        of(program, &names, &names.at(unit, at)?)
    }

    fn hover(&self, uri: &str, params: &Value) -> Option<Value> {
        self.of_a_name(uri, params, |_, names, found| {
            let said = names.said(found)?;
            let contents = match self.markdown {
                true => json!({
                    "kind": "markdown",
                    "value": format!("```pleris\n{said}\n```"),
                }),
                false => json!({ "kind": "plaintext", "value": said }),
            };
            let at = range(&names.units[found.unit].src, &found.at);
            Some(json!({ "contents": contents, "range": at }))
        })
    }

    fn definition(&self, uri: &str, params: &Value) -> Option<Value> {
        self.of_a_name(uri, params, |program, names, found| {
            let (unit, span) = names.definition(found);
            let unit = &names.units[unit];
            // A file that is half typed was read as it last parsed: its place is
            // told where the name is still there.
            let text = &program.read.get(&unit.path)?.text;
            (text.get(span.clone())? == &unit.src[span.clone()])
                .then(|| json!({ "uri": self.uri_for(&unit.path), "range": range(text, &span) }))
        })
    }

    /// The fixes of what is found where the editor asks. A repair in words is
    /// in its finding's message, and is no fix.
    fn fixes(&self, uri: &str, params: &Value) -> Vec<Value> {
        let only = params["context"]["only"].as_array();
        let wanted = only.is_none_or(|kinds| kinds.iter().any(|k| *k == "quickfix" || *k == ""));
        let Some((program, name)) = self.checked(uri).filter(|_| wanted) else {
            return Vec::new();
        };
        let text = &program.read[&name].text;
        let fixes = program.fixes.get(&name).into_iter().flatten();
        fixes
            .filter(|fix| touch(&fix.found["range"], &params["range"]))
            .map(|fix| {
                let edit = json!({ "range": range(text, &fix.span), "newText": fix.text });
                json!({
                    "title": fix.title,
                    "kind": "quickfix",
                    "diagnostics": [located(&fix.found, |name| self.uri_for(name))],
                    "edit": { "changes": { uri: [edit] } },
                })
            })
            .collect()
    }

    /// The URI of what the checker calls `name`, as the editor wrote it where
    /// it is open.
    fn uri_for(&self, name: &str) -> String {
        let open = self
            .open
            .iter()
            .find(|(uri, open)| name_of(uri, open) == name);
        open.map_or_else(|| uri_of(Path::new(name)), |(uri, _)| uri.clone())
    }

    /// What the editor is to be told: each file whose findings are others than
    /// it was last told, or of another version. A file is told what each
    /// program that has it says, and what several say, once.
    pub fn news(&mut self) -> Vec<Value> {
        let mut now: BTreeMap<String, (Option<i64>, Vec<Value>)> = BTreeMap::new();
        let mut uris: BTreeMap<String, &String> = BTreeMap::new();
        for (uri, open) in &self.open {
            now.insert(uri.clone(), (open.version, Vec::new()));
            uris.insert(name_of(uri, open), uri);
        }
        let uri_for = |name: &str| match uris.get(name) {
            Some(uri) => (*uri).clone(),
            None => uri_of(Path::new(name)),
        };
        let open = self.which_are_open();
        let mut projects = Projects::new();
        for (which, program) in &self.programs {
            for (name, found) in &program.found {
                // A directory is read whole for a file of no project, and what
                // a project names in it is wrong there or not by the project,
                // for as long as a file of the project is open to have it say so.
                if matches!(which, Which::Directory(_))
                    && let Some(own) = self.part_of(&PathBuf::from(name), &mut projects)
                    && matches!(own, Which::Project(_))
                    && open.contains_key(&own)
                {
                    continue;
                }
                let told = &mut now.entry(uri_for(name)).or_default().1;
                for finding in found {
                    let finding = located(finding, uri_for);
                    if !told.contains(&finding) {
                        told.push(finding);
                    }
                }
            }
        }
        let gone: Vec<String> = self
            .told
            .keys()
            .filter(|uri| !now.contains_key(*uri))
            .cloned()
            .collect();
        let mut news: Vec<Value> = gone
            .iter()
            .filter(|uri| !self.told[*uri].1.is_empty())
            .map(|uri| json!({ "uri": uri, "diagnostics": [] }))
            .collect();
        for (uri, (version, found)) in &now {
            if self.told.get(uri) == Some(&(*version, found.clone())) {
                continue;
            }
            let mut told = json!({ "uri": uri, "diagnostics": found });
            if let Some(version) = version {
                told["version"] = json!(version);
            }
            news.push(told);
        }
        self.told = now;
        news
    }
}

/// What the checker calls an open file: its path, or its URI where it has none.
fn name_of(uri: &str, open: &Open) -> String {
    match &open.path {
        Some(path) if is_source(path) => path.display().to_string(),
        _ => uri.to_string(),
    }
}

/// Run a check, and give what stopped it where the compiler stops: that is a
/// bug in `pw`, and no reason to take the editor's server away.
pub fn guarded<T>(check: impl FnOnce() -> T) -> Result<T, String> {
    catch_unwind(AssertUnwindSafe(check)).map_err(|_| {
        "the compiler stopped on an internal error, which is a bug in `pw` and not in your code"
            .to_string()
    })
}

fn not_checked(why: &str) -> Value {
    json!({
        "range": range("", &(0..0)),
        "severity": 1,
        "source": "pleris",
        "message": format!("this program is not checked: {why}"),
    })
}

/// A finding's words: what it says, then why and what to do, as `pw check`
/// prints them.
fn said(message: &str, why: Option<&String>, help: impl Iterator<Item = String>) -> String {
    let mut out = message.to_string();
    out.extend(why.map(|why| format!("\n\nnote: {why}")));
    out.extend(help.map(|help| format!("\n\nhelp: {help}")));
    out
}

impl Program {
    /// Check `inputs`. A file that does not parse shows its own syntax errors;
    /// the rest of the program is checked beside the last of its texts that
    /// did, so that a word half typed is not told as an error in every file
    /// that imports it.
    fn check(&mut self, inputs: &Inputs) -> Findings {
        // A bug in the compiler, for a test that has none to show. It ends the
        // check as a panic does, and prints nothing.
        if cfg!(test)
            && inputs
                .files
                .iter()
                .any(|(_, text)| text.contains("// stops"))
        {
            std::panic::resume_unwind(Box::new(()));
        }
        let named: BTreeSet<&String> = inputs.files.iter().map(|(path, _)| path).collect();
        self.read.retain(|path, _| named.contains(path));
        let mut files = Vec::new();
        for (path, text) in &inputs.files {
            if self.read.get(path).is_none_or(|read| read.text != *text) {
                let errors = pw_syntax::parse_tree(text).errors;
                let parsed = match errors.is_empty() {
                    true => Some(text.clone()),
                    false => self.read.remove(path).and_then(|read| read.parsed),
                };
                self.read.insert(
                    path.clone(),
                    Read {
                        text: text.clone(),
                        errors,
                        parsed,
                    },
                );
            }
            let parsed = self.read[path].parsed.as_ref();
            files.push((path.clone(), parsed.unwrap_or(text).clone()));
        }
        self.sigs = OnceCell::new();
        let validation = self.session.validate(&files, inputs.released.as_ref());
        let mut out = Findings::new();
        let mut fixes: BTreeMap<String, Vec<Fix>> = BTreeMap::new();
        for (path, mut found) in validation.diagnostics {
            if self.read[&path].errors.is_empty() {
                found.sort_by_key(|d| d.primary_span.start);
                for d in found {
                    let shown = self.shown(&path, &d);
                    for repair in d.repairs {
                        if let Some((span, text)) = repair.replacement {
                            fixes.entry(path.clone()).or_default().push(Fix {
                                found: shown.clone(),
                                title: repair.description,
                                span,
                                text,
                            });
                        }
                    }
                    out.entry(path.clone()).or_default().push(shown);
                }
            }
        }
        self.fixes = fixes;
        for (path, read) in &self.read {
            if !read.errors.is_empty() {
                let errors = read.errors.iter().map(|e| syntax(&read.text, e));
                out.insert(path.clone(), errors.collect());
            }
        }
        out.retain(|_, found| !found.is_empty());
        out
    }

    fn shown(&self, path: &str, d: &Diagnostic) -> Value {
        // A note in a file that does not parse is of a text no longer there.
        let related: Vec<Value> = d
            .related
            .iter()
            .filter_map(|r| {
                let file = r.file.as_deref().unwrap_or(path);
                let read = self.read.get(file).filter(|read| read.errors.is_empty())?;
                Some(json!({
                    "location": { "uri": file, "range": range(&read.text, &r.span) },
                    "message": r.label,
                }))
            })
            .collect();
        json!({
            "range": range(&self.read[path].text, &d.primary_span),
            "severity": if d.is_error() { 1 } else { 2 },
            "code": d.code,
            "source": "pleris",
            "message": said(
                &d.message,
                d.explanation.as_ref(),
                d.repairs.iter().map(|r| r.description.clone()),
            ),
            "relatedInformation": related,
        })
    }
}

fn syntax(text: &str, e: &SyntaxError) -> Value {
    json!({
        "range": range(text, &e.span),
        "severity": 1,
        "code": e.code,
        "source": "pleris",
        "message": said(&e.message, None, e.help.iter().cloned()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each `pw` program of the guide's pages that parses, and each file that
    /// `pw check` refuses for a reason of its own.
    fn programs() -> Vec<String> {
        let root = project::repository();
        let mut out = Vec::new();
        for dir in ["docs/guide", "examples/rejected"] {
            let mut files: Vec<PathBuf> = std::fs::read_dir(root.join(dir))
                .map(|dir| dir.flatten().map(|entry| entry.path()).collect())
                .unwrap_or_default();
            files.sort();
            for file in files {
                let text = std::fs::read_to_string(&file).unwrap_or_default();
                if is_source(&file) {
                    out.push(text);
                    continue;
                }
                for block in text.split("\n```pw").skip(1) {
                    let (info, rest) = block.split_once('\n').unwrap_or_default();
                    if !info.contains("file=") {
                        let program = rest.split_once("\n```").unwrap_or_default().0;
                        out.push(format!("{program}\n"));
                    }
                }
            }
        }
        out.retain(|text| pw_syntax::parse_tree(text).ok());
        out
    }

    #[test]
    fn one_server_says_of_each_program_what_a_first_check_says() {
        const URI: &str = "untitled:1";
        let packages: Vec<(String, String)> = project::package_files()
            .unwrap_or_default()
            .into_iter()
            .map(|p| {
                let text = std::fs::read_to_string(&p).unwrap_or_default();
                (p.display().to_string(), text)
            })
            .collect();
        let all = programs();
        assert!(all.len() > 100, "{} programs", all.len());
        let mut server = Programs::default();
        server.open(URI.to_string(), None, String::new());
        let mut found = 0;
        for text in all {
            server.change(URI, None, text.clone());
            assert!(server.check_one(), "it changed:\n{text}");
            assert!(!server.check_one(), "it did not:\n{text}");
            let news = server.news();
            let told: Vec<(Value, Value)> = news
                .iter()
                .filter(|told| told["uri"] == URI)
                .flat_map(|told| told["diagnostics"].as_array().into_iter().flatten())
                .map(|d| (d["code"].clone(), d["range"].clone()))
                .collect();
            let mut files = packages.clone();
            files.push((URI.to_string(), text.clone()));
            let fresh = pw_core::program::validate_sources(&files).diagnostics;
            let mut fresh: Vec<_> = fresh.into_iter().filter(|(p, _)| p == URI).collect();
            let mut fresh = fresh.pop().map(|(_, found)| found).unwrap_or_default();
            fresh.sort_by_key(|d| d.primary_span.start);
            let mut expected: Vec<(Value, Value)> = Vec::new();
            for d in fresh {
                expected.push((json!(d.code), range(&text, &d.primary_span)));
            }
            found += expected.len();
            assert_eq!(told, expected, "{text}");
        }
        assert!(found > 50, "{found} findings");
    }

    /// Check what is to be, and give how many findings each file is told of.
    fn settled(server: &mut Programs) -> Option<Vec<(String, usize)>> {
        let ran = catch_unwind(AssertUnwindSafe(|| while server.check_one() {}));
        let news = server.news();
        ran.ok()?;
        let told = news.iter().map(|told| {
            let found = told["diagnostics"].as_array().map_or(0, Vec::len);
            let uri = told["uri"].as_str().unwrap_or_default();
            (uri.rsplit('/').next().unwrap_or(uri).to_string(), found)
        });
        Some(told.collect())
    }

    #[test]
    fn a_check_that_stops_is_said_and_is_not_the_end() {
        // Two files of one program, on the disk as they are opened: one opened
        // later changes nothing that is checked.
        let dir = std::env::temp_dir().join(format!("pw-lsp-stops-{}", std::process::id()));
        let uri = |name: &str| uri_of(&dir.join(format!("{name}.pw")));
        let text =
            |name: &str| format!("module {name}\n\nfn {name}() -> Int !{{}} {{\n    1\n}}\n");
        let made = std::fs::create_dir_all(&dir)
            .and_then(|()| std::fs::write(dir.join("a.pw"), text("a")))
            .and_then(|()| std::fs::write(dir.join("b.pw"), text("b")));
        assert!(made.is_ok(), "{made:?}");
        let told = |files: &[(&str, usize)]| {
            let files = files
                .iter()
                .map(|(name, found)| (format!("{name}.pw"), *found));
            Some(files.collect::<Vec<_>>())
        };
        let mut server = Programs::default();
        server.open(uri("a"), Some(1), text("a"));
        assert_eq!(settled(&mut server), told(&[("a", 0)]));
        server.change(&uri("a"), Some(2), format!("{}// stops\n", text("a")));
        assert_eq!(settled(&mut server), told(&[("a", 1)]));
        // One opened after it stopped is not told that it is right.
        server.open(uri("b"), Some(1), text("b"));
        assert_eq!(settled(&mut server), told(&[("b", 1)]));
        // And what is put right is checked again, all of it.
        server.change(&uri("a"), Some(3), text("a"));
        assert_eq!(settled(&mut server), told(&[("a", 0), ("b", 0)]));
        server.change(&uri("b"), Some(2), text("b").replace("1", "\"1\""));
        assert_eq!(settled(&mut server), told(&[("b", 1)]));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_projects_findings_are_those_of_pw_check() {
        let name = format!("pw-lsp-agrees-{}", std::process::id());
        let dir = std::env::temp_dir().join(name);
        // Not in the order of their names; two files are one module, and one
        // finding's note is in another's file.
        let sources = [
            (
                "app/pleris.json",
                "{ \"sources\": [\"z\", \"a\", \"../shared/shell.pw\"] }",
            ),
            (
                "app/z/kinds.pw",
                "module kinds\n\nfn kinds() -> Int !{} {\n    \"3\"\n}\n",
            ),
            (
                "app/a/kinds.pw",
                "module kinds\n\nfn kinds() -> Int !{} {\n    4\n}\n",
            ),
            (
                "app/z/page.pw",
                "module page\n\nimport shell.{ Shell }\n\npage P() {\n    route  \"/p\"\n    \
                 layout Shell\n\n    view {\n        <title>P</title>\n        \
                 <p>\u{1f388} {gone}</p>\n    }\n}\n",
            ),
            (
                "shared/shell.pw",
                "module shell\n\nsession layout Shell {\n    view {\n        <slot />\n    }\n}\n",
            ),
        ];
        for (name, text) in sources {
            let path = dir.join(name);
            let made = std::fs::create_dir_all(path.parent().unwrap_or(&dir))
                .and_then(|()| std::fs::write(&path, text));
            assert!(made.is_ok(), "{made:?}");
        }
        let app = dir.join("app").display().to_string();
        let of_the_command = project::app_sources_of(&[&app]).map(|app| app.sources);
        let page = canonical(dir.join("app/z/page.pw"));
        let mut server = Programs::default();
        server.open(uri_of(&page), None, sources[3].1.to_string());
        while server.check_one() {}
        let program = server.programs.get(&Which::Project(canonical(app.into())));
        let inputs = program.and_then(|program| program.checked.clone());
        let files = inputs.map(|inputs| inputs.files).unwrap_or_default();
        let told: BTreeMap<String, Vec<Value>> = server
            .news()
            .into_iter()
            .map(|told| {
                let found = told["diagnostics"].as_array().cloned().unwrap_or_default();
                (told["uri"].as_str().unwrap_or_default().to_string(), found)
            })
            .collect();
        let _ = std::fs::remove_dir_all(&dir);
        // The files, in one order.
        let names: Vec<String> = files.iter().map(|(path, _)| path.clone()).collect();
        assert_eq!(Ok(names), of_the_command);
        // And what is found in each, where, and with which notes.
        let text_of = |name: &str| {
            let file = files.iter().find(|(path, _)| path == name);
            file.map(|(_, text)| text.as_str()).unwrap_or_default()
        };
        let mut expected: BTreeMap<String, Vec<Value>> = BTreeMap::new();
        for (path, mut found) in pw_core::program::validate_for_cli(&files, None).diagnostics {
            found.sort_by_key(|d| d.primary_span.start);
            for d in found {
                let notes = d.related.iter().map(|r| {
                    let file = r.file.as_deref().unwrap_or(&path);
                    let range = range(text_of(file), &r.span);
                    json!({ "uri": uri_of(Path::new(file)), "range": range })
                });
                expected
                    .entry(uri_of(Path::new(&path)))
                    .or_default()
                    .push(json!([
                        d.code,
                        range(text_of(&path), &d.primary_span),
                        notes.collect::<Vec<_>>()
                    ]));
            }
        }
        let told: BTreeMap<String, Vec<Value>> = told
            .into_iter()
            .map(|(uri, found)| {
                let found = found.iter().map(|f| {
                    let notes = f["relatedInformation"].as_array().into_iter().flatten();
                    let notes: Vec<&Value> = notes.map(|note| &note["location"]).collect();
                    json!([f["code"], f["range"], notes])
                });
                (uri, found.collect())
            })
            .collect();
        assert_eq!(told, expected);
        assert_eq!(told.len(), 2, "{told:?}");
        assert!(
            json!(told).to_string().contains("shell.pw"),
            "a note is in another file: {told:?}"
        );
    }
}

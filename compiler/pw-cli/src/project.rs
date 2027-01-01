//! **Which files are a program** (ADR-0459): a project file, `pleris.json`,
//! names an app's sources, and `pw check DIR`, `pw build --dist` and the
//! language server read it here, so the three speak of one program.

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

/// The project file's name, in the app's own directory.
pub const FILE: &str = "pleris.json";

/// What a project file says, each path from the directory it is in.
#[derive(Debug, PartialEq, Eq)]
pub struct Project {
    /// The project file, as an error names it.
    file: PathBuf,
    /// Each a `.pw` file, or a directory read for them.
    pub sources: Vec<PathBuf>,
    /// The schema released, which the program's tables are held to.
    pub schema_lock: Option<PathBuf>,
}

/// A whole app: each source by its path, and its project's schema lock.
pub struct App {
    pub sources: Vec<String>,
    pub schema_lock: Option<String>,
}

impl Project {
    /// The project of the directory `dir`; none where it holds no project file.
    pub fn of(dir: &Path) -> Result<Option<Project>, String> {
        let file = dir.join(FILE);
        if !file.is_file() {
            return Ok(None);
        }
        let text =
            std::fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
        Project::read(&text, dir).map(Some)
    }

    /// A key that is not known is refused, and not passed by: one mistyped
    /// would leave a program held to less than its file says.
    fn read(text: &str, dir: &Path) -> Result<Project, String> {
        let file = dir.join(FILE);
        let wrong = |what: String| format!("{}: {what}", file.display());
        let json: serde_json::Value =
            serde_json::from_str(text).map_err(|e| wrong(format!("this is not JSON: {e}")))?;
        let keys = json
            .as_object()
            .ok_or_else(|| wrong("a project is an object: {\"sources\": [\".\"]}".to_string()))?;
        if let Some(key) = keys
            .keys()
            .find(|key| !["sources", "schema_lock"].contains(&key.as_str()))
        {
            return Err(wrong(format!(
                "`{key}` is no key of a project: it has `sources` and `schema_lock`"
            )));
        }
        let sources = keys
            .get("sources")
            .and_then(|s| s.as_array())
            .filter(|s| !s.is_empty())
            .and_then(|s| s.iter().map(|p| p.as_str()).collect::<Option<Vec<_>>>())
            .ok_or_else(|| {
                wrong("`sources` is a list of the app's .pw files and directories".to_string())
            })?;
        let schema_lock = keys
            .get("schema_lock")
            .map(|lock| {
                lock.as_str()
                    .ok_or_else(|| wrong("`schema_lock` is the path of a file".to_string()))
            })
            .transpose()?;
        Ok(Project {
            sources: sources.into_iter().map(|p| dir.join(p)).collect(),
            schema_lock: schema_lock.map(|p| dir.join(p)),
            file,
        })
    }

    /// Each `.pw` file its sources are, by its one name and in the order of
    /// those names, whatever order the sources are in: which of two files that
    /// declare one module is told of it follows this order. One that is not
    /// there, or a directory that holds none, is refused by its name.
    pub fn files(&self) -> Result<BTreeSet<PathBuf>, String> {
        let mut out = Vec::new();
        for source in &self.sources {
            let wrong = |what: &str| {
                format!(
                    "{}: its source {} {what}",
                    self.file.display(),
                    source.display()
                )
            };
            if source.is_dir() {
                let before = out.len();
                pw_files_under(source, &mut out)
                    .map_err(|e| wrong(&format!("cannot be read: {e}")))?;
                if out.len() == before {
                    return Err(wrong("holds no .pw file"));
                }
            } else if !source.is_file() {
                return Err(wrong("is not there"));
            } else if !is_source(source) {
                return Err(wrong("is no .pw file"));
            } else {
                out.push(source.clone());
            }
        }
        Ok(out.into_iter().map(canonical).collect())
    }
}

/// A path's one name, whether or not it is on disk yet.
pub fn canonical(path: PathBuf) -> PathBuf {
    path.canonicalize()
        .ok()
        .or_else(|| {
            let dir = path.parent()?.canonicalize().ok()?;
            Some(dir.join(path.file_name()?))
        })
        .unwrap_or(path)
}

pub fn is_source(path: &Path) -> bool {
    path.extension().is_some_and(|x| x == "pw")
}

/// **Is what has this name a tool's, and no source?** One that starts with a
/// dot, as `.git` does, and `.#app.pw`, the link by which Emacs marks a file
/// that is not saved; and `node_modules`.
pub fn passed_by(name: &OsStr) -> bool {
    name.as_encoded_bytes().starts_with(b".") || name == "node_modules"
}

/// The `schema.lock` at `path`, read whole or refused (ADR-0338).
pub fn released(path: &str) -> Result<pw_core::tables::Schema, String> {
    std::fs::read_to_string(path)
        .map_err(|e| e.to_string())
        .and_then(|text| pw_core::tables::Schema::read(&text))
        .map_err(|e| format!("{path}: {e}"))
}

/// The repository this `pw` was built in: its standard packages, and the
/// runtime and the packaging a host serves an app with (ADR-0149's
/// `program_in` finds the packages the same way).
pub fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Is what every app is checked and built with there? If not, what is missing.
pub fn needed() -> Result<(), String> {
    package_files()?;
    let runtime = repository().join("spikes/own-renderer/public/pw-runtime.mjs");
    match runtime.is_file() {
        true => Ok(()),
        false => Err(format!("{}: it is not there", runtime.display())),
    }
}

/// Each file of the standard packages, which every app is built with.
pub fn package_files() -> Result<Vec<PathBuf>, String> {
    let packages = repository()
        .join("packages")
        .canonicalize()
        .map_err(|e| format!("the standard packages: {e}"))?;
    let mut sources = Vec::new();
    for package in ["pw-std", "pw-platform-web"] {
        pw_files_under(&packages.join(package), &mut sources)
            .map_err(|e| format!("{package}: {e}"))?;
    }
    Ok(sources)
}

/// **A whole app's sources** (ADR-0429): the standard packages (`pw-std`,
/// `pw-platform-web`), which every app is built with, then each path as
/// given, a directory as what its project file names, or as each `.pw` file
/// under it where it holds none (ADR-0459); a file named twice, as an app that
/// names a package's files does, is one source. Each absolute, as the record
/// of what a build was built from names it.
pub fn app_sources_of(paths: &[&String]) -> Result<App, String> {
    if paths.is_empty() {
        return Err("give the app's sources: its .pw files, or a directory of them".to_string());
    }
    let mut given = Vec::new();
    let mut schema_lock: Option<PathBuf> = None;
    for path in paths {
        let path = Path::new(path.as_str());
        if let Some(project) = Project::of(path)? {
            given.extend(project.files()?);
            if let Some(lock) = project.schema_lock.map(canonical) {
                if schema_lock.as_ref().is_some_and(|other| *other != lock) {
                    return Err("two projects given name two schema locks".to_string());
                }
                schema_lock = Some(lock);
            }
        } else if path.is_dir() {
            let before = given.len();
            pw_files_under(path, &mut given).map_err(|e| format!("{}: {e}", path.display()))?;
            if given.len() == before {
                return Err(format!("{} holds no .pw file", path.display()));
            }
        } else {
            given.push(path.to_path_buf());
        }
    }
    let mut given: Vec<PathBuf> = given
        .into_iter()
        .map(|p| {
            p.canonicalize()
                .map_err(|e| format!("{}: {e}", p.display()))
        })
        .collect::<Result<_, _>>()?;
    let mut sources = package_files()?;
    sources.append(&mut given);
    let mut seen = BTreeSet::new();
    let sources = sources
        .into_iter()
        .filter(|p| seen.insert(p.clone()))
        .map(|p| p.display().to_string())
        .collect();
    Ok(App {
        sources,
        schema_lock: schema_lock.map(|p| p.display().to_string()),
    })
}

/// **Every `.pw` file under `dir`**, recursively, in order.
///
/// What is a tool's is passed by (`passed_by`). A directory is read once,
/// however many links lead to it, and one that leads back ends there. What is
/// no file, as a link to nothing, is none. Nothing is passed by for being
/// called `dist`: what a build writes holds no `.pw` file, and an app may call
/// a directory of its own that.
pub fn pw_files_under(dir: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
    let mut seen = BTreeSet::from([dir.canonicalize()?]);
    walk(dir, &mut seen, out)
}

fn walk(dir: &Path, seen: &mut BTreeSet<PathBuf>, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
    let mut entries: Vec<std::fs::DirEntry> = std::fs::read_dir(dir)?.collect::<Result<_, _>>()?;
    entries.sort_by_key(|e| e.path());
    for e in entries {
        let p = e.path();
        if passed_by(&e.file_name()) {
            continue;
        }
        if p.is_dir() {
            if seen.insert(p.canonicalize()?) {
                walk(&p, seen, out)?;
            }
        } else if p.is_file() && is_source(&p) {
            out.push(p);
        }
    }
    Ok(())
}

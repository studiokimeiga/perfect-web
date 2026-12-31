//! **`pw new NAME`: an app to start from** (ADR-0459): the notes the guide's
//! lessons end with, its project file, and how to check, build and serve it.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use crate::project::{FILE, needed};

/// The example itself, which the guide's test holds to the lessons.
const APP: &str = include_str!("../../../examples/notes/Notes.pw");
const PROJECT: &str = "{ \"sources\": [\".\"] }\n";
const IGNORED: &str = "dist/\n";

pub fn command(names: &[&String]) -> ExitCode {
    let name = match names {
        [name] if name.is_empty() => {
            eprintln!("pw new: an app needs a name, which its directory gets");
            return ExitCode::from(2);
        }
        [name] if !name.starts_with('-') => name,
        _ => {
            eprintln!("usage: pw new NAME");
            return ExitCode::from(2);
        }
    };
    // Without them there is no app: nothing it is checked or built with.
    let whole = needed().map_err(|why| format!("no app can be checked or built: {why}"));
    match whole.and_then(|()| create(Path::new(name.as_str()))) {
        Ok(()) => {
            println!(
                "pw new: {name} is an app that keeps notes. Its README.md says how to run it."
            );
            println!("  cd {name}");
            println!("  pw check .");
            ExitCode::SUCCESS
        }
        Err(why) => {
            eprintln!("pw new: {why}");
            ExitCode::from(2)
        }
    }
}

/// Write the app into `dir`, which is not there yet or is empty: nothing that
/// is there is written over.
fn create(dir: &Path) -> Result<(), String> {
    let wrong = |e: std::io::Error| format!("{}: {e}", dir.display());
    if dir.exists() && std::fs::read_dir(dir).map_err(wrong)?.next().is_some() {
        return Err(format!("{} is not empty", dir.display()));
    }
    // The directory's own name, where it is given as `.` too.
    let there = dir.canonicalize().ok();
    let name = there.as_deref().unwrap_or(dir).file_name();
    let name = name.map_or("Notes".into(), |name| name.to_string_lossy());
    write(
        dir,
        &[
            ("Notes.pw", APP),
            (FILE, PROJECT),
            (".gitignore", IGNORED),
            ("README.md", &README.replace("{name}", &name)),
        ],
    )
}

/// Write each file, new, in `dir`; or none, where one cannot be. What was made
/// is removed again, and that alone, so that it can be asked for once more.
fn write(dir: &Path, files: &[(&str, &str)]) -> Result<(), String> {
    let dirs = dir.ancestors().take_while(|dir| {
        // The last of `my/notes` is no name, and is where one is.
        !dir.as_os_str().is_empty() && !dir.exists()
    });
    let dirs: Vec<PathBuf> = dirs.map(Path::to_path_buf).collect();
    let mut made = Vec::new();
    let mut all = || -> Result<(), String> {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        for (name, text) in files {
            let path = dir.join(name);
            let wrong = |e: std::io::Error| format!("{}: {e}", path.display());
            let mut file = std::fs::File::create_new(&path).map_err(wrong)?;
            made.push(path.clone());
            file.write_all(text.as_bytes()).map_err(wrong)?;
        }
        Ok(())
    };
    let written = all();
    if written.is_err() {
        for file in made {
            let _ = std::fs::remove_file(file);
        }
        // One that something else was put in is not empty, and stays.
        for dir in dirs {
            let _ = std::fs::remove_dir(dir);
        }
    }
    written
}

/// It is committed with the app, so it says nothing of one machine.
const README: &str = "# {name}

A Pleris app: notes that a person signed in keeps. All of it is in `Notes.pw`.

Check it, and build it:

```sh
pw check .
pw build --dist dist .
```

Then serve it with the development server, `pw-dev-server`, which is beside `pw`. In a
checkout of Pleris, `cargo build -p pw-dev-server` builds it, as
`target/debug/pw-dev-server`.

```sh
PORT=7741 PW_IDENTITY=dev-accounts pw-dev-server dist
```

It is at http://127.0.0.1:7741.

- The notes are kept in memory, and are gone when the server stops, unless it is given a
  PostgreSQL database.
- `pleris.json` says which files are the app: every `.pw` file here.
- An editor shows what is wrong as you type: `docs/EDITORS.md`, in Pleris's repository.
";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_cannot_be_written_whole_is_not_there() {
        let name = format!("pw-new-part-{}", std::process::id());
        let root = std::env::temp_dir().join(name);
        let app = root.join("a/b");
        let files = [("one.pw", "1"), ("no/such/two.pw", "2")];
        assert!(write(&app, &files).is_err_and(|why| why.contains("two.pw")));
        assert!(!root.exists(), "what was made is removed");
        // And nothing else: a directory that was there, and what it holds.
        let kept =
            std::fs::create_dir_all(&app).and_then(|()| std::fs::write(app.join("mine"), "mine"));
        assert!(kept.is_ok(), "{kept:?}");
        assert!(write(&app, &files).is_err());
        let held = std::fs::read_dir(&app).map(|held| held.count());
        assert!(held.is_ok_and(|held| held == 1), "what was there is there");
        assert!(write(&app, &[("mine", "2")]).is_err());
        assert!(std::fs::read(app.join("mine")).is_ok_and(|text| text == b"mine"));
        assert_eq!(write(&app, &files[..1]), Ok(()));
        let _ = std::fs::remove_dir_all(&root);
    }
}

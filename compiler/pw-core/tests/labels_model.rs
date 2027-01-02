//! **The label checker answers what the proved one does**, on every program
//! of `research/verification/labels/cases.tsv`.
//!
//! `Labels.lean` proves that a program its checker accepts logs the same
//! whatever its secrets are, and writes the corpus: each program of three
//! statements from a list, alone and in a loop, with its checker's answer.
//! This test asks the compiler of each. `pw-conformance`'s `labels_model.rs`
//! runs the programs of two.

use std::collections::BTreeMap;

use pw_core::check::check_sources;

const CORPUS: &str = include_str!("../../../research/verification/labels/cases.tsv");

fn library() -> Vec<(String, String)> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut out = Vec::new();
    for d in [
        "packages/pw-std",
        "packages/pw-platform-web",
        "examples/lib",
    ] {
        let mut paths: Vec<std::path::PathBuf> = std::fs::read_dir(root.join(d))
            .unwrap_or_else(|e| panic!("{d}: {e}"))
            .map(|e| e.expect("entry").path())
            .filter(|p| p.extension().is_some_and(|x| x == "pw"))
            .collect();
        paths.sort();
        for p in paths {
            let text = std::fs::read_to_string(&p).expect("read");
            out.push((p.display().to_string(), text));
        }
    }
    let domain = std::fs::read_to_string(root.join("examples/domain.pw")).expect("domain.pw");
    out.push(("domain.pw".to_string(), domain));
    out
}

/// `key()` is a secret and an `Int`, made of what the vault answers.
const HEAD: &str = "module t\n\nimport log\nimport secrets\nimport List\n\
     import capability.{ Payments, Public }\n\n\
     fn key() -> Int !{ secret<Payments> } {\n    let held = secrets.payments()\n    \
     if \"{held}\" == \"0\" { 0 } else { 1 }\n}\n\n\
     fn same(x: Int, y: Int) -> Result<Int, String> !{} {\n    \
     if x == y { Ok(x) } else { Err(\"no\") }\n}\n\n";

/// One statement to a line.
fn lines(statement: &str) -> String {
    statement.replace("; ", "\n        ")
}

/// Whether each program is accepted, by the compiler. A program refused for
/// anything but its public log fails the test.
fn answers(programs: &[(String, String)]) -> BTreeMap<String, bool> {
    let mut src = HEAD.to_string();
    let mut starts = Vec::new();
    for (name, body) in programs {
        starts.push(src.len());
        src += &format!(
            "fn {name}(a: Int) -> Result<(), String> !{{ log<Public>, secret<Payments> }} {{\n    \
             let k = key()\n    let mut m = 0\n    let mut n = 0\n    {body}\n    Ok(())\n}}\n\n"
        );
    }
    let mut out: BTreeMap<String, bool> = programs.iter().map(|(n, _)| (n.clone(), true)).collect();
    let mut sources = library();
    sources.push(("t.pw".to_string(), src));
    for (file, found) in check_sources(&sources) {
        if file != "t.pw" {
            continue;
        }
        for d in found {
            let at = starts.partition_point(|s| *s <= d.primary_span.start);
            let (name, body) = &programs[at.checked_sub(1).expect("in a program")];
            assert_eq!(d.code, "PW5006", "{name}: {}\n{body}", d.message);
            out.insert(name.clone(), false);
        }
    }
    out
}

#[test]
fn the_compiler_answers_each_program_as_the_model_does() {
    let forms: Vec<String> = CORPUS
        .lines()
        .filter_map(|l| l.strip_prefix("form\t"))
        .map(|l| lines(l.split('\t').next().expect("as it is checked")))
        .collect();
    assert_eq!(forms.len(), 16);
    let mut programs = Vec::new();
    let mut marks = BTreeMap::new();
    for row in CORPUS.lines().filter_map(|l| l.strip_prefix("checked\t")) {
        let f: Vec<&str> = row.split('\t').collect();
        let [place, first, second, answers] = f[..] else {
            panic!("{row}")
        };
        assert_eq!(answers.len(), forms.len(), "{row}");
        for (third, mark) in answers.chars().enumerate() {
            let name = format!("{place}_{first}_{second}_{third}");
            let body = [first, second]
                .map(|i| i.parse::<usize>().expect("a form"))
                .into_iter()
                .chain([third])
                .map(|i| forms[i].as_str())
                .collect::<Vec<_>>()
                .join("\n    ");
            let body = match place {
                "alone" => body,
                "loop" => format!("for t in List.range(0, 3) {{\n    {body}\n    }}"),
                other => panic!("{other}"),
            };
            programs.push((name.clone(), body));
            assert_eq!(marks.insert(name, mark), None);
        }
    }
    assert_eq!(programs.len(), 2 * 16 * 16 * 16);

    // Each thread checks a share of them, as one program.
    let answered: BTreeMap<String, bool> = std::thread::scope(|s| {
        let shares: Vec<_> = programs
            .chunks(1024)
            .map(|c| s.spawn(move || answers(c)))
            .collect();
        shares
            .into_iter()
            .flat_map(|h| h.join().expect("a share"))
            .collect()
    });

    let (mut leaking, mut refused, mut wrong) = (0, 0, Vec::new());
    for (name, body) in &programs {
        let accepted = answered[name];
        match (marks[name], accepted) {
            ('A', true) | ('L' | '-', false) => {}
            ('L', true) => leaking += 1,
            ('A', false) => refused += 1,
            ('-', true) => {}
            (other, _) => panic!("{other}"),
        }
        if accepted != (marks[name] == 'A') {
            wrong.push(format!(
                "{name}: {} said {accepted}\n    {body}",
                marks[name]
            ));
        }
    }
    let count = |m: char| marks.values().filter(|x| **x == m).count();
    println!(
        "labels: {} programs, {} accepted, {} refused ({} shown to leak); \
         the compiler differs on {}: accepts {leaking} that leak, refuses {refused} proved safe",
        programs.len(),
        count('A'),
        count('L') + count('-'),
        count('L'),
        wrong.len(),
    );
    assert!(
        wrong.is_empty(),
        "{} programs, the first:\n{}",
        wrong.len(),
        wrong.iter().take(5).cloned().collect::<Vec<_>>().join("\n")
    );
}

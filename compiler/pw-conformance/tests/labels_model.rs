//! **What the label proof says a program logs is what it logs**, on both
//! backends.
//!
//! `research/verification/labels/Labels.lean` proves its theorem of a small
//! language it interprets itself. Each program of two statements in the
//! corpus it writes is compiled here to a component and to a module, and run
//! on nine pairs of inputs. What it would log is a `String` it answers, with
//! `!` at the end where it left early and `.` where it did not.
//! `pw-core`'s `labels_model.rs` asks the checker of the same statements.

use std::collections::BTreeMap;

use pw_conformance::{Runnable, compile, units};
use pw_host::engine::Val;

const CORPUS: &str = include_str!("../../../research/verification/labels/cases.tsv");

const HEAD: &str = "module t\n\nimport List\n\n\
     fn same(x: Int, y: Int, told: String) -> Result<Int, String> {\n    \
     if x == y { Ok(x) } else { Err(told) }\n}\n\n\
     fn told(r: Result<String, String>) -> String {\n    \
     match r {\n        Ok(s) => s,\n        Err(s) => s,\n    }\n}\n\n";

#[test]
fn a_program_logs_what_the_model_says() {
    let forms: Vec<String> = CORPUS
        .lines()
        .filter_map(|l| l.strip_prefix("form\t"))
        .map(|l| l.split('\t').nth(1).expect("as it is run").to_string())
        .map(|l| l.replace("; ", "\n        "))
        .collect();
    assert_eq!(forms.len(), 16);

    // A program for each place and first statement. Its query answers what
    // every program that begins so logs, on every pair of inputs.
    let mut programs: BTreeMap<String, Program> = BTreeMap::new();
    for row in CORPUS.lines().filter_map(|l| l.strip_prefix("run\t")) {
        let f: Vec<&str> = row.split('\t').collect();
        let [place, first, second, traces] = f[..] else {
            panic!("{row}")
        };
        let name = format!("{place}_{first}_{second}");
        let body = [first, second]
            .map(|i| forms[i.parse::<usize>().expect("a form")].as_str())
            .join("\n    ");
        let body = match place {
            "alone" => body,
            "loop" => format!("for t in List.range(0, 3) {{\n    {body}\n    }}"),
            other => panic!("{other}"),
        };
        let p = programs.entry(format!("{place}{first}")).or_default();
        p.functions += &format!(
            "fn {name}(a: Int, k: Int) -> Result<String, String> {{\n    \
             let mut out = \"\"\n    let mut m = 0\n    let mut n = 0\n    {body}\n    \
             Ok(\"{{out}}.\")\n}}\n\n"
        );
        for a in 0..3 {
            for k in 0..3 {
                p.calls.push(format!("told({name}({a}, {k}))"));
            }
        }
        p.logged.extend(traces.split(' ').map(str::to_string));
        assert_eq!(p.calls.len(), p.logged.len(), "{row}");
    }
    assert_eq!(programs.len(), 32);
    assert!(programs.values().all(|p| p.calls.len() == 16 * 9));

    let dir = tempfile::TempDir::with_prefix("pw-labels-").expect("a temporary directory");
    let modules = dir.path();
    let all: Vec<_> = programs.iter().collect();
    std::thread::scope(|s| {
        for share in all.chunks(8) {
            s.spawn(move || {
                for (name, p) in share {
                    in_the_component(name, p, modules);
                }
            });
        }
    });

    let mut runner = String::from("const out = {};\n");
    for name in programs.keys() {
        runner += &format!("out.{name} = (await import(\"./{name}.mjs\")).run();\n");
    }
    runner += "console.log(JSON.stringify(out));\n";
    std::fs::write(modules.join("runner.mjs"), runner).expect("write");
    let out = std::process::Command::new("node")
        .arg("runner.mjs")
        .current_dir(modules)
        .output()
        .expect("node runs: ADR-0044's modules are tested under Node");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let answered: BTreeMap<String, Vec<String>> =
        serde_json::from_slice(&out.stdout).expect("a line of JSON");
    assert_eq!(answered.len(), programs.len());
    let mut runs = 0;
    for (name, p) in &programs {
        assert_eq!(answered[name].len(), p.logged.len());
        for ((call, want), got) in p.calls.iter().zip(&p.logged).zip(&answered[name]) {
            assert_eq!(got, want, "the module, {call}");
            runs += 1;
        }
    }
    assert_eq!(runs, 2 * 16 * 16 * 9);
    println!("labels: 512 programs, {runs} runs on each backend, as the model logs them");
}

#[derive(Default)]
struct Program {
    functions: String,
    calls: Vec<String>,
    logged: Vec<String>,
}

/// Runs a program in the host, and writes its module for Node.
fn in_the_component(name: &str, p: &Program, modules: &std::path::Path) {
    let source = format!(
        "{HEAD}{}public query Q() -> List<String> {{\n    [\n        {},\n    ]\n}}\n",
        p.functions,
        p.calls.join(",\n        ")
    );
    let us = units(&[("t.pw", &source)]);
    let got = Runnable::new(compile(&us, "t.Q"))
        .call(&BTreeMap::new(), &[])
        .unwrap_or_else(|e| panic!("{name}: {e}"));
    let [Val::List(got)] = &got[..] else {
        panic!("{name}: {got:?}")
    };
    assert_eq!(got.len(), p.logged.len());
    for ((call, want), got) in p.calls.iter().zip(&p.logged).zip(got) {
        assert_eq!(got, &Val::String(want.clone()), "the component, {call}");
    }
    let module =
        pw_core::backend::js_pure::module(&us, "t.Q").unwrap_or_else(|e| panic!("{name}: {e}"));
    std::fs::write(modules.join(format!("{name}.mjs")), module).expect("write");
}

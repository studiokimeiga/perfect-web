//! Finite comparison to the independent public-log model, not a proof of Rust.
use pw_core::check::check_sources;

const CASES: &str = include_str!("../../../research/verification/public-log/cases.tsv");

fn libraries() -> Vec<(String, String)> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut out = Vec::new();
    for d in [
        "packages/pw-std",
        "packages/pw-platform-web",
        "examples/lib",
    ] {
        let mut paths: Vec<_> = std::fs::read_dir(root.join(d))
            .expect("read library directory")
            .map(|e| e.expect("entry").path())
            .filter(|p| p.extension().is_some_and(|x| x == "pw"))
            .collect();
        paths.sort();
        for p in paths {
            out.push((
                p.display().to_string(),
                std::fs::read_to_string(&p).expect("read library"),
            ));
        }
    }
    out.push((
        "domain.pw".to_string(),
        std::fs::read_to_string(root.join("examples/domain.pw")).expect("domain"),
    ));
    out
}

#[test]
fn public_log_admission_matches_model() {
    let mut sources = libraries();
    let mut counts = (0, 0);
    let mut failures = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for row in CASES.lines() {
        let (expected, encoded) = row.split_once('\t').expect("verdict and body");
        assert!(seen.insert(encoded), "duplicate case: {encoded}");
        let body = encoded.replace("\\n", "\n");
        let program = format!(
            "module t\n\nimport log\nimport capability.{{ Public, Session, SessionId }}\n\n\
             fn audit(flag: Bool, left: Session<SessionId>, right: Session<SessionId>) \
             -> () !{{ log<Public> }} {{\n{body}\n}}\n"
        );
        sources.push(("t.pw".to_owned(), program));
        let diagnostics: Vec<_> = check_sources(&sources)
            .into_iter()
            .filter(|(name, _)| name == "t.pw")
            .flat_map(|(_, ds)| ds.into_iter())
            .map(|d| format!("{} {}", d.code, d.message))
            .collect();
        let _ = sources.pop();
        match expected {
            "accept" => {
                counts.0 += 1;
                if !diagnostics.is_empty() {
                    failures.push(format!("unexpected rejection: {encoded}: {diagnostics:?}"));
                }
            }
            "reject" => {
                counts.1 += 1;
                if diagnostics.is_empty() {
                    failures.push(format!("unexpected acceptance: {encoded}"));
                } else if !diagnostics.iter().all(|d| d.starts_with("PW5006 ")) {
                    failures.push(format!("wrong rejection: {encoded}: {diagnostics:?}"));
                }
            }
            _ => panic!("unknown verdict {expected}"),
        }
    }
    assert_eq!(counts, (60, 59));
    println!("checked 119 distinct programs: 60 model accepts, 59 model rejects");
    assert!(
        failures.is_empty(),
        "{} admission mismatch(es):\n{}",
        failures.len(),
        failures.join("\n")
    );
}

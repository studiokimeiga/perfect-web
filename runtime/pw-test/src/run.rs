//! One test, run: its component, admitted and called as a component of the
//! app is, and what it found.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::{Arc, Mutex};

use pw_core::testing::{CAPABILITY, EXPECT_INTERFACE, Expectation, Test};
use pw_host::engine::{HostFn, Prepared, Val};
use pw_host::{ComponentContract, Granted, Limits, Topology};

use crate::shown::{same, shown};

/// How a test ended. **Only [`Outcome::Passed`] is a pass**: each other way
/// is one the program was not held to what the test says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Every `expect` it reached held; the lines of those it did not reach,
    /// which this run says nothing about.
    Passed { unreached: Vec<usize> },
    /// At least one `expect` did not hold; each that did not.
    Failed(Vec<Missed>),
    /// The program stopped before the test's end, and what it had missed.
    Stopped {
        why: String,
        /// The line of the last `expect` it reached, if it reached one.
        after: Option<usize>,
        missed: Vec<Missed>,
    },
    /// It ran to its end and reached no `expect`: a loop over nothing, a
    /// branch not taken.
    CheckedNothing,
    /// It could not be run: the backend refused it, or its host did. The
    /// line may be in another file, of a function it reaches.
    NotRun {
        file: String,
        line: usize,
        why: String,
    },
}

/// One `expect` that did not hold.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Missed {
    pub line: usize,
    pub text: String,
    /// What came, and what should have, where it compares two.
    pub values: Option<(String, String)>,
    pub compares: Option<String>,
    /// Of how many times it was reached, how many it did not hold: in a loop
    /// one `expect` is reached many times, and the first miss is shown.
    pub times: usize,
    pub reached: usize,
}

/// **What each call of an app's host may use**, as the development server
/// gives it (`spikes/own-renderer/server`'s `invocation_limits`): a test that
/// passes here is within what the app is given.
fn limits() -> Limits {
    Limits {
        fuel: Some(50_000_000),
        memory_bytes: Some(16 * 1024 * 1024),
        table_elements: Some(1_000),
    }
}

/// What the host's functions wrote down while the test ran.
#[derive(Default)]
struct Found {
    /// By `expect`: how often it was reached, and how often missed.
    reached: BTreeMap<usize, (usize, usize)>,
    missed: BTreeMap<usize, Option<(String, String)>>,
    last: Option<usize>,
}

pub fn run(dir: &Path, test: &Test) -> Outcome {
    if let Some(refused) = &test.refused {
        return Outcome::NotRun {
            file: refused.file.clone(),
            line: refused.line,
            why: refused.why.clone(),
        };
    }
    let found = Arc::new(Mutex::new(Found::default()));
    let answer = match called(dir, test, &found) {
        Ok(answer) => answer,
        Err(why) => {
            return Outcome::NotRun {
                file: test.file.clone(),
                line: test.line,
                why,
            };
        }
    };
    let found = found.lock().unwrap_or_else(|e| e.into_inner());
    outcome(test, answer, &found)
}

/// How what a run answered and what its `expect`s found read together.
fn outcome(test: &Test, answer: Result<(), String>, found: &Found) -> Outcome {
    let missed: Vec<Missed> = found
        .missed
        .iter()
        .map(|(n, values)| {
            let e = &test.expects[*n];
            let (reached, times) = found.reached[n];
            Missed {
                line: e.line,
                text: e.text.clone(),
                values: values.clone(),
                compares: e.compares.clone(),
                times,
                reached,
            }
        })
        .collect();
    match answer {
        Err(why) => Outcome::Stopped {
            why,
            after: found.last.map(|n| test.expects[n].line),
            missed,
        },
        Ok(()) if !missed.is_empty() => Outcome::Failed(missed),
        Ok(()) if found.reached.is_empty() => Outcome::CheckedNothing,
        Ok(()) => Outcome::Passed {
            unreached: unreached(test, found),
        },
    }
}

/// The line of each `expect` no run of the test came to. One that is compiled
/// for each of a pattern's cases was reached if any of them was.
fn unreached(test: &Test, found: &Found) -> Vec<usize> {
    let reached: BTreeSet<usize> = found.reached.keys().map(|n| test.expects[*n].at).collect();
    let left: BTreeSet<(usize, usize)> = test
        .expects
        .iter()
        .filter(|e| !reached.contains(&e.at))
        .map(|e| (e.at, e.line))
        .collect();
    left.into_iter().map(|(_, line)| line).collect()
}

/// **Call the test's component**, admitted on a node that grants a test what
/// it reports by and nothing else. The outer refusal is a test that could not
/// begin; the inner, one that stopped.
fn called(
    dir: &Path,
    test: &Test,
    found: &Arc<Mutex<Found>>,
) -> Result<Result<(), String>, String> {
    let bytes = std::fs::read(dir.join(&test.component))
        .map_err(|e| format!("its component {}: {e}", test.component))?;
    // The contract as every host reads one: the compiler's output, as data.
    let contract = serde_json::to_string(&[&test.contract])
        .map_err(|e| e.to_string())
        .and_then(|text| ComponentContract::from_json(&text))?
        .into_iter()
        .next()
        .ok_or("it has no contract")?;
    let prepared = Prepared::compile(&bytes)?;
    let topology = Topology::from_json(&format!(
        r#"{{"nodes":[{{"name":"origin","world":"origin","grants":["{CAPABILITY}"]}}]}}"#
    ))?;
    let admission = pw_host::admit(&contract, &topology, "origin", &prepared.imports());
    let granted = Granted::from(&admission, &Default::default())
        .ok_or_else(|| format!("the host does not admit it: {:?}", admission.refusals()))?;
    let export = contract
        .exports
        .first()
        .and_then(|e| e.component.clone())
        .ok_or("it exports nothing")?;
    let host = expects(test, found);
    let answer = prepared.call_within(
        &contract,
        &granted,
        &limits(),
        &host,
        &[&export.interface, &export.function],
        &[],
    );
    Ok(answer.map(|_| ()))
}

/// The function each `expect` is reported to.
fn expects(test: &Test, found: &Arc<Mutex<Found>>) -> BTreeMap<String, HostFn> {
    test.expects
        .iter()
        .enumerate()
        .map(|(n, e)| {
            let (e, types, found) = (e.clone(), test.types.clone(), Arc::clone(found));
            let report: HostFn = Arc::new(move |given: &[Val]| {
                let held = holds(&e, given)?;
                let mut found = found.lock().unwrap_or_else(|e| e.into_inner());
                found.last = Some(n);
                let counted = found.reached.entry(n).or_default();
                counted.0 += 1;
                if !held {
                    counted.1 += 1;
                    let values = match given {
                        [came, wanted, ..] => Some((
                            shown(came, &e.shown, &types),
                            shown(wanted, &e.shown, &types),
                        )),
                        _ => None,
                    };
                    found.missed.entry(n).or_insert(values);
                }
                Ok(Vec::new())
            });
            (format!("{EXPECT_INTERFACE}#e{n}"), report)
        })
        .collect()
}

/// **Does it hold?** `==` and `!=` are of two values of any type a component
/// can hand its host, and are compared here; an ordering, and a `Bool`, are
/// the program's own answer.
fn holds(e: &Expectation, given: &[Val]) -> Result<bool, String> {
    match (e.compares.as_deref(), given) {
        (Some("=="), [came, wanted]) => Ok(same(came, wanted)),
        (Some("!="), [came, wanted]) => Ok(!same(came, wanted)),
        (Some(_), [_, _, Val::Bool(held)]) | (None, [Val::Bool(held)]) => Ok(*held),
        _ => Err(format!(
            "an `expect` reported {} values, which is not what it compares",
            given.len()
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pw_host::Refusal;

    /// **An app's server admits no test** (ADR-0465, decision 10): what a test
    /// reports by is a capability of its own, and the server's list of what it
    /// grants, read here from its source, has it nowhere.
    #[test]
    fn a_server_does_not_admit_a_tests_component() {
        let files = [(
            "sums.pw".to_string(),
            "module sums\n\ntest \"one\" {\n    expect 1 == 1\n}\n".to_string(),
        )];
        let suite = pw_core::testing::compile(&files).expect("it compiles");
        let dir = std::env::temp_dir().join(format!("pw-test-admission-{}", std::process::id()));
        suite.write(&dir).expect("it is written");
        let bytes = std::fs::read(dir.join(&suite.tests[0].component)).expect("a component");
        let _ = std::fs::remove_dir_all(&dir);
        let imports = Prepared::compile(&bytes).expect("a component").imports();
        let contract = serde_json::to_string(&[&suite.tests[0].contract]).expect("a contract");
        let contract = ComponentContract::from_json(&contract).expect("a contract");

        let server = "spikes/own-renderer/server/src/";
        let mut grants = strings(
            &format!("{server}main.rs"),
            &["\nfn topology_for(", "grants: ["],
        );
        grants.extend(strings(
            &format!("{server}feed.rs"),
            &["const GRANTS: ", " = &["],
        ));
        assert!(grants.iter().any(|g| g == "session.read"), "{grants:?}");
        let node = serde_json::json!({
            "nodes": [{ "name": "dev-origin", "world": "origin", "grants": grants }]
        });
        let topology = Topology::from_json(&node.to_string()).expect("a topology");
        assert_eq!(
            pw_host::admit(&contract[0], &topology, "dev-origin", &imports).refusals(),
            [Refusal::Ungranted {
                node: "dev-origin".to_string(),
                capability: CAPABILITY.to_string(),
            }]
        );
    }

    /// Each string of the list that follows `openings`, one after the other,
    /// in a source, its comments aside.
    fn strings(file: &str, openings: &[&str]) -> Vec<String> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let source = std::fs::read_to_string(root.join(file)).expect("a source");
        let code: Vec<&str> = source
            .lines()
            .filter(|l| !l.trim_start().starts_with("//"))
            .collect();
        let code = code.join("\n");
        let list = openings.iter().fold(code.as_str(), |rest, opening| {
            rest.split_once(opening).expect("it is there").1
        });
        let list = list.split(']').next().expect("its end");
        list.split('"')
            .skip(1)
            .step_by(2)
            .map(str::to_string)
            .collect()
    }

    /// What follows `opening` in a file of the repository, to the end of that
    /// block, with no white space.
    fn block(file: &str, opening: &str) -> String {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let source = std::fs::read_to_string(root.join(file)).expect("a source");
        let after = source.split(opening).nth(1).expect("it is there");
        // Its answer's type, then its body's value: the second is the limits.
        let block = after.split("Limits {").nth(2).expect("the limits");
        let block = block.split('}').next().expect("its end");
        block.chars().filter(|c| !c.is_whitespace()).collect()
    }

    /// The two are written apart, since a host of tests links no server. One
    /// changed alone would let a test pass that the app cannot do.
    #[test]
    fn a_test_is_given_what_the_server_gives_a_call() {
        let here = block("runtime/pw-test/src/run.rs", "\nfn limits() ->");
        assert!(here.contains("fuel:Some("), "{here}");
        assert_eq!(
            here,
            block(
                "spikes/own-renderer/server/src/main.rs",
                "    fn invocation_limits() ->"
            )
        );
    }
}

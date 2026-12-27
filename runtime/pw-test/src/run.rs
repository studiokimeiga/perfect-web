//! One test, run: its component, admitted and called as a component of the
//! app is, and what it found.

use std::collections::BTreeMap;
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
    Passed,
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
    /// It could not be run: the backend refused it, or its host did.
    NotRun {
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
            line: refused.line,
            why: refused.why.clone(),
        };
    }
    let found = Arc::new(Mutex::new(Found::default()));
    let answer = match called(dir, test, &found) {
        Ok(answer) => answer,
        Err(why) => {
            return Outcome::NotRun {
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
        Ok(()) => Outcome::Passed,
    }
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

/// **Does it hold?** `==` and `!=` are of two values of any type and are
/// compared here; an ordering, and a `Bool`, are the program's own answer.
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

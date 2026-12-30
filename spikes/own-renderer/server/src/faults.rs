//! **What a test makes a program's operations meet** (ADR-0455): one operation
//! by its key (`pw:tables/carts#get`), failing, slow or held, for the session
//! that asked for it and no other. A command held part way holds its turn too, so
//! the commands of others wait behind it, as behind any slow one, for ten seconds at
//! most of each call that is met.
//!
//! The host's, around the operations it hands a component, and no adapter's: the
//! memory and PostgreSQL adapters are met alike, and neither has a branch that
//! only a test takes. A test sets one through `POST /bench/fault`, which no
//! production host answers (ADR-0396), so there nothing is ever planted, and a
//! session with nothing planted is handed its operations as they are.
//!
//! What a database itself does as it fails is tested against PostgreSQL.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::data::Ops;
use crate::{Gate, Server, percent_decoded};

/// The longest delay, which is as long as a [`Gate`] holds.
const LONGEST_MS: u64 = 10_000;

/// What a call meets.
#[derive(Debug, Clone)]
enum How {
    /// It answers no value, as one whose database is down.
    Fail,
    /// It is run after this long.
    Delay(Duration),
    /// It is run once the test lets it go (`how=release`), or after the ten
    /// seconds a [`Gate`] holds at most.
    Hold(Arc<Gate>),
}

/// One operation's, for one session.
#[derive(Debug)]
struct Planted {
    how: How,
    /// How many more calls meet it, or every one.
    left: Option<u32>,
}

/// **What each session's operations meet**, by the operation's key.
#[derive(Debug, Default)]
pub(crate) struct Faults(Mutex<BTreeMap<String, BTreeMap<String, Planted>>>);

impl Faults {
    /// Whether anything is planted for `session`.
    pub(crate) fn any(&self, session: &str) -> bool {
        self.0.lock().expect("faults").contains_key(session)
    }

    /// **`ops`, as `session`'s calls meet them**: each as it is, but those that
    /// something is planted at. A command's and a query's own calls: what a
    /// predicate reads of the program's tables is not met.
    pub(crate) fn met(self: &Arc<Self>, session: &str, mut ops: Ops) -> Ops {
        let planted: Vec<String> = match self.0.lock().expect("faults").get(session) {
            Some(mine) => mine.keys().cloned().collect(),
            None => return ops,
        };
        for key in planted {
            let Some(op) = ops.remove(&key) else {
                continue;
            };
            let (faults, session, named) = (self.clone(), session.to_string(), key.clone());
            ops.insert(
                key,
                Arc::new(move |args| {
                    match faults.next(&session, &named) {
                        Some(How::Fail) => {
                            return Err(format!("{named}: a test has it fail"));
                        }
                        Some(How::Delay(wait)) => std::thread::sleep(wait),
                        Some(How::Hold(gate)) => gate.wait(),
                        None => {}
                    }
                    op(args)
                }),
            );
        }
        ops
    }

    /// What this call meets, counted.
    fn next(&self, session: &str, key: &str) -> Option<How> {
        let mut all = self.0.lock().expect("faults");
        let planted = all.get_mut(session)?.get_mut(key)?;
        match &mut planted.left {
            Some(0) => return None,
            Some(left) => *left -= 1,
            None => {}
        }
        Some(planted.how.clone())
    }

    /// Plants `planted` at `key`, or takes away what was. A call held at what was
    /// there before is let go.
    fn plant(&self, session: &str, key: &str, planted: Option<Planted>) {
        let mut all = self.0.lock().expect("faults");
        let mine = all.entry(session.to_string()).or_default();
        let was = match planted {
            Some(planted) => mine.insert(key.to_string(), planted),
            None => mine.remove(key),
        };
        if mine.is_empty() {
            all.remove(session);
        }
        if let Some(How::Hold(gate)) = was.map(|was| was.how) {
            gate.open();
        }
    }
}

/// **`POST /bench/fault?operation=KEY&how=HOW[&times=N]`** (a test's): what the
/// asking session's next calls of one operation meet. `fail`, `delay=MS` and
/// `hold` are met once, or `times` times (`times=every`, until it is set again);
/// `release` lets go what is held and plants nothing.
///
/// A value kept of a query that calls it is read again by its next reader, since a
/// kept one reaches no operation. A key that no component of the build imports is
/// refused: a fault that nothing can meet would pass a test for the wrong reason.
pub(crate) fn bench(server: &Server, session: &str, query: &str) -> Result<(), String> {
    let read = |k: &str| {
        query
            .split('&')
            .find_map(|p| p.strip_prefix(k)?.strip_prefix('='))
            .and_then(percent_decoded)
    };
    let key = read("operation").ok_or("`operation` names one, as `pw:tables/carts#get`")?;
    let importing: Vec<&str> = server
        .contracts
        .iter()
        // A predicate's own reads are not met (`Faults::met`), so none counts.
        .filter(|c| c.exports.iter().all(|e| e.kind != "predicate"))
        .filter(|c| c.imports.iter().any(|i| i.key() == key))
        .map(|c| c.component_id.as_str())
        .collect();
    if importing.is_empty() {
        return Err(format!("no component of this build calls `{key}`"));
    }
    let how = read("how").unwrap_or_default();
    let planted = match (how.as_str(), how.strip_prefix("delay=")) {
        ("release", _) => None,
        ("fail", _) => Some(How::Fail),
        ("hold", _) => Some(How::Hold(Arc::default())),
        (_, Some(ms)) => {
            let ms: u64 = ms.parse().map_err(|_| "`delay=` is milliseconds")?;
            if ms > LONGEST_MS {
                return Err(format!("`delay=` is at most {LONGEST_MS} milliseconds"));
            }
            Some(How::Delay(Duration::from_millis(ms)))
        }
        _ => return Err("`how` is `fail`, `delay=MS`, `hold` or `release`".into()),
    };
    let left = match read("times").as_deref() {
        None => Some(1),
        Some("every") => None,
        Some(times) => match times.parse() {
            Ok(0) | Err(_) => return Err("`times` is a number from 1, or `every`".into()),
            Ok(times) => Some(times),
        },
    };
    let reads_again = planted.is_some();
    server
        .faults
        .plant(session, &key, planted.map(|how| Planted { how, left }));
    if reads_again {
        for component in importing {
            server.queries.expire(component);
        }
    }
    Ok(())
}

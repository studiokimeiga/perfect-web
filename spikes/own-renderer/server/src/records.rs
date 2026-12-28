//! **What is kept of each press once it is answered** (ADR-0325, ADR-0460): a
//! record that its commit writes, so that the press sent again is answered and
//! not run again. It holds the answer, and of what was sent a digest alone.
//! Each is forgotten after a day, whether or not another press comes, and how
//! many there are is counted for the operator.

use crate::{Server, identity, production};

/// **How long a record answers a press sent again** (ADR-0325): a day, as
/// Stripe keeps an idempotency key at least 24 hours. One sent later than that
/// is a new request.
pub(crate) const KEPT_MS: u64 = 24 * 60 * 60 * 1000;

/// The most records one statement of a pass forgets, or takes the text out of,
/// and the most such statements of a pass.
const AT_ONCE: usize = 1_000;
const TIMES: usize = 10;

/// How long after a pass the next one comes, where that one left nothing to do.
const EVERY_MS: i64 = 60_000;

/// **How many records are told in the log**: some three presses a second for a
/// whole day. None is let go of for it, since its press could then run twice.
const MANY: u64 = 250_000;

/// How long before they are told again.
const TOLD_EVERY_MS: i64 = 60 * 60 * 1000;

/// What begins a digest, which no text that was sent does: that is JSON.
const DIGESTED: &str = "sha256:";

/// **What a press was sent with, as its record keeps it**: a digest, bound to
/// the record's key, so that one text sent twice is not seen to be one. It is
/// compared and never read. `pw_table_postgres` writes the same in SQL
/// (`PgTables::digest_interactions`).
pub(crate) fn sent_digest(key: &str, sent: &str) -> String {
    let bound = format!("{key}\u{1f}{sent}");
    DIGESTED.to_string() + &identity::session_field(identity::SENT_DOMAIN, &bound)
}

/// The same of what a record holds, which is the text itself where a host of
/// before ADR-0460 wrote it.
pub(crate) fn as_digest(key: &str, kept: String) -> String {
    if kept.starts_with(DIGESTED) {
        return kept;
    }
    sent_digest(key, &kept)
}

/// How many records there were when they were last counted, and when they are
/// next seen to and next told, on the host's clock.
#[derive(Default)]
pub(crate) struct Counted {
    pub(crate) rows: u64,
    due: i64,
    told: Option<i64>,
}

impl Counted {
    /// `rows` are there at `now`: what the log is told of it, if anything.
    fn found(&mut self, rows: u64, now: i64) -> Option<String> {
        self.rows = rows;
        let lately = |told: i64| now.saturating_sub(told) < TOLD_EVERY_MS;
        if rows <= MANY || self.told.is_some_and(lately) {
            return None;
        }
        self.told = Some(now);
        Some(format!(
            "{rows} records of commands' answers are kept, which is past {MANY}: each is kept a day"
        ))
    }
}

impl Server {
    /// **The records seen to**: those past their day forgotten, the text taken
    /// out of those that hold it, and all of them counted. A bounded part at a
    /// time, and once a minute where that was all there was.
    pub(crate) fn see_to_records(&self) {
        let now = self.now();
        if now < self.records.lock().expect("records").due {
            return;
        }
        let seen_to = self.records_seen_to(now);
        let mut counted = self.records.lock().expect("records");
        counted.due = now.saturating_add(EVERY_MS);
        match seen_to {
            Ok((rows, more)) => {
                if more {
                    counted.due = now;
                }
                if let Some(told) = counted.found(rows, now) {
                    production::say(&told);
                }
            }
            Err(why) => production::log("the records of commands' answers were not seen to", &why),
        }
    }

    /// How many records are left, and whether there is more to do at once.
    fn records_seen_to(&self, now: i64) -> Result<(u64, bool), String> {
        let before = u64::try_from(now).unwrap_or_default();
        let before = before.saturating_sub(KEPT_MS);
        let theirs = self.data.keeps_interactions();
        let more = in_parts(|| match theirs {
            true => self.data.forget_interactions(before, AT_ONCE),
            false => Ok(self.materializer.forget_interactions(before, AT_ONCE)),
        })?;
        if !theirs {
            return Ok((self.materializer.interactions(), more));
        }
        let (rows, texts) = self.data.count_interactions()?;
        let texts = texts > 0 && in_parts(|| self.data.digest_interactions(AT_ONCE))?;
        Ok((rows, more || texts))
    }
}

/// `part` done until one comes back less than full, or as often as may be:
/// whether there may be more.
fn in_parts(part: impl Fn() -> Result<u64, String>) -> Result<bool, String> {
    for _ in 0..TIMES {
        if part()? < AT_ONCE as u64 {
            return Ok(false);
        }
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn many_records_are_told_once_an_hour() {
        let mut counted = Counted::default();
        assert_eq!(counted.found(MANY, 0), None);
        let told = counted.found(MANY + 1, 1).expect("told");
        assert!(told.starts_with("250001 records"), "{told}");
        assert_eq!(counted.found(MANY + 2, TOLD_EVERY_MS), None);
        assert_eq!(counted.rows, MANY + 2, "and counted all the same");
        assert!(counted.found(MANY + 3, TOLD_EVERY_MS + 1).is_some());
    }

    #[test]
    fn one_text_sent_under_two_names_has_two_digests() {
        let one = sent_digest("press-1", "[]");
        assert_ne!(one, sent_digest("press-2", "[]"));
        assert_ne!(one, sent_digest("press-1", "[1]"));
        assert_eq!(as_digest("press-1", "[]".into()), one);
        assert_eq!(as_digest("press-1", one.clone()), one);
    }
}

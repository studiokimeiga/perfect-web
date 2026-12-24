//! Logical retries and physical commit evidence are different checks.
//! Both take the same live session and namespace locks as an initial call.
//! A recovery never executes the predicate or the body again.
use super::*;
use pw_host::tables::Caller;
use serde_json::json;
use sha2::{Digest, Sha256};

/// Server-owned deployment identity and receipt policy. The interaction is
/// the opaque logical request ID. The raw session cookie never enters here.
pub struct SubtreeDelivery<'a> {
    pub fence: Fence,
    pub deployment: &'a str,
    pub interaction: &'a str,
    pub now_ms: u64,
    pub since_ms: u64,
}

pub enum SubtreePreparation {
    /// A fresh attempt, still reversible until publication.
    Prepared(Box<PreparedSubtree>),
    /// A committed answer for the same request and current account.
    Replayed(i64),
}

/// Opaque evidence retained by the server across an uncertain COMMIT.
/// No answer or physical attempt identifier is sent to the browser here.
#[derive(Clone, PartialEq, Eq)]
pub struct SubtreeAttempt {
    key: String,
    sent: String,
    answer: String,
    at_ms: u64,
}

/// The interaction record is fixed before this handle leaves the adapter.
pub struct PreparedSubtree {
    change: Prepared,
    event: Option<Outboxed>,
    attempt: SubtreeAttempt,
    since_ms: u64,
    id: i64,
}

impl PreparedSubtree {
    pub fn attempt(&self) -> SubtreeAttempt {
        self.attempt.clone()
    }
    pub fn selected_id(&self) -> i64 {
        self.id
    }
    pub fn written(&self) -> &BTreeMap<String, u64> {
        self.change.written()
    }
    pub fn asset_plans(&self) -> Result<Vec<pw_host::assets::GenerationPlan>, Error> {
        self.change.asset_plans()
    }

    pub fn publish(self) -> Result<Committed, Error> {
        let r = self.attempt;
        self.change.publish_with(Records {
            interaction: Some(Interaction {
                key: &r.key,
                sent: &r.sent,
                answer: &r.answer,
                at_ms: r.at_ms,
                forget_before_ms: self.since_ms,
            }),
            outbox: self.event.as_slice(),
        })
    }
}

fn digest(value: Value) -> String {
    Sha256::digest(value.to_string())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

struct Bound {
    tx: Command,
    key: String,
    sent: String,
    since_ms: u64,
}

impl Bound {
    fn receipt(&self) -> Result<Option<SubtreeAttempt>, Error> {
        let tx = &self.tx;
        let mut state = tx.state.lock().map_err(|_| Error::StoragePoisoned)?;
        let conn = tx.inner.command_conn(&mut state)?;
        let rows = conn
            .query(
                &tx.inner.counters,
                &format!(
                    "SELECT sent, answer, at_ms FROM {} WHERE key = $1 AND at_ms >= $2",
                    tx.inner.names.qualified("pw_interactions")
                ),
                &[Box::new(self.key.clone()), Box::new(self.since_ms as i64)],
            )
            .map_err(database)?;
        Ok(rows.first().map(|r| SubtreeAttempt {
            key: self.key.clone(),
            sent: r.get(0),
            answer: r.get(1),
            at_ms: r.get::<_, i64>(2) as u64,
        }))
    }

    fn new_attempt(&self, id: i64, now_ms: u64) -> Result<SubtreeAttempt, Error> {
        let tx = &self.tx;
        let mut state = tx.state.lock().map_err(|_| Error::StoragePoisoned)?;
        let conn = tx.inner.command_conn(&mut state)?;
        let rows = conn
            .query(
                &tx.inner.counters,
                "SELECT pg_catalog.gen_random_uuid()::text",
                &[],
            )
            .map_err(database)?;
        let nonce: String = rows.first().ok_or(Error::StoragePoisoned)?.get(0);
        Ok(SubtreeAttempt {
            key: self.key.clone(),
            sent: self.sent.clone(),
            answer: encoded_answer(id, &nonce),
            at_ms: now_ms,
        })
    }
}

impl PgTables {
    fn bind_subtree<'a>(
        &'a self,
        request: &'a Subtree<'_>,
        delivery: SubtreeDelivery<'_>,
        deployment: Option<&SubtreeDeployment>,
    ) -> Result<(AdmittedSubtree<'a>, Bound), Error> {
        if self.inner.subtree_release.as_deref() != deployment.map(|d| d.identity.as_str()) {
            return Err(Error::Refused(
                "subtree release is not bound to this adapter".into(),
            ));
        }
        let plan = request.admit(&self.inner.host).map_err(Error::Input)?;
        let fence = delivery.fence;
        let account = fence
            .expected
            .as_ref()
            .filter(|session| session.issuer != "guest")
            .ok_or_else(|| Error::Refused("subtree requires an account session".into()))?;
        if fence.hash.len() != 32
            || !matches!(request.caller, Caller::User(user) if *user == account.user)
        {
            return Err(Error::Refused(
                "subtree caller differs from its session".into(),
            ));
        }
        if delivery.deployment.is_empty()
            || delivery.interaction.is_empty()
            || delivery.since_ms > delivery.now_ms
            || delivery.now_ms > i64::MAX as u64
        {
            return Err(Error::Input("invalid subtree receipt context".into()));
        }
        let key = format!(
            "subtree-v1:{}",
            digest(json!([
                fence.hash,
                request.contract.component_id,
                delivery.interaction
            ]))
        );
        let sent = digest(json!([
            "subtree-request-v1",
            key,
            delivery.deployment,
            request.approved,
            request.uploads,
            account.user,
            account.issuer,
            account.handle,
            account.name,
            account.epoch,
            request.id
        ]));
        // Preserve existing receipts for deployments without an event.
        let sent = match request.event {
            Some(name) => digest(json!(["subtree-event-v1", sent, name])),
            None => sent,
        };
        let tx = self.begin_fenced_for(fence, plan.work())?;
        Ok((
            plan,
            Bound {
                tx,
                key,
                sent,
                since_ms: delivery.since_ms,
            },
        ))
    }

    /// The fence is acquired before the writer turn. A live matched receipt
    /// answers before the predicate, since its original root is now absent.
    pub fn prepare_subtree(
        &self,
        request: &Subtree<'_>,
        delivery: SubtreeDelivery<'_>,
    ) -> Result<SubtreePreparation, Error> {
        self.prepare_for(request, delivery, None)
    }

    pub(super) fn prepare_for(
        &self,
        request: &Subtree<'_>,
        delivery: SubtreeDelivery<'_>,
        deployment: Option<&SubtreeDeployment>,
    ) -> Result<SubtreePreparation, Error> {
        let now = delivery.now_ms;
        let (plan, bound) = self.bind_subtree(request, delivery, deployment)?;
        if let Some(receipt) = bound.receipt()? {
            if receipt.sent != bound.sent {
                return Err(Error::Refused(
                    "subtree interaction belongs to another request".into(),
                ));
            }
            let decoded = serde_json::from_str::<(i64, String)>(&receipt.answer);
            if !decoded.is_ok_and(|(id, nonce)| {
                id == request.id
                    && valid_attempt(&nonce)
                    && encoded_answer(id, &nonce) == receipt.answer
            }) {
                return Err(Error::Refused("invalid subtree receipt".into()));
            }
            bound.tx.revalidate()?;
            return Ok(SubtreePreparation::Replayed(request.id));
        }
        let attempt = bound.new_attempt(request.id, now)?;
        let (change, event) = self.remove_tree(plan, bound.tx)?;
        Ok(SubtreePreparation::Prepared(Box::new(PreparedSubtree {
            change,
            event,
            attempt,
            since_ms: bound.since_ms,
            id: request.id,
        })))
    }

    /// Inspect a lost acknowledgement under fresh exclusion. None means
    /// unknown. Never use it as authorization to retry or collect bytes.
    pub fn confirm_subtree(
        &self,
        request: &Subtree<'_>,
        delivery: SubtreeDelivery<'_>,
        attempt: &SubtreeAttempt,
    ) -> Result<Option<i64>, Error> {
        self.confirm_for(request, delivery, attempt, None)
    }

    pub(super) fn confirm_for(
        &self,
        request: &Subtree<'_>,
        delivery: SubtreeDelivery<'_>,
        attempt: &SubtreeAttempt,
        deployment: Option<&SubtreeDeployment>,
    ) -> Result<Option<i64>, Error> {
        let (_, bound) = self.bind_subtree(request, delivery, deployment)?;
        if bound.key != attempt.key
            || bound.sent != attempt.sent
            || bound.receipt()?.as_ref() != Some(attempt)
        {
            return Ok(None);
        }
        bound.tx.revalidate()?;
        Ok(Some(request.id))
    }
}

// Use exactly the same serialization for publication and replay. Equivalent
// JSON with another byte representation is not the recorded answer.
fn encoded_answer(id: i64, nonce: &str) -> String {
    json!([id, nonce]).to_string()
}

// The stored marker is the canonical text of PostgreSQL's random UUID.
fn valid_attempt(s: &str) -> bool {
    s.len() == 36
        && s.bytes().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            14 => b == b'4',
            19 => matches!(b, b'8' | b'9' | b'a' | b'b'),
            _ => b.is_ascii_digit() || (b'a'..=b'f').contains(&b),
        })
}

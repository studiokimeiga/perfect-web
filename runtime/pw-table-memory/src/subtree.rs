//! The command owns the only writer turn through discovery and publication.
//! Neither the root request nor a child delete is an ordinary table import.
use super::*;
use pw_host::engine::{Subtree, Val};
use pw_materialize::{Event, Materializer};

#[derive(Debug, PartialEq, Eq)]
pub enum SubtreeFailure {
    Refused(String),
    OutcomeUnknown(String),
}

struct Staged {
    prepared: Prepared,
    answer: Vec<Val>,
    event: Option<(String, i64)>,
}

impl MemoryTables {
    /// Publish one authorized deletion to this host's local outbox. The
    /// host holds the session gate and rechecks the captured account at
    /// the publication boundary. No event-bearing Prepared escapes.
    pub fn publish_subtree(
        &self,
        request: &Subtree<'_>,
        records: &Materializer,
        current: impl FnOnce() -> Result<(), String>,
    ) -> Result<i64, SubtreeFailure> {
        use SubtreeFailure::{OutcomeUnknown, Refused};
        let Staged {
            mut prepared,
            event,
            ..
        } = self
            .stage_subtree(request)
            .map_err(|error| Refused(format!("{error:?}")))?;
        let (name, id) = event.ok_or_else(|| Refused("missing subtree event".into()))?;
        let event = Event {
            name,
            args: vec![id.to_string()],
        };
        // The working lease holds off writers and generation cleanup even
        // after row readers can see the new snapshot. A failed COMMIT
        // marks the adapter closed before the lease wakes those waiters.
        let mut held = None;
        let result = records.event_then(
            event,
            || {
                current()?;
                let working = self
                    .inner
                    .end_locked(prepared.command.id, true)
                    .map_err(|error| format!("publication failed: {error:?}"))?;
                prepared.command.ended = true;
                held = Some(working);
                Ok(())
            },
            |_| self.inner.mark_failed(),
        );
        match result {
            Ok(_) => {
                drop(held);
                self.inner.turn.notify_one();
                Ok(id)
            }
            Err(why) if held.is_some() => Err(OutcomeUnknown(why)),
            Err(why) => Err(Refused(why)),
        }
    }

    /// Prepare one approved command without exposing a mutable transaction.
    /// Dropping the prepared change undoes every removal.
    pub fn prepare_subtree(&self, request: &Subtree<'_>) -> Result<(Prepared, Vec<Val>), Error> {
        if request.event.is_some() {
            return Err(Error::Input(
                "a subtree event needs a transactional outbox".into(),
            ));
        }
        let staged = self.stage_subtree(request)?;
        Ok((staged.prepared, staged.answer))
    }

    fn stage_subtree(&self, request: &Subtree<'_>) -> Result<Staged, Error> {
        let plan = request.admit(&self.inner.host).map_err(Error::Input)?;
        let tx = self.begin_for(plan.work())?;
        let pw_host::engine::SubtreeInvocation {
            root,
            owner,
            id,
            answer,
            event,
        } = plan.invoke(&tx).map_err(Error::Input)?;
        let key = vec![Atom::Str(owner), Atom::Int(id)];
        let mut state = self.inner.active_command(tx.id)?;
        let Working { tables, open, .. } = &mut *state;
        let open = open.as_mut().ok_or(Error::Ended)?;
        if !tables[root.table()].rows.contains_key(&key) {
            return Err(Error::Input("subtree root denied".into()));
        }
        let shapes = &self.inner.shape.tables;
        let order = root.order(
            key,
            |child, fields, parent, limit| {
                let shape = &shapes[child];
                let data = &tables[child];
                let edge = shape
                    .references
                    .iter()
                    .position(|r| r.fields == fields)
                    .ok_or_else(|| Error::Schema("missing reverse lifetime index".into()))?;
                holding(&data.referring[edge], parent)
                    .take(limit)
                    .map(|key| {
                        let row = data.rows.get(key).ok_or(Error::StoragePoisoned)?;
                        if row_key(row, fields)? != *parent || row_key(row, &shape.key)? != *key {
                            return Err(Error::StoragePoisoned);
                        }
                        Ok(key.clone())
                    })
                    .collect()
            },
            |reason| Error::Input(reason.into()),
        )?;
        for (at, key) in order {
            let shape = &shapes[at];
            if !shape.assets.is_empty() && open.work != Work::Uploads {
                return Err(Error::Input("subtree requires upload work".into()));
            }
            let Set::Done(Some(before)) = tables[at].set(shape, &key, None)? else {
                return Err(Error::StoragePoisoned);
            };
            open.touched.insert((at, key), Some(before));
        }
        drop(state);
        Ok(Staged {
            prepared: tx.prepare()?,
            answer,
            event,
        })
    }
}

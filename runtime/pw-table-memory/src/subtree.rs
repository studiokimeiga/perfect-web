//! The command owns the only writer turn through discovery and publication.
//! Neither the root request nor a child delete is an ordinary table import.
use super::*;
use pw_host::engine::{Subtree, Val};

impl MemoryTables {
    /// Prepare one approved command without exposing a mutable transaction.
    /// Dropping the prepared change undoes every removal.
    pub fn prepare_subtree(&self, request: &Subtree<'_>) -> Result<(Prepared, Vec<Val>), Error> {
        if request.event.is_some() {
            return Err(Error::Input(
                "a subtree event needs a transactional outbox".into(),
            ));
        }
        let plan = request.admit(&self.inner.host).map_err(Error::Input)?;
        let tx = self.begin_for(plan.work())?;
        let pw_host::engine::SubtreeInvocation {
            root,
            owner,
            id,
            answer,
            ..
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
        Ok((tx.prepare()?, answer))
    }
}

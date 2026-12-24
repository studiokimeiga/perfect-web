//! A serializable staged subtree. All statements run on the command's
//! connection. No database cascade or guest-visible child operation.
use super::*;
use crate::shape::Atom;
use pw_host::engine::{AdmittedSubtree, Subtree};
use pw_host::tables::cascade::Root;

mod receipt;
pub use receipt::{PreparedSubtree, SubtreeAttempt, SubtreeDelivery, SubtreePreparation};

impl PgTables {
    // Only the receipt path can enter here, with the session and work class
    // already held. No caller can supply an unfenced command.
    fn remove_tree(
        &self,
        plan: AdmittedSubtree<'_>,
        tx: Command,
    ) -> Result<(Prepared, Option<Outboxed>), Error> {
        let pw_host::engine::SubtreeInvocation {
            root,
            owner,
            id,
            event,
            ..
        } = plan.invoke(&tx).map_err(|why| {
            // Keep a database conflict distinct from a predicate denial.
            tx.state
                .lock()
                .ok()
                .and_then(|open| open.failed.clone())
                .unwrap_or(Error::Input(why))
        })?;
        let key = vec![Atom::Str(owner), Atom::Int(id)];
        let mut open = tx.state.lock().map_err(|_| Error::StoragePoisoned)?;
        let inner = &self.inner;
        let conn = inner.command_conn(&mut open)?;
        if inner
            .subtree_rows(conn, root.table(), &key, Operation::Exists)?
            .is_empty()
        {
            return Err(Error::Input("subtree root denied".into()));
        }
        let order = inner.discover(conn, &root, &key)?;
        // Order locks by table and full primary key, independent of the
        // backend's scan order. The serializable transaction and deferred
        // references also protect against previously absent children.
        let mut locks = order.iter().collect::<Vec<_>>();
        locks.sort_unstable();
        for (at, key) in locks {
            inner.subtree_rows(conn, *at, key, Operation::Lock)?;
        }
        if inner.discover(conn, &root, &key)? != order {
            return Err(Error::Input("subtree membership changed".into()));
        }
        for (at, key) in order {
            if !inner.shape.tables[at].assets.is_empty() && open.lifetime.is_none() {
                return Err(Error::Input("subtree requires upload work".into()));
            }
            let conn = inner.command_conn(&mut open)?;
            let mut rows = inner.subtree_rows(conn, at, &key, Operation::Delete)?;
            let before = rows.pop().ok_or(Error::StoragePoisoned)?;
            open.touched.insert((at, key), (Some(before), None));
        }
        // Even a pure table deletion needs its exact attempt receipt.
        open.subtree = true;
        open.assets.receipt_required = true;
        drop(open);
        let event = event.map(|(name, value)| Outboxed {
            kind: OutboxKind::Event,
            name,
            values: vec![Value::from(value)],
        });
        Ok((tx.prepare()?, event))
    }
}

/// A seal applies only to a subtree. It writes at most one event, under
/// the adapter's outbox lock. An INSERT's RETURNING cannot see subsequent
/// deferred triggers. Inspect the newest two identity keys in this snapshot
/// to catch an extra event as well as a missing or rewritten event.
pub(super) fn verify_event(
    inner: &Inner,
    conn: &mut Conn,
    expected: &[Outboxed],
    returned: &[(i64, Outboxed)],
) -> Result<(), Error> {
    let fail = || Error::Refused("the exact subtree event was not kept".into());
    let (number, name, args) = match (expected, returned) {
        ([], []) => (0, String::new(), String::new()),
        ([event], [(number, kept)]) if event == kept && event.kind == OutboxKind::Event => (
            *number,
            event.name.clone(),
            Value::Array(event.values.clone()).to_string(),
        ),
        _ => return Err(fail()),
    };
    let sql = format!(
        "SELECT id=$1 AND kind='event' AND name=$2 AND args::text=$3 AND host=$4, \
         committed_in=pg_current_xact_id() FROM {} ORDER BY id DESC LIMIT 2",
        inner.names.qualified("pw_outbox")
    );
    let latest = conn
        .query(
            &inner.counters,
            &sql,
            &[
                Box::new(number),
                Box::new(name),
                Box::new(args),
                Box::new(inner.options.host.clone()),
            ],
        )
        .map_err(database)?;
    let ours = |row: &postgres::Row| row.get::<_, bool>(1);
    if latest.iter().filter(|row| ours(row)).count() != expected.len()
        || (!expected.is_empty() && !latest.first().is_some_and(|row| ours(row) && row.get(0)))
    {
        return Err(fail());
    }
    Ok(())
}

enum Operation<'a> {
    Exists,
    Children(&'a [String], usize),
    Lock,
    Delete,
}

impl Inner {
    fn discover(
        &self,
        conn: &mut Conn,
        root: &Root,
        key: &Key,
    ) -> Result<Vec<(usize, Key)>, Error> {
        root.order(
            key.clone(),
            |at, fields, parent, limit| {
                let table = &self.shape.tables[at];
                let rows =
                    self.subtree_rows(conn, at, parent, Operation::Children(fields, limit))?;
                let mut keys = rows
                    .iter()
                    .map(|row| row_key(row, &table.columns, &table.key))
                    .collect::<Result<Vec<_>, _>>()?;
                keys.sort_unstable();
                Ok(keys)
            },
            |reason| Error::Input(reason.into()),
        )
    }

    fn subtree_rows(
        &self,
        conn: &mut Conn,
        at: usize,
        key: &Key,
        op: Operation<'_>,
    ) -> Result<Vec<Row>, Error> {
        let table = &self.shape.tables[at];
        let name = self.names.qualified(&table.name);
        let columns = sql::row_list("t", table);
        let fields = match op {
            Operation::Children(fields, _) => {
                &table
                    .references
                    .iter()
                    .find(|r| r.fields.iter().map(|&i| &table.columns[i].name).eq(fields))
                    .ok_or_else(|| Error::Schema("missing lifetime key".into()))?
                    .fields
            }
            _ => &table.key,
        };
        let selector = sql::equal("t", table, fields, &[1, 2]);
        let params = fields
            .iter()
            .zip(key)
            .map(|(&i, a)| bind_atom(&table.columns[i], a))
            .collect::<Result<Vec<_>, _>>()?;
        let select = || format!("SELECT {columns} FROM {name} AS t WHERE {selector}");
        let sql = match op {
            Operation::Exists => select(),
            Operation::Children(_, limit) => format!("{} LIMIT {limit}", select()),
            Operation::Lock => format!("{} FOR UPDATE", select()),
            Operation::Delete => {
                format!("DELETE FROM {name} AS t WHERE {selector} RETURNING {columns}")
            }
        };
        let rows = conn
            .query(&self.counters, &sql, &params)
            .map_err(database)?;
        if matches!(op, Operation::Lock | Operation::Delete) && rows.len() != 1 {
            return Err(Error::Input("expected one subtree row".into()));
        }
        rows.iter()
            .map(|r| {
                let row = decode(table, r, 0)?;
                if row_key(&row, &table.columns, fields)? != *key {
                    return Err(Error::StoragePoisoned);
                }
                Ok(row)
            })
            .collect()
    }
}

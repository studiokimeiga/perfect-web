//! Common plan checks for the work preview and the trusted, single-root
//! execution path. A preview alone grants no execution authority.
use super::{ComponentContract, Granted, ImportKind, Manifest, Primitive, Table, Work};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
struct Parent {
    table: String,
    fields: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Lifetime {
    parent: Option<Parent>,
    dependents: Vec<String>,
    owner: String,
    bound: u64,
}

impl Lifetime {
    fn is_root(&self, table: &str) -> bool {
        self.parent.as_ref().is_none_or(|p| p.table == table)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Plan {
    component: String,
    abi_schema: String,
    export: crate::ComponentExport,
    imports: Vec<String>,
    root: String,
    writes: Vec<String>,
    readers: Vec<String>,
    rows: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Artifact {
    format: u32,
    manifest: Manifest,
    commands: Vec<Plan>,
}

/// Reconstruct reverse edges from child declarations, independently of the
/// compiler's parent-first walk. Check even the edges with no rows.
fn graph(manifest: &Manifest) -> Result<BTreeMap<&str, BTreeSet<&str>>, String> {
    let mut children = BTreeMap::<&str, BTreeSet<&str>>::new();
    let mut all = BTreeMap::new();
    for table in &manifest.tables {
        let Some(life) = &table.lifetime else {
            continue;
        };
        if table.source.is_none()
            || !table.public
            || table.owner.as_ref() != Some(&life.owner)
            || table.bounded != Some(life.bound)
            || life.bound == 0
            || table.key.first() != Some(&life.owner)
            || table
                .functions
                .iter()
                .any(|f| f.primitive.writes() && f.primitive != Primitive::Insert)
        {
            return Err("unsafe lifetime participant".into());
        }
        all.insert(table.name.as_str(), table);
        children.insert(table.name.as_str(), BTreeSet::new());
    }
    for (&name, table) in &all {
        let Some(link) = table
            .lifetime
            .as_ref()
            .and_then(|life| life.parent.as_ref())
        else {
            continue;
        };
        let parent = all
            .get(link.table.as_str())
            .ok_or("missing lifetime parent")?;
        let field = |t: &Table, key: &str| {
            t.fields
                .iter()
                .find(|f| f.name == key)
                .map(|f| f.stored.clone())
        };
        let recursive = name == link.table;
        if parent.source != table.source
            || link.fields.len() != parent.key.len()
            || !(recursive
                || table.key == link.fields
                || table.indexes.iter().any(|i| i.fields == link.fields))
            || link.fields.iter().zip(&parent.key).any(|(from, to)| {
                let (Some(a), Some(b)) = (field(table, from), field(parent, to)) else {
                    return true;
                };
                if recursive {
                    !matches!(a, super::Stored::Option(inner) if *inner == b)
                } else {
                    a != b
                }
            })
        {
            return Err("invalid indexed lifetime key".into());
        }
        children
            .get_mut(link.table.as_str())
            .ok_or("missing lifetime parent")?
            .insert(name);
    }
    let mut pending = vec![];
    for (&name, table) in &all {
        let life = table.lifetime.as_ref().ok_or("missing lifetime")?;
        let expected = &children[name];
        if expected.len() != life.dependents.len()
            || life
                .dependents
                .iter()
                .map(String::as_str)
                .collect::<BTreeSet<_>>()
                != *expected
        {
            return Err("lifetime endpoints disagree".into());
        }
        if life.is_root(name) {
            if expected.is_empty() {
                return Err("empty cascade root".into());
            }
            pending.push(name);
        }
    }
    let mut seen = BTreeSet::new();
    while let Some(name) = pending.pop() {
        if !seen.insert(name) {
            return Err("repeated lifetime path".into());
        }
        pending.extend(
            children[name]
                .iter()
                .copied()
                .filter(|child| *child != name),
        );
    }
    if seen.len() != all.len() || all.is_empty() {
        return Err("cyclic or absent lifetime graph".into());
    }
    Ok(children)
}

/// `approved` must come from the deployment, independent of the candidate.
/// Compare the whole versioned artifact, including key types and asset bindings.
/// A matching schema hash on its own is insufficient.
pub fn preview_work(
    approved: &str,
    candidate: &str,
    uploads: &str,
    contract: &ComponentContract,
    granted: &Granted,
    actual: &[String],
) -> Result<Work, String> {
    checked(approved, candidate, uploads, contract, granted, actual).map(|p| p.0)
}

fn checked(
    approved: &str,
    candidate: &str,
    uploads: &str,
    contract: &ComponentContract,
    granted: &Granted,
    actual: &[String],
) -> Result<(Work, Manifest, String, u64), String> {
    if candidate != approved {
        return Err("unapproved cascade artifact".into());
    }
    let deployment = reviewed(candidate, uploads, contract, actual)?;
    if required_grants(&deployment.2)
        .iter()
        .any(|cap| granted.handle(cap).is_none())
    {
        return Err("incorrect cascade grants".into());
    }
    Ok(deployment)
}

fn required_grants(root: &str) -> [String; 2] {
    [
        format!("database.write<{root}>"),
        format!("database.cascade<{root}>"),
    ]
}

/// A peer consuming events may never invoke this command. Check the full
/// write set against the schema and the executable before that peer opens
/// its cursor. This grants no permission to execute.
pub fn validate_deployment(
    artifact: &str,
    uploads: &str,
    contract: &ComponentContract,
    actual: &[String],
) -> Result<(), String> {
    reviewed(artifact, uploads, contract, actual).map(|_| ())
}

fn reviewed(
    artifact: &str,
    uploads: &str,
    contract: &ComponentContract,
    actual: &[String],
) -> Result<(Work, Manifest, String, u64), String> {
    let Artifact {
        format,
        manifest,
        commands,
    } = serde_json::from_str(artifact).map_err(|e| format!("cascade artifact: {e}"))?;
    if format != 2 {
        return Err("unknown cascade format".into());
    }
    manifest.whole()?;
    let manifest = manifest.with_uploads(uploads)?;
    let children = graph(&manifest)?;
    let mut plans = BTreeMap::new();
    for plan in &commands {
        if plan.readers.iter().any(String::is_empty)
            || !plan.readers.windows(2).all(|w| w[0] < w[1])
        {
            return Err("invalid cascade reader list".into());
        }
        if plans.insert(&plan.component, plan).is_some() {
            return Err("duplicate command plan".into());
        }
        if !manifest
            .tables
            .iter()
            .any(|t| t.name == plan.root && t.lifetime.as_ref().is_some_and(|l| l.is_root(&t.name)))
        {
            return Err("invalid cascade root".into());
        }
        let mut pending = vec![plan.root.as_str()];
        let mut writes = BTreeSet::new();
        let mut rows = 0u64;
        while let Some(name) = pending.pop() {
            writes.insert(name);
            let bound = manifest
                .tables
                .iter()
                .find(|t| t.name == name)
                .and_then(|t| t.bounded)
                .ok_or("unbounded cascade")?;
            rows = rows
                .checked_add(bound)
                .ok_or("cascade row bound overflow")?;
            pending.extend(
                children[name]
                    .iter()
                    .copied()
                    .filter(|child| *child != name),
            );
        }
        if !writes
            .into_iter()
            .eq(plan.writes.iter().map(String::as_str))
            || rows != plan.rows
        {
            return Err("incorrect cascade write set or bound".into());
        }
    }
    let plan = plans
        .get(&contract.component_id)
        .ok_or("missing cascade plan")?;
    let [export] = contract.exports.as_slice() else {
        return Err("requires one command".into());
    };
    if contract.abi_schema != plan.abi_schema
        || export.kind != "command"
        || export.component.as_ref().is_none_or(|e| {
            e != &plan.export
                || e.invoked_by.is_some()
                || !e.authorization.iter().any(|a| {
                    a.predicate == "SignedIn" && a.component.is_none() && a.arguments.is_empty()
                })
                || !e.authorization.iter().any(|a| a.component.is_some())
        })
    {
        return Err("wrong cascade command or authorization".into());
    }
    let root = &plan.root;
    let key = format!("pw:tables/{}#delete-subtree", super::wit_name(root));
    let required = required_grants(root);
    let capabilities = contract
        .required_capabilities
        .iter()
        .map(|c| c.name())
        .filter(|c| c.starts_with("database."))
        .collect::<BTreeSet<_>>();
    if capabilities != BTreeSet::from(required.clone()) {
        return Err("incorrect cascade grants".into());
    }
    let mut table_imports = contract
        .imports
        .iter()
        .filter(|i| i.interface.starts_with("pw:tables/"));
    let listed = plan.imports.iter().collect::<BTreeSet<_>>();
    if listed.len() != plan.imports.len()
        || actual.len() != listed.len()
        || actual.iter().collect::<BTreeSet<_>>() != listed
        || table_imports.next().is_none_or(|i| {
            i.key() != key
                || i.kind != ImportKind::HostCapability
                || !required.contains(&i.capability)
        })
        || table_imports.next().is_some()
        || !actual
            .iter()
            .filter(|s| s.starts_with("pw:tables/"))
            .eq([&key])
        || !actual
            .iter()
            .all(|s| contract.imports.iter().any(|i| i.key() == *s))
    {
        return Err("incorrect cascade imports".into());
    }
    let work = if manifest
        .tables
        .iter()
        .any(|t| plan.writes.contains(&t.name) && !t.assets.is_empty())
    {
        Work::Uploads
    } else {
        manifest.work(actual.iter().map(String::as_str))
    };
    Ok((work, manifest, root.clone(), plan.rows))
}

impl Manifest {
    /// Trusted adapters only. The server's ordinary loader still refuses
    /// format 2. This checks storage constraints, never a cascade grant.
    pub fn for_lifetime_tables(text: &str) -> Result<Self, String> {
        let manifest: Manifest =
            serde_json::from_str(text).map_err(|e| format!("tables.json: {e}"))?;
        manifest.whole()?;
        graph(&manifest)?;
        for table in manifest.tables.iter().filter(|t| t.lifetime.is_some()) {
            if table.key.len() != 2
                || !table.fields.iter().any(|f| {
                    f.name == table.key[1] && matches!(f.stored, super::Stored::Int { .. })
                })
            {
                return Err("lifetime inserts require an owner and integer key".into());
            }
            // An independent row needs a fresh ID. It cannot also name
            // its parent's spent ID in the very same field.
            if let Some(parent) = table
                .lifetime
                .as_ref()
                .and_then(|life| life.parent.as_ref())
                && parent.fields != table.key
                && parent.fields.get(1) == table.key.get(1)
            {
                return Err("use a separate ID or share the full parent identity".into());
            }
        }
        Ok(manifest)
    }

    /// Reservations are local to a single writer. Ordinary programs retain
    /// no issued numbers in the command.
    pub fn lifetime_ids(&self) -> Option<LifetimeIds> {
        self.tables
            .iter()
            .any(|t| t.lifetime.is_some())
            .then(LifetimeIds::default)
    }
}

/// The allocator spends a positive ID outside the transaction. This set
/// permits one use inside the transaction that obtained it. A seed instead
/// records its negative IDs here until the one-time marker is published.
#[derive(Default)]
pub struct LifetimeIds {
    ids: BTreeSet<i64>,
    seed: bool,
}

impl LifetimeIds {
    pub fn begin_seed(&mut self) {
        self.seed = true;
    }

    pub fn issued(&mut self, id: i64) {
        self.ids.insert(id);
    }

    /// Called under the adapter's command lock, before any change. A failed
    /// check aborts the command. Composite parent keys are checked at prepare.
    pub fn claim(
        &mut self,
        manifest: &Manifest,
        name: &str,
        args: &[serde_json::Value],
    ) -> Result<(), String> {
        let table = manifest
            .tables
            .iter()
            .find(|t| t.name == name)
            .ok_or("unknown lifetime table")?;
        let Some(life) = &table.lifetime else {
            return Ok(());
        };
        let [row] = args else {
            return Err("lifetime insert expects one row".into());
        };
        let id = row
            .get(table.key.get(1).ok_or("missing lifetime ID field")?)
            .and_then(serde_json::Value::as_i64)
            .ok_or("lifetime insert requires an integer ID")?;
        if let Some(parent) = &life.parent
            && parent.table == name
        {
            // Rank the edge by reservation, never by insertion order.
            // Negative seeds run from -1 down. Every seed precedes G1.
            let [owner, post] = parent.fields.as_slice() else {
                return Err("invalid lifetime parent fields".into());
            };
            match (row.get(owner), row.get(post)) {
                (Some(serde_json::Value::Null), Some(serde_json::Value::Null)) => {}
                (Some(serde_json::Value::String(_)), Some(value))
                    if value.as_i64().is_some_and(|prior| {
                        (id > 0 && prior != 0 && prior < id) || (id < 0 && prior < 0 && prior > id)
                    }) => {}
                _ => {
                    return Err("reply requires a complete, earlier parent key or no parent".into());
                }
            }
        }
        // An extension has no independent identity. Its entire key must
        // exist on the parent and neither table allows a replacement.
        if life.parent.as_ref().is_some_and(|p| p.fields == table.key) {
            return Ok(());
        }
        if self.seed {
            if id >= 0 || !self.ids.insert(id) {
                return Err("seed requires a distinct negative lifetime ID".into());
            }
        } else if id <= 0 || !self.ids.remove(&id) {
            return Err("insert requires a fresh lifetime ID from this command".into());
        }
        Ok(())
    }
}

/// The adapter and its manifest use the same table order. Only a completed
/// invocation can hand a root to an adapter. There is no public write by key.
#[cfg(feature = "engine")]
pub struct Root {
    at: usize,
    edges: BTreeMap<usize, Vec<(usize, Vec<String>, usize)>>,
    bounds: super::cascade::Bounds,
}

#[cfg(feature = "engine")]
impl Root {
    pub fn table(&self) -> usize {
        self.at
    }

    /// Read exact children at the declared index, one more than its bound
    /// at most. The callback reads the same transaction for the entire walk.
    pub fn order<K: Ord + Clone, E>(
        &self,
        key: K,
        mut lookup: impl FnMut(usize, &[String], &K, usize) -> Result<Vec<K>, E>,
        failure: impl Fn(&'static str) -> E,
    ) -> Result<Vec<(usize, K)>, E> {
        super::cascade::walk(
            (self.at, key),
            self.bounds,
            |(at, parent)| {
                let mut next = Vec::new();
                for (child, fields, bound) in self.edges.get(at).into_iter().flatten() {
                    let keys = lookup(*child, fields, parent, bound.saturating_add(1))?;
                    if keys.len() > *bound {
                        return Err(failure("cascade edge exceeds its table bound"));
                    }
                    next.extend(keys.into_iter().map(|k| (*child, k)));
                }
                Ok(next)
            },
            &failure,
        )
    }
}

/// Private view for the engine to type-check the root request like an
/// owner-keyed delete. Never install it in an adapter or expose it to a caller.
#[cfg(feature = "engine")]
pub(crate) fn binding(
    request: &crate::engine::Subtree<'_>,
    actual: &Manifest,
) -> Result<(Work, Manifest, String, Root), String> {
    let (work, mut manifest, root, rows) = checked(
        request.approved,
        request.candidate,
        request.uploads,
        request.contract,
        request.granted,
        &request.command.imports(),
    )?;
    if actual.uploads.is_none()
        && manifest
            .uploads()
            .is_some_and(|m| m.declarations().next().is_none())
    {
        manifest.uploads = None;
    }
    if &manifest != actual || manifest.hash.is_none() {
        return Err("cascade plan differs from the open adapter".into());
    }
    let index = |name: &str| {
        manifest
            .tables
            .iter()
            .position(|t| t.name == name)
            .ok_or("unknown cascade table")
    };
    let at = index(&root)?;
    let mut edges = BTreeMap::<_, Vec<_>>::new();
    for (child, table) in manifest.tables.iter().enumerate() {
        let Some(life) = &table.lifetime else {
            continue;
        };
        if let Some(parent) = &life.parent {
            let bound = usize::try_from(life.bound).map_err(|_| "cascade edge bound overflow")?;
            edges.entry(index(&parent.table)?).or_default().push((
                child,
                parent.fields.clone(),
                bound,
            ));
        }
    }
    let rows = usize::try_from(rows).map_err(|_| "cascade row bound overflow")?;
    let bounds = super::cascade::Bounds {
        rows,
        // Each step consumes a distinct row, possibly in the same table.
        depth: rows - 1,
        children: rows - 1,
    };
    let table = &mut manifest.tables[at];
    let import = format!("{}#delete-subtree", table.interface);
    table.functions.push(super::Function {
        name: "delete_subtree".into(),
        relation: None,
        import: import.clone(),
        primitive: Primitive::Delete,
        effect: "write".into(),
        by: table.key.clone(),
        sorted_by: Vec::new(),
        reader: table.owner.clone(),
    });
    Ok((work, manifest, import, Root { at, edges, bounds }))
}

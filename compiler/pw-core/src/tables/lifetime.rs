//! ADR-0441. Resolve each lifetime edge at both ends before projecting
//! possible deletes. No ordinary reference confers deletion authority.
use super::*;

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Parent {
    pub table: String,
    pub fields: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Lifetime {
    pub parent: Option<Parent>,
    pub dependents: Vec<String>,
    pub owner: String,
    pub bound: u64,
}

pub(super) fn parent(value: &str) -> Result<Parent, String> {
    if let Some((fields, table)) = value.rsplit_once(" in ")
        && is_name(table.trim())
    {
        return Ok(Parent {
            table: table.trim().into(),
            fields: names(fields.trim())?,
        });
    }
    Err("is written `lifetime <fields> in <parent table>`".into())
}

impl Table {
    pub(super) fn participates(&self) -> bool {
        self.parent.is_some() || self.dependents.is_some()
    }

    pub(super) fn lifetime(&self) -> Option<Lifetime> {
        self.participates().then(|| Lifetime {
            parent: self.parent.as_ref().map(|p| p.value.clone()),
            dependents: self
                .dependents
                .as_ref()
                .map(|d| d.value.clone())
                .unwrap_or_default(),
            owner: self.owner_field().unwrap_or_default().into(),
            bound: self.bounded.as_ref().map_or(0, |n| n.value),
        })
    }
}

pub(super) fn check(
    hirs: &[&Hir],
    unit: usize,
    ws: &Workspace,
    sigs: &Signatures,
    t: &Table,
) -> Option<Diagnostic> {
    if !t.participates() {
        return None;
    }
    let bad = |span: &Span, why: &str| {
        malformed(
            format!("lifetime of `{}` {why}", t.name),
            span.clone(),
            vec![],
            "use a bounded public owned table and an indexed full key in one serializable source"
                .into(),
        )
    };
    if !t.public || t.owner.is_none() || t.bounded.as_ref().is_none_or(|b| b.value == 0) {
        return Some(bad(&t.span, "requires a bounded public owned table"));
    }
    let source = source_of(hirs, &t.name);
    if !crate::check::source_clauses(hirs)
        .iter()
        .any(|s| Some(&s.name) == source.as_ref() && s.transactions == "serializable")
    {
        return Some(bad(&t.span, "requires a serializable source"));
    }
    // The source names both modules. Requiring them to import one another
    // would force an import cycle even for a single edge.
    let tables = every(hirs)
        .into_iter()
        .filter(|(_, table)| source_of(hirs, &table.name) == source)
        .map(|(u, table)| (table.name.clone(), (u, table)))
        .collect::<BTreeMap<_, _>>();
    if let Some(children) = &t.dependents {
        for name in &children.value {
            if tables
                .get(name)
                .and_then(|(_, child)| child.parent.as_ref())
                .is_none_or(|p| p.value.table != t.name)
            {
                return Some(bad(
                    &children.span,
                    "requires a matching child declaration in the same source",
                ));
            }
        }
    }
    let link = t.parent.as_ref()?;
    let fail = |why| bad(&link.span, why);
    let Some((other_unit, other)) = tables.get(&link.value.table) else {
        return Some(fail("names no parent in the same source"));
    };
    if other
        .dependents
        .as_ref()
        .is_none_or(|d| !d.value.contains(&t.name))
    {
        return Some(fail("is not accepted by the parent"));
    }
    let field = |u: usize, table: &Table, name: &str| {
        let row = table.row.as_ref()?;
        let Resolution::Local(def) = ws.resolve_in(u, Namespace::Type, &row.value) else {
            return None;
        };
        sigs.type_decl(def)?
            .record
            .as_ref()?
            .iter()
            .find(|(n, _)| n == name)?
            .1
            .resolved()
    };
    let fields = &link.value.fields;
    let recursive = other.name == t.name;
    if recursive
        && t.key.as_ref().is_none_or(|key| {
            key.value.len() != 2
                || !field(unit, t, &key.value[1])
                    .is_some_and(|ty| matches!(stored(sigs, ty), Stored::Int { .. }))
        })
    {
        return Some(fail("requires an owner and integer key"));
    }
    if other.key.as_ref().is_none_or(|key| {
        key.value.len() != fields.len()
            || fields.iter().zip(&key.value).any(|(from, to)| {
                let (Some(a), Some(b)) = (field(unit, t, from), field(*other_unit, other, to))
                else {
                    return true;
                };
                if recursive {
                    a.as_builtin() != Some(crate::resolved::Builtin::Option)
                        || a.args().first().is_none_or(|inner| !inner.same_as(b))
                } else {
                    !a.same_as(b)
                }
            })
    }) {
        return Some(fail(if recursive {
            "requires optional fields for the full parent key in order and type"
        } else {
            "must match the full parent key in order and type"
        }));
    }
    // Only the adapter can read the reverse index of a self-link.
    if !recursive
        && t.key.as_ref().is_none_or(|k| k.value != *fields)
        && !t.indexes.iter().any(|i| i.value.fields == *fields)
    {
        return Some(fail("requires a reverse index on the complete parent key"));
    }
    let mut seen = BTreeSet::new();
    let mut next = Some(t);
    while let Some(table) = next {
        if !seen.insert(&table.name) {
            return Some(fail("requires an acyclic chain of mandatory parents"));
        }
        next = table
            .parent
            .as_ref()
            .filter(|p| p.value.table != table.name)
            .and_then(|p| tables.get(&p.value.table))
            .map(|(_, t)| t);
    }
    None
}

/// The schema holds the exact edges. A command names its one root and the
/// complete set of tables it could remove rows from, even on an empty source.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CascadePlan {
    pub component: String,
    pub abi_schema: String,
    pub export: crate::contract::ComponentExport,
    pub imports: Vec<String>,
    pub root: String,
    pub writes: Vec<String>,
    pub rows: u64,
    pub readers: Vec<String>,
}

pub(crate) fn plans(
    tables: &TablesJson,
    components: &[(String, crate::backend::component::Built)],
    checked: &crate::backend::lower::Checked<'_>,
    graph: &crate::graph::Graph,
) -> Result<Vec<CascadePlan>, String> {
    use crate::backend::component::Built;
    let mut plans = vec![];
    let by_name = tables
        .tables
        .iter()
        .filter_map(|t| Some((t.schema.name.as_str(), t.schema.lifetime.as_ref()?)))
        .collect::<BTreeMap<_, _>>();
    if by_name.is_empty() {
        return Ok(plans);
    }
    for (id, artifact) in components {
        let Built::Component { compiled, .. } = artifact else {
            continue;
        };
        let imports = &compiled.component.imports;
        let mut roots = imports
            .iter()
            .filter(|s| s.starts_with("pw:tables/") && s.ends_with("#delete-subtree"));
        let Some(key) = roots.next() else {
            continue;
        };
        let contract = &compiled.contract;
        let Some((&root, _)) = by_name.iter().find(|(name, life)| {
            life.parent.as_ref().is_none_or(|p| p.table == **name)
                && import_of(name, "delete_subtree") == *key
        }) else {
            return Err(format!("{id} imports an undeclared cascade root"));
        };
        if roots.next().is_some()
            || imports
                .iter()
                .any(|s| s.starts_with("pw:tables/") && s != key)
        {
            return Err(format!("{id} needs exactly one subtree operation"));
        }
        let [export] = contract.exports.as_slice() else {
            return Err(format!("{id} needs one export"));
        };
        let e = export.component.as_ref().ok_or("missing command export")?;
        if export.kind != "command"
            || e.invoked_by.is_some()
            || !e.authorization.iter().any(|a| {
                a.predicate == "SignedIn" && a.arguments.is_empty() && a.component.is_none()
            })
            || !e.authorization.iter().any(|a| a.component.is_some())
        {
            return Err(format!(
                "{id} needs a signed-in command with a compiled predicate"
            ));
        }
        let mut writes = BTreeSet::new();
        let mut pending = vec![root];
        let mut rows = 0u64;
        while let Some(name) = pending.pop() {
            if !writes.insert(name.to_string()) {
                return Err(format!("{id} repeats a lifetime edge"));
            }
            let life = by_name.get(name).ok_or("missing lifetime declaration")?;
            rows = rows
                .checked_add(life.bound)
                .ok_or("cascade row bound overflow")?;
            pending.extend(
                life.dependents
                    .iter()
                    .map(String::as_str)
                    .filter(|child| *child != name),
            );
        }
        // Some resources (notably subscriptions) have no executable
        // contract. Keep the checked program's reads in the approved plan.
        let mut readers = BTreeSet::new();
        for (unit, hir) in checked.context().hirs.iter().enumerate() {
            for (decl, d) in hir.all_decls() {
                if matches!(
                    d.kind,
                    DeclKind::Query
                        | DeclKind::Subscription
                        | DeclKind::Resource
                        | DeclKind::Materialize
                ) && checked
                    .inference
                    .effective_effects(unit, hir, decl)
                    .iter()
                    .filter_map(|e| crate::effects::database_domain(e, "read"))
                    .any(|t| writes.contains(t))
                {
                    readers.insert(crate::graph::path_of(hir, decl));
                }
            }
        }
        let mut plan = CascadePlan {
            component: id.clone(),
            abi_schema: contract.abi_schema.clone(),
            export: e.clone(),
            imports: imports.clone(),
            root: root.into(),
            writes: writes.into_iter().collect(),
            rows,
            readers: readers.into_iter().collect(),
        };
        plan.readers = plan.affected(graph, checked.context().contracts);
        plan.check_listeners(graph, contract)?;
        plans.push(plan);
    }
    Ok(plans)
}

impl CascadePlan {
    /// Include component dependencies and compiled guards as well as
    /// materializations built from affected resources. No page or predicate
    /// is itself a query cache entry.
    fn affected(
        &self,
        graph: &crate::graph::Graph,
        contracts: &[crate::contract::ComponentContract],
    ) -> Vec<String> {
        use crate::contract::ImportKind;
        use crate::graph::{EdgeKind, NodeKind};
        let interfaces = self
            .writes
            .iter()
            .map(|t| interface_of(t))
            .collect::<BTreeSet<_>>();
        let mut pending = self.readers.iter().map(String::as_str).collect::<Vec<_>>();
        let mut used_by = BTreeMap::<&str, Vec<&str>>::new();
        let mut cached = BTreeSet::new();
        for c in contracts {
            let id = c.component_id.as_str();
            if c.imports.iter().any(|i| interfaces.contains(&i.interface))
                || c.required_capabilities.iter().any(|cap| {
                    cap.family == "database"
                        && cap.operation == "read"
                        && cap
                            .argument
                            .as_ref()
                            .is_none_or(|t| self.writes.contains(t))
                })
            {
                pending.push(id);
            }
            for import in &c.imports {
                if import.kind == ImportKind::Component
                    && let Some(target) = import.interface.strip_prefix("pw:app/")
                {
                    used_by.entry(target).or_default().push(id);
                }
                if let Some(target) = &import.reads {
                    used_by.entry(target).or_default().push(id);
                }
            }
            for export in &c.exports {
                if matches!(export.kind.as_str(), "query" | "materialization") {
                    cached.insert(id);
                }
                if let Some(component) = &export.component {
                    for guard in component
                        .authorization
                        .iter()
                        .filter_map(|a| a.component.as_deref())
                    {
                        used_by.entry(guard).or_default().push(id);
                    }
                }
            }
        }
        for node in &graph.nodes {
            if matches!(
                node.kind,
                NodeKind::Resource { .. } | NodeKind::Materialization { .. }
            ) {
                cached.insert(&node.path);
            }
        }
        for edge in &graph.edges {
            if edge.kind == EdgeKind::Reads {
                used_by.entry(&edge.to).or_default().push(&edge.from);
            }
        }
        let mut seen = BTreeSet::new();
        while let Some(id) = pending.pop() {
            if seen.insert(id)
                && let Some(users) = used_by.get(id)
            {
                pending.extend(users.iter().copied());
            }
        }
        seen.intersection(&cached).map(|s| s.to_string()).collect()
    }

    /// A query cache drops entries via its own listener (ADR-0256).
    /// Materializations additionally follow reads (ADR-0102). A listener
    /// keyed by the root cannot prove coverage of a child's keys.
    pub fn check_invalidation(
        &self,
        graph: &crate::graph::Graph,
        contracts: &[crate::contract::ComponentContract],
    ) -> Result<(), String> {
        if self.affected(graph, contracts) != self.readers {
            return Err("incomplete cascade reader list".into());
        }
        let command = contracts
            .iter()
            .find(|c| c.component_id == self.component)
            .ok_or("missing cascade command contract")?;
        self.check_listeners(graph, command)
    }

    fn check_listeners(
        &self,
        graph: &crate::graph::Graph,
        command: &crate::contract::ComponentContract,
    ) -> Result<(), String> {
        use crate::graph::{EdgeKind, NodeKind};
        let nodes = graph
            .nodes
            .iter()
            .map(|n| (n.path.as_str(), n))
            .collect::<BTreeMap<_, _>>();
        let kind = |id: &str| nodes.get(id).map(|n| &n.kind);
        if !graph.dangling.is_empty()
            || nodes.len() != graph.nodes.len()
            || !matches!(kind(&self.component), Some(NodeKind::Command))
        {
            return Err("invalid cascade resource graph".into());
        }
        let mut events = command.imports.iter().filter_map(|i| i.event.as_deref());
        let event = events.next();
        let emitted = graph
            .edges
            .iter()
            .filter(|e| e.from == self.component && e.kind == EdgeKind::Emits)
            .map(|e| e.to.as_str());
        let valid_event = |id: &str| {
            nodes
                .get(id)
                .is_some_and(|n| n.kind == NodeKind::Event && n.params.len() == 1)
        };
        if events.next().is_some() || !emitted.eq(event) || !event.is_none_or(valid_event) {
            return Err("incorrect cascade event graph".into());
        }
        let mut broad = graph.clone();
        // Only a listener can start propagation. A malformed "reads"
        // edge to the event itself would otherwise appear to reach a
        // fragment that the materializer cannot regenerate.
        let resource = |id: &str| {
            matches!(
                kind(id),
                Some(NodeKind::Resource { .. } | NodeKind::Materialization { .. })
            )
        };
        broad.edges.retain(|e| match e.kind {
            EdgeKind::InvalidatedBy => {
                e.key == ["_"]
                    && Some(e.to.as_str()) == event
                    && resource(&e.from)
                    && nodes
                        .get(e.from.as_str())
                        .is_some_and(|n| !n.params.iter().any(|p| p == "_"))
            }
            EdgeKind::Reads => {
                resource(&e.to) && matches!(kind(&e.from), Some(NodeKind::Materialization { .. }))
            }
            _ => false,
        });
        let reached = event.map(|id| broad.affected_by(id)).unwrap_or_default();
        for id in &self.readers {
            if !reached.contains(id) {
                return Err(format!(
                    "{} needs broad invalidation for {id}",
                    self.component
                ));
            }
        }
        Ok(())
    }
}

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
    if other.key.as_ref().is_none_or(|key| {
        key.value.len() != fields.len()
            || fields.iter().zip(&key.value).any(|(from, to)| {
                !matches!((field(unit, t, from), field(*other_unit, other, to)),
                (Some(a), Some(b)) if a.same_as(b))
            })
    }) {
        return Some(fail("must match the full parent key in order and type"));
    }
    if t.key.as_ref().is_none_or(|k| k.value != *fields)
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
            .and_then(|p| tables.get(&p.value.table))
            .map(|(_, t)| t);
    }
    None
}

/// The schema holds the exact edges. A command names its one root and the
/// complete set of tables it could remove rows from, even on an empty source.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct CascadePlan {
    pub component: String,
    pub abi_schema: String,
    pub export: crate::contract::ComponentExport,
    pub imports: Vec<String>,
    pub root: String,
    pub writes: Vec<String>,
    pub rows: u64,
}

pub(crate) fn plans(
    tables: &TablesJson,
    components: &[(String, crate::backend::component::Built)],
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
            life.parent.is_none() && import_of(name, "delete_subtree") == *key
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
            pending.extend(life.dependents.iter().map(String::as_str));
        }
        plans.push(CascadePlan {
            component: id.clone(),
            abi_schema: contract.abi_schema.clone(),
            export: e.clone(),
            imports: imports.clone(),
            root: root.into(),
            writes: writes.into_iter().collect(),
            rows,
        });
    }
    Ok(plans)
}

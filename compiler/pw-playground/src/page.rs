//! **The page a server first sends**, drawn from what the program says and
//! what only a server has.
//!
//! A page shows three kinds of value, and each comes from one place. A
//! signal's is the first value the program gives it. A query's answer, and
//! whether a predicate holds for the reader, are `given`, by the name the
//! page reads them by: no server is asked here. And what the page works out
//! from those, `String.length(draft)`, is worked out: the compiler compiles
//! each into a function (ADR-0226), and it is that function that is run, as a
//! server runs it. So a value that is given is never one the program decides,
//! and a program that is changed is drawn as it now is. A page that needs a
//! value no one has is not drawn.

use std::collections::BTreeMap;

use pw_core::backend::component::{self, Built};
use pw_core::build::Build;
use pw_core::page_values::{PageValues, Step};
use pw_render::ir::{Chunk, Part};
use serde::Serialize;
use serde_json::Value as Json;
use wit_parser::{Resolve, Type, TypeDefKind};

/// **One function to run**: its module, which imports nothing and exports
/// it; each argument, with its type; and the type of what it answers. An
/// `Int` is written as its digits, here and in the answer, since it may be
/// more than a JavaScript number holds.
#[derive(Debug, Serialize)]
pub struct Call<'b> {
    #[serde(skip)]
    pub module: &'b [u8],
    pub args: Vec<(Kind, Json)>,
    pub result: Kind,
}

/// The types a function is run with: what it takes, a record being its
/// fields, and what it answers. One that takes or answers another, a list,
/// is not run, and its page is not drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Kind {
    Text,
    Int,
    Bool,
}

/// Runs a [`Call`]. None where the function stopped part way.
pub type Run<'r> = &'r dyn Fn(&Call) -> Option<Json>;

/// A page as a server first sends it: its title and its markup, without the
/// comments that mark its parts.
#[derive(Debug, Serialize)]
pub struct Page {
    pub path: String,
    pub html: String,
}

/// The page `given` names by `"page"`, or the program's first, drawn.
pub(crate) fn first_page(build: &Build, given: &Json, run: Run) -> Option<Page> {
    let named = given.get("page").and_then(Json::as_str);
    let planned = build.pages.iter().find(|p| match named {
        Some(name) => p.page.ends_with(&format!(".{name}~ui")),
        None => true,
    })?;
    let plan = planned.plan.as_ref().ok()?;
    let templates: Vec<pw_render::Template> = build
        .templates
        .iter()
        .map(|t| serde_json::from_value(serde_json::to_value(t).ok()?).ok())
        .collect::<Option<_>>()?;
    let template = templates.iter().find(|t| t.path == planned.page)?;
    let values = Drawing { build, run }.values(plan, template, given)?;
    let mut env = pw_render::Env::new();
    for (name, value) in &values {
        env = env.set(name, pw_render::Value::from_wire(value).ok()?);
    }
    let html = pw_render::render(template, &env, &templates).ok()?;
    Some(Page {
        path: planned.page.clone(),
        html: without_comments(&html),
    })
}

struct Drawing<'b> {
    build: &'b Build,
    run: Run<'b>,
}

impl Drawing<'_> {
    /// Every value the page reads, by the name it reads it by.
    fn values(
        &self,
        plan: &PageValues,
        template: &pw_render::Template,
        given: &Json,
    ) -> Option<BTreeMap<String, Json>> {
        let mut held = BTreeMap::new();
        let queries = plan.bindings.iter().map(|b| b.binding.clone());
        let predicates = plan.predicates.iter().map(|p| format!("{p}~holds"));
        for name in queries.chain(predicates) {
            if let Some(value) = given.get(&name) {
                held.insert(name, value.clone());
            }
        }
        for signal in &plan.signals {
            held.insert(signal.name.clone(), signal.initial.clone());
        }
        let mut found = Vec::new();
        for live in plan.live.iter().filter(|l| !l.derived.is_empty()) {
            let one = std::slice::from_ref(&live.path);
            let paths = if live.paths.is_empty() {
                one
            } else {
                &live.paths
            };
            let args = paths.iter().map(|p| at(&held, p));
            let value = self.compute(&live.derived, args.collect::<Option<_>>()?)?;
            found.push((read_by(&template.chunks, live.part)?, value));
        }
        for part in &plan.derived {
            let value = self.follow(at(&held, &part.binding)?, &part.steps)?;
            found.push((part.path.clone(), value));
        }
        held.extend(found);
        // What each row of a query's list works out of its item, which the
        // row reads by its path from the item's name.
        for read in &plan.rows {
            let (_, within) = read.path.split_once('.')?;
            for item in held.get_mut(&read.collection)?.as_array_mut()? {
                let value = self.follow(item.clone(), &read.steps)?;
                item.as_object_mut()?.insert(within.to_string(), value);
            }
        }
        Some(held)
    }

    /// What `steps` lead to from `value`: a field, or what is worked out.
    fn follow(&self, mut value: Json, steps: &[Step]) -> Option<Json> {
        for step in steps {
            value = match step {
                Step::Field(name) => value.get(name)?.clone(),
                Step::Derived(id) => self.compute(id, vec![value])?,
                Step::Member(_) | Step::Payload { .. } => return None,
            };
        }
        Some(value)
    }

    /// What the function `id` answers, given `args`.
    fn compute(&self, id: &str, args: Vec<Json>) -> Option<Json> {
        let (_, built) = self.build.components.iter().find(|(name, _)| name == id)?;
        let Built::Component { compiled, .. } = built else {
            return None;
        };
        let export = compiled.contract.exports.first()?.component.as_ref()?;
        let (types, _) = component::parse(&compiled.wit).ok()?;
        let function = types.interfaces.iter().find_map(|(at, interface)| {
            (types.id_of(at).as_deref() == Some(export.interface.as_str()))
                .then(|| interface.functions.get(&export.function))?
        })?;
        let mut flat = Vec::new();
        for (param, value) in function.params.iter().zip(&args) {
            flatten(&types, param.ty, value, &mut flat)?;
        }
        let result = kind(&types, function.result?)?;
        let answer = (self.run)(&Call {
            module: &compiled.component.core,
            args: (flat.len() <= Resolve::MAX_FLAT_PARAMS).then_some(flat)?,
            result,
        })?;
        read(result, &answer)
    }
}

/// The type `ty` is another name for, or itself.
fn named(types: &Resolve, mut ty: Type) -> Type {
    while let Type::Id(id) = ty
        && let TypeDefKind::Type(of) = types.types[id].kind
    {
        ty = of;
    }
    ty
}

fn kind(types: &Resolve, ty: Type) -> Option<Kind> {
    match named(types, ty) {
        Type::String => Some(Kind::Text),
        Type::S64 => Some(Kind::Int),
        Type::Bool => Some(Kind::Bool),
        _ => None,
    }
}

/// `value` as a [`Call`] writes it, where it is of its type: a record is
/// passed as its fields, in order.
fn flatten(types: &Resolve, ty: Type, value: &Json, out: &mut Vec<(Kind, Json)>) -> Option<()> {
    if let Type::Id(id) = named(types, ty) {
        let TypeDefKind::Record(record) = &types.types[id].kind else {
            return None;
        };
        return record
            .fields
            .iter()
            .try_for_each(|f| flatten(types, f.ty, value.get(f.name.replace('-', "_"))?, out));
    }
    let kind = kind(types, ty)?;
    out.push(match kind {
        Kind::Text => (kind, value.as_str()?.into()),
        Kind::Int => (kind, value.as_i64()?.to_string().into()),
        Kind::Bool => (kind, value.as_bool()?.into()),
    });
    Some(())
}

/// What a [`Call`] answered, as a page reads it.
fn read(kind: Kind, answer: &Json) -> Option<Json> {
    match kind {
        Kind::Text => answer.as_str().map(Json::from),
        Kind::Int => answer.as_str()?.parse::<i64>().ok().map(Json::from),
        Kind::Bool => answer.as_bool().map(Json::from),
    }
}

/// The value `path` names: a name, then a field at each dot.
fn at(held: &BTreeMap<String, Json>, path: &str) -> Option<Json> {
    let mut names = path.split('.');
    let first = held.get(names.next()?)?;
    names.try_fold(first, |v, field| v.get(field)).cloned()
}

/// The name the part numbered `id` reads its value by.
fn read_by(chunks: &[Chunk], id: u32) -> Option<String> {
    chunks.iter().find_map(|chunk| {
        let Chunk::Dynamic(part) = chunk else {
            return None;
        };
        if part.id().is_none_or(|i| i.0 != id) {
            return part.nested().into_iter().find_map(|c| read_by(c, id));
        }
        match part {
            Part::Text { value, .. }
            | Part::Attribute { value, .. }
            | Part::BooleanAttribute { value, .. }
            | Part::Conditional { value, .. }
            | Part::Match { value, .. } => Some(value.clone()),
            _ => None,
        }
    })
}

/// `html` without its comments, which mark where a page's parts begin and
/// end for the runtime, and which a renderer writes nowhere else.
fn without_comments(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(at) = rest.find("<!--") {
        out.push_str(&rest[..at]);
        rest = match rest[at..].find("-->") {
            Some(end) => &rest[at + end + 3..],
            None => "",
        };
    }
    out.push_str(rest);
    out
}

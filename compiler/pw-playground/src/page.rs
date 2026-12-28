//! **The page a server first sends**, drawn from what the program says and
//! what only a server has.
//!
//! A page shows three kinds of value. A signal's is the first value the
//! program gives it. What the page works out, `String.length(draft)`, the
//! compiler makes a function of (ADR-0226), and that function is run, within
//! what a server allows it (`meter.rs`). And a query's answer, and whether a predicate holds for
//! the reader, only a server has, and none is asked here: they are given.
//!
//! What is given was the server's to say of one program, the [`Lesson`]'s. A
//! query's answer is that query's, asked with what it was asked with, of
//! those tables: where any of it is changed, the answer is not known and is
//! not given. A predicate a page asks is always the deployment's, which no
//! program changes (PW6925). A page that asks for a value no one has is not
//! drawn, whether or not it shows the value, since a server asks for all of
//! them and answers none of the page where one fails. What it needs is said.

use std::collections::BTreeMap;

use pw_core::backend::component::{self, Built};
use pw_core::build::Build;
use pw_core::page_values::{PageValues, Step};
use pw_render::ir::{Chunk, Part};
use pw_syntax::stylesheet;
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};
use wit_parser::{Resolve, Type, TypeDefKind};

use crate::meter::{FUEL, PAGES, metered};

/// **One function to run**: its module, which imports nothing, exports it
/// and ends; each argument, with its type; and the type of what it answers. An
/// `Int` is written as its digits, here and in the answer, since it may be
/// more than a JavaScript number holds.
#[derive(Debug, Serialize)]
pub struct Call {
    #[serde(skip)]
    pub module: Vec<u8>,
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

/// **What only a server has, and of which program**: `given` holds what each
/// query of `program` answers its page, and which predicates hold, each by
/// the name the page reads it by.
#[derive(Debug, Deserialize)]
pub struct Lesson {
    pub program: String,
    pub given: BTreeMap<String, Json>,
}

/// A page as a server first sends it.
#[derive(Debug, Serialize)]
pub struct Page {
    pub path: String,
    /// Its markup, without the comments that mark its parts.
    pub html: String,
    /// The names of what it was given, which is what it holds true of.
    pub given: Vec<String>,
}

/// The program's first page, drawn; or what it asks for that only a server
/// has, where that is why it is not. `own` is the lesson's own program, built,
/// where this one is another.
pub(crate) fn first_page(
    build: &Build,
    own: Option<&Build>,
    lesson: &Lesson,
    run: Run,
) -> Result<Page, Option<String>> {
    let planned = build.pages.first().ok_or(None)?;
    let plan = planned.plan.as_ref().map_err(|_| None)?;
    let given = given(build, own, plan, lesson).map_err(Some)?;
    let names = given.iter().map(|(name, _)| name.clone()).collect();
    let html = draw(build, plan, given, run).ok_or(None)?;
    Ok(Page {
        path: planned.page.clone(),
        html,
        given: names,
    })
}

/// What `lesson` gives `plan`'s page, which is all it asks for; or the first
/// thing that is not given, by the name the program has for it.
fn given(
    build: &Build,
    own: Option<&Build>,
    plan: &PageValues,
    lesson: &Lesson,
) -> Result<Vec<(String, Json)>, String> {
    let queries = plan.bindings.iter().map(|b| {
        let same = own.is_none_or(|own| {
            let asks = asked(own, &b.binding);
            asks.is_some() && asks == asked(build, &b.binding)
        });
        // One that a page's layout asks for is `notes~Frame`.
        let said = b.binding.split('~').next().unwrap_or(&b.binding);
        (b.binding.clone(), said.to_string(), same)
    });
    let predicates = plan.predicates.iter();
    let predicates = predicates.map(|p| (format!("{p}~holds"), p.clone(), true));
    let asked = queries.chain(predicates);
    asked
        .map(|(name, said, known)| {
            let value = lesson.given.get(&name).filter(|_| known);
            value.cloned().map(|value| (name, value)).ok_or(said)
        })
        .collect()
}

/// **All that decides what the first page's `binding` holds**: the query's
/// code and what it states of itself, what it is asked with, and the tables
/// it reads.
fn asked<'b>(build: &'b Build, binding: &str) -> Option<(&'b [u8], Json)> {
    let plan = build.pages.first()?.plan.as_ref().ok()?;
    let b = plan.bindings.iter().find(|b| b.binding == binding)?;
    let signals = plan.signals.iter().filter(|s| b.signals.contains(&s.name));
    let firsts: Vec<_> = signals.map(|s| (&s.name, &s.initial)).collect();
    let compiled = compiled(build, &b.resource)?;
    Some((
        &compiled.component.core,
        json!([b.args, firsts, compiled.contract, build.tables]),
    ))
}

/// The component `id`, compiled.
fn compiled<'b>(build: &'b Build, id: &str) -> Option<&'b component::Compiled> {
    let (_, built) = build.components.iter().find(|(name, _)| name == id)?;
    match built {
        Built::Component { compiled, .. } => Some(compiled),
        _ => None,
    }
}

/// `plan`'s page, drawn with what it was `given`.
fn draw(build: &Build, plan: &PageValues, given: Vec<(String, Json)>, run: Run) -> Option<String> {
    let templates: Vec<pw_render::Template> = build
        .templates
        .iter()
        .map(|t| serde_json::from_value(serde_json::to_value(t).ok()?).ok())
        .collect::<Option<_>>()?;
    let template = templates.iter().find(|t| t.path == plan.page)?;
    let values = Drawing { build, run }.values(plan, template, given)?;
    let mut env = pw_render::Env::new();
    for (name, value) in &values {
        env = env.set(name, pw_render::Value::from_wire(value).ok()?);
    }
    let html = pw_render::render(template, &env, &templates).ok()?;
    Some(without_comments(&html))
}

struct Drawing<'b> {
    build: &'b Build,
    run: Run<'b>,
}

impl Drawing<'_> {
    /// Every value the page reads, by the name it reads it by, beginning
    /// with what it was given.
    fn values(
        &self,
        plan: &PageValues,
        template: &pw_render::Template,
        given: Vec<(String, Json)>,
    ) -> Option<BTreeMap<String, Json>> {
        let mut held: BTreeMap<_, _> = given.into_iter().collect();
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
        let compiled = compiled(self.build, id)?;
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
            module: metered(&compiled.component.core, FUEL, PAGES)?,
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
/// end for the runtime. A renderer writes the text of one nowhere else but in
/// a `<style>`, which is sent as it is written (ADR-0464), and stays.
fn without_comments(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(at) = rest.find('<') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        if rest.starts_with("<!--") {
            rest = rest.find("-->").map_or("", |end| &rest[end + 3..]);
            continue;
        }
        let kept = match stylesheet::opens(rest) {
            true => stylesheet::end(rest).unwrap_or(rest.len()),
            false => 1,
        };
        out.push_str(&rest[..kept]);
        rest = &rest[kept..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::without_comments;

    #[test]
    fn a_comment_is_taken_out_and_a_stylesheets_text_stays() {
        for (html, left) in [
            ("<!--p0--><p>a<!--/p0--></p>", "<p>a</p>"),
            ("a<!--never closed", "a"),
            (
                "<style>p::before { content: \"<!--\" }</style><!--p0--><p>a</p>",
                "<style>p::before { content: \"<!--\" }</style><p>a</p>",
            ),
            (
                "<style media=\"print\">/* <!-- a --> */</STYLE>",
                "<style media=\"print\">/* <!-- a --> */</STYLE>",
            ),
            ("<style-guide><!--p0-->x", "<style-guide>x"),
        ] {
            assert_eq!(without_comments(html), left, "{html}");
        }
    }
}

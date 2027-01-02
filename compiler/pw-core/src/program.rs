//! Complete executable-program validation, shared by CLI check and build.
//!
//! Semantic-only checking remains available for partial/library HIR. This
//! module is the sole composition authority for executable programs.
use crate::backend::component::Workers;
use crate::check::Unit;
use crate::diagnostics::{Detector, Diagnostic, Repair, Severity};

mod session;
pub use session::CheckSession;

pub type Diagnostics = Vec<(String, Vec<Diagnostic>)>;

/// The prerequisite gate used by each public backend and complete validation.
/// A borrowed proof never leaves this callback or applies to different HIR.
pub(crate) fn with_backend<R>(
    units: &[Unit],
    f: impl FnOnce(&crate::backend::lower::Checked<'_>) -> Result<R, String>,
) -> Result<R, String> {
    checked_for(units, Tests::Left, |checked, _| f(checked))
}

/// **The program with its tests** (ADR-0465), and what each declaration was
/// found to perform: for `pw test`, which compiles them, and for no build.
pub(crate) fn with_tests<R>(
    units: &[Unit],
    f: impl FnOnce(
        &crate::backend::lower::Checked<'_>,
        &crate::effects::Inference<'_>,
    ) -> Result<R, String>,
) -> Result<R, String> {
    checked_for(units, Tests::Kept, f)
}

fn checked_for<R>(
    units: &[Unit],
    tests: Tests,
    f: impl FnOnce(
        &crate::backend::lower::Checked<'_>,
        &crate::effects::Inference<'_>,
    ) -> Result<R, String>,
) -> Result<R, String> {
    with_preparation(units, tests, |result, inference| {
        let (checked, _) = result.map_err(|ds| {
            format!(
                "the program does not check, so nothing is compiled: {}",
                ds.iter()
                    .flat_map(|(_, ds)| ds.iter())
                    .filter(|d| d.is_error())
                    .map(|d| format!("[{}] {}", d.code, d.message))
                    .collect::<Vec<_>>()
                    .join("; ")
            )
        })?;
        f(&checked, inference)
    })
}

/// Run semantic checks with a context derived from these exact units, then
/// lend the private prerequisite proof to a backend consumer. The callback
/// cannot mint or retain a proof for another program. This is semantic-only;
/// `validate` is the full executable-program authority used by CLI commands.
pub fn with_semantic_program<R>(
    units: &[Unit],
    f: impl FnOnce(&crate::backend::lower::Checked<'_>) -> R,
) -> Result<R, Diagnostics> {
    with_preparation(units, Tests::Left, |result, _| {
        result.map(|(checked, _)| f(&checked))
    })
}

/// Whether what is made from a checked program has its tests (ADR-0465).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Tests {
    Left,
    Kept,
}

/// One implementation prepares and checks the shared semantic environment.
///
/// **This is where a program that checks becomes one that is built**, so it is
/// where its tests are left out (ADR-0465): they are checked with it, and no
/// page plan, contract or encoder after this walks one.
fn with_preparation<R>(
    units: &[Unit],
    tests: Tests,
    f: impl FnOnce(
        Result<(crate::backend::lower::Checked<'_>, Diagnostics), Diagnostics>,
        &crate::effects::Inference<'_>,
    ) -> R,
) -> R {
    let hirs: Vec<_> = units.iter().map(|u| &u.hir).collect();
    let ws = crate::resolve::Workspace::build(&hirs);
    let sigs = crate::signatures::Signatures::build(&ws, &hirs);
    let mut inference = crate::effects::Inference::new(&sigs, &ws);
    inference.run(&hirs);
    let cx = crate::backend::lower::Context {
        hirs: &hirs,
        ws: &ws,
        sigs: &sigs,
        contracts: &[],
    };
    let (checked, diagnostics) =
        match crate::backend::lower::Checked::diagnose_inferred(units, cx, &inference) {
            Ok(result) => result,
            Err(diagnostics) => return f(Err(diagnostics), &inference),
        };
    let built: Vec<_> = units
        .iter()
        .map(|u| u.hir.without_tests().filter(|_| tests == Tests::Left))
        .collect();
    let hirs: Vec<_> = hirs
        .iter()
        .zip(&built)
        .map(|(whole, built)| built.as_ref().unwrap_or(whole))
        .collect();
    let checked = checked.of_what_is_built(&hirs);
    // No page planner, contract generator or encoder runs after semantic errors.
    checked.set_pages(crate::page_values::analyze_inferred(
        &hirs, &ws, &sigs, &inference,
    ));
    let contracts = crate::contract::contracts_checked(&checked, &inference);
    let prepared = checked.with_contracts(&contracts);
    f(Ok((prepared, diagnostics)), &inference)
}

/// Typed stage/subreason metadata, independent of the underlying refusal text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Handler,
    Component,
    Placeholder,
    PureJs,
    Wit,
    Template,
    Speculation,
    Computed,
    Graph,
    Event,
    Page,
    Signal,
}
impl Stage {
    pub fn reason(self) -> &'static str {
        match self {
            Self::Handler => "backend_handler",
            Self::Component => "backend_component",
            Self::Placeholder => "backend_placeholder",
            Self::PureJs => "backend_pure_js",
            Self::Wit => "backend_wit",
            Self::Template => "backend_template",
            Self::Speculation => "backend_speculation",
            Self::Computed => "backend_computed",
            Self::Graph => "backend_graph",
            Self::Event => "backend_event",
            Self::Page => "backend_page",
            Self::Signal => "backend_signal",
        }
    }
}

/// **`told`, each name as its author wrote it**: `item` for the `item~3` that a template reads a
/// block's own by (ADR-0136), and `shop` for the `shop~own2` or `shop~Frame` that a page holds a
/// value under (ADR-0486, ADR-0303). A part's, `t.Page~ui~3`, is no name of theirs, and is left.
/// So is what stands in a text, `"item~3"`, which is theirs as it is, and a `/~name` of any other
/// form than those.
fn as_written(told: &str) -> String {
    let quotes = |s: &str| {
        let s = s.replace(r"\\", "").replace(r#"\""#, "");
        s.matches('"').count()
    };
    let word = |c: char| c.is_alphanumeric() || c == '_';
    let numbered = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit());
    let made_here = |s: &str| {
        let own = ["own", "kept"].iter().find_map(|of| s.strip_prefix(of));
        s == "holds" || numbered(own.unwrap_or(s)) || s.starts_with(char::is_uppercase)
    };
    let (mut out, mut rest) = (String::new(), told);
    while let Some((before, after)) = rest.split_once('~') {
        out.push_str(before);
        let made = after.len() - after.trim_start_matches(word).len();
        let around = out.trim_end_matches(word);
        let (earlier, later) = told.split_at(told.len() - after.len());
        let in_a_text = quotes(earlier) % 2 == 1 && quotes(later) > 0;
        let renamed = made_here(&after[..made])
            && around.len() < out.len()
            && !around.ends_with('~')
            && !in_a_text;
        if !renamed {
            out.push('~');
        }
        rest = if renamed { &after[made..] } else { after };
    }
    out + rest
}

#[derive(Debug)]
pub(crate) struct Refusal {
    pub stage: Stage,
    pub owner: String,
    pub message: String,
    at: Option<String>,
}
impl Refusal {
    pub fn new(stage: Stage, owner: &str, message: String) -> Self {
        Self {
            stage,
            owner: owner.into(),
            message: as_written(&message),
            at: None,
        }
    }
    pub(crate) fn wit(failure: crate::wit::LocatedError, hirs: &[&crate::hir::Hir]) -> Self {
        let error = failure.error;
        let owner = failure
            .declaration
            .map(|def| crate::contract::component_id(hirs[def.unit], crate::hir::DeclId(def.decl)))
            .unwrap_or_else(|| match &error {
                crate::wit::WitError::Unmappable { at, .. } => at.clone(),
                crate::wit::WitError::Collision { second, .. } => second.clone(),
                crate::wit::WitError::Recursive { ty, .. } => ty.clone(),
                crate::wit::WitError::Claimed { .. } => String::new(),
            });
        Self::new(Stage::Wit, &owner, format!("WIT: {error}"))
    }
    /// A refusal of what the page at `owner` says, `source`, which is quoted as it stands: a `~`
    /// there is its author's, `href="/v~2/"`, and no name composition made.
    pub fn of_source(owner: &str, source: &str, why: &str) -> Self {
        let why = as_written(why);
        Self {
            stage: Stage::Template,
            owner: owner.into(),
            message: format!(
                "a template part the renderer cannot render: {owner}: `{source}`: {why}"
            ),
            at: Some(source.into()),
        }
    }
    fn diagnostic(&self, units: &[Unit]) -> Option<(usize, Diagnostic)> {
        let mut located = None;
        for (i, unit) in units.iter().enumerate() {
            for (id, _) in unit.hir.all_decls() {
                let path = crate::contract::component_id(&unit.hir, id);
                if (self.owner == path || self.owner.starts_with(&format!("{path}.")))
                    && located.as_ref().is_none_or(|(_, _, n)| path.len() > *n)
                {
                    located = Some((i, unit.hir.decl_span(id), path.len()));
                }
            }
        }
        let (unit, mut span, _) =
            located.or_else(|| units.first().map(|u| (0, 0..u.src.len().min(1), 0)))?;
        if let Some(at) = &self.at
            && let Some(offset) = units[unit].src[span.clone()].find(at)
        {
            span = span.start + offset..span.start + offset + at.len();
        }
        let code = crate::codes::EXECUTABLE_PROGRAM;
        Some((unit, Diagnostic {
            code: code.id, invariant: code.invariant, reason: self.stage.reason(), detector: Detector::Backend,
            severity: Severity::Error, message: self.message.clone(), primary_span: span,
            related: Vec::new(),
            explanation: Some("The executable backend refused this program. Accepting it during check would promise an artifact the compiler cannot execute. Check and build use the same lowering, encoding, audit and page plans.".into()),
            repairs: vec![Repair { description: crate::habits::refusal(&self.message).unwrap_or("use a supported construct described by the refusal, or supply the body the program depends on").into(), replacement: None }],
        }))
    }
}

/// A complete validation report; its artifact plan is private. Acceptance
/// records the original validation outcome; editing report data cannot mint
/// or revoke the independently held successful executable plan.
pub struct Validation {
    pub diagnostics: Diagnostics,
    plan: Plan,
}
// Neither public diagnostics nor a caller-provided backend Context can mint
// this final proof. Its only constructor is Validation::finish below.
struct Executable {
    build: crate::build::Build,
}
enum Plan {
    Validated(Executable),
    Refused {
        partial: Option<crate::build::Build>,
        message: String,
    },
}
impl Validation {
    fn finish(diagnostics: Diagnostics, partial: Result<crate::build::Build, String>) -> Self {
        let errors: Vec<_> = diagnostics
            .iter()
            .flat_map(|(file, ds)| {
                ds.iter()
                    .filter(|d| d.is_error())
                    .map(move |d| format!("{file}: [{}] {}", d.code, d.message))
            })
            .collect();
        let plan = match (errors.is_empty(), partial) {
            (true, Ok(build)) => Plan::Validated(Executable { build }),
            (_, partial) => {
                let (partial, fallback) = match partial {
                    Ok(build) => (Some(build), String::new()),
                    Err(why) => (None, why),
                };
                let message = if errors.is_empty() {
                    fallback
                } else {
                    format!(
                        "the program does not check, so nothing is compiled: {}",
                        errors.join("; ")
                    )
                };
                Plan::Refused { partial, message }
            }
        };
        Self { diagnostics, plan }
    }
    pub fn into_build(self) -> Result<crate::build::Build, String> {
        match self.plan {
            Plan::Validated(ready) => Ok(ready.build),
            Plan::Refused { message, .. } => Err(message),
        }
    }
    /// Historical core inspection API. Build::write refuses a partial plan;
    /// the CLI uses into_build and cannot receive an unvalidated plan.
    pub(crate) fn inspect(self) -> Result<crate::build::Build, String> {
        match self.plan {
            Plan::Validated(ready) => Ok(ready.build),
            Plan::Refused {
                partial: Some(build),
                ..
            } => Ok(build),
            Plan::Refused { message, .. } => Err(message),
        }
    }
}

/// Parse one complete source program. Syntax refusals retain independent
/// semantic findings from clean siblings, but never enter executable backends.
pub fn validate_sources(files: &[(String, String)]) -> Validation {
    validate_sources_with(files, None)
}

/// Full executable validation, including the exact released-table schema.
pub fn validate_sources_with(
    files: &[(String, String)],
    released: Option<&crate::tables::Schema>,
) -> Validation {
    validate_files(files, released, Workers::Caller)
}

/// The CLI may use up to three helpers for independent component audits
/// and encoding. Library callers keep their own parallelism (ADR-0361).
pub fn validate_for_cli(
    files: &[(String, String)],
    released: Option<&crate::tables::Schema>,
) -> Validation {
    validate_files(files, released, Workers::Available)
}

fn validate_files(
    files: &[(String, String)],
    released: Option<&crate::tables::Schema>,
    workers: Workers,
) -> Validation {
    let parsed: Vec<_> = files
        .iter()
        .map(|(_, src)| pw_syntax::parse_tree(src))
        .collect();
    if parsed.iter().any(|file| !file.ok()) {
        return syntax_refusal(files, released);
    }
    let units: Vec<_> = files
        .iter()
        .zip(parsed)
        .map(|((path, src), parsed)| lower_source(path, src, parsed))
        .collect();
    validate_units(&units, released, workers)
}

fn syntax_refusal(
    files: &[(String, String)],
    released: Option<&crate::tables::Schema>,
) -> Validation {
    Validation::finish(
        crate::check::check_sources_with(files, released),
        Err("the program does not parse".into()),
    )
}

fn lower_source(path: &str, src: &str, parsed: pw_syntax::Parse) -> Unit {
    Unit {
        path: path.into(),
        src: src.into(),
        hir: crate::lower::lower_file(src, &parsed.green),
    }
}

pub fn build(units: &[Unit]) -> Result<crate::build::Build, String> {
    validate(units).into_build()
}

pub fn validate(units: &[Unit]) -> Validation {
    validate_with(units, None)
}

pub fn validate_with(units: &[Unit], released: Option<&crate::tables::Schema>) -> Validation {
    validate_units(units, released, Workers::Caller)
}

fn validate_units(
    units: &[Unit],
    released: Option<&crate::tables::Schema>,
    workers: Workers,
) -> Validation {
    with_preparation(units, Tests::Left, |result, _| {
        let (checked, mut diagnostics) = match result {
            Ok(value) => value,
            Err(diagnostics) => {
                return Validation::finish(diagnostics, Err("the program does not check".into()));
            }
        };
        // Derive one accepted table/migration plan in the same semantic
        // context. Native migration diagnostics retain their identity and
        // refuse before any executable backend is prepared.
        let cx = checked.context();
        let (tables, schema, table_diagnostics) =
            crate::tables::tables_json(cx.hirs, cx.ws, cx.sigs, released);
        let migration_refused = table_diagnostics.iter().any(|(_, d)| d.is_error());
        for (unit, diagnostic) in table_diagnostics {
            diagnostics[unit].1.push(diagnostic);
        }
        if migration_refused {
            return Validation::finish(
                diagnostics,
                Err("the released schema refuses this program".into()),
            );
        }
        // What the language has and no host holds yet, each told at its place, before a backend
        // tells it of a part's number (ADR-0486).
        let unheld = crate::page_names::unheld(cx.hirs);
        if !unheld.is_empty() {
            for (unit, diagnostic) in unheld {
                diagnostics[unit].1.push(diagnostic);
            }
            return Validation::finish(
                diagnostics,
                Err("a page's view reads what the page computes in a `let`".into()),
            );
        }
        let (plan, refusals) = match crate::build::prepare(&checked, tables, schema, workers) {
            Ok(plan) => {
                let refusals = plan.support_refusals();
                (Ok(plan), refusals)
            }
            Err(refusals) => {
                let text = refusals
                    .iter()
                    .map(|r| r.message.as_str())
                    .collect::<Vec<_>>()
                    .join("; ");
                (Err(text), refusals)
            }
        };
        for refusal in refusals {
            if let Some((unit, diagnostic)) = refusal.diagnostic(units) {
                diagnostics[unit].1.push(diagnostic);
            }
        }
        Validation::finish(diagnostics, plan)
    })
}

#[cfg(test)]
mod tests {
    use super::{Refusal, as_written};

    /// A name that composition made is told as its author wrote it, and nothing else is changed.
    #[test]
    fn a_renamed_name_is_told_as_it_was_written() {
        for (told, as_it_reads) in [
            (
                "reads `item~3.open` in a row of `all~12`",
                "reads `item.open` in a row of `all`",
            ),
            ("`two_words~1`", "`two_words`"),
            ("part 3 reads `#t.P~ui~7`", "part 3 reads `#t.P~ui~7`"),
            (
                "`SignedIn~holds`, `cart~Shell`, and `shop~own2~Shell` in `t.Home~ui`",
                "`SignedIn`, `cart`, and `shop` in `t.Home~ui`",
            ),
            ("a ~1 b~ ~", "a ~1 b~ ~"),
            // No form that the compiler makes: an address is its author's.
            ("`/c~home/~ann~own`", "`/c~home/~ann~own`"),
            // In a text that it quotes, it is the author's own.
            (
                r#"`only(all~2, "a~1")` of `all~2`"#,
                r#"`only(all, "a~1")` of `all`"#,
            ),
            (
                r#"`f("\"b~1", "c~2\\", x~3)`"#,
                r#"`f("\"b~1", "c~2\\", x)`"#,
            ),
            (r#"one " alone, `x~3`"#, r#"one " alone, `x`"#),
            ("nothing of either", "nothing of either"),
        ] {
            assert_eq!(as_written(told), as_it_reads);
        }
    }

    /// What a refusal quotes of a page is its author's, whatever it looks like.
    #[test]
    fn a_quoted_source_is_told_as_it_stands() {
        for source in ["href=\"{item.name}/v~2/x\"", "{item.name} of v~2"] {
            let said = Refusal::of_source("t.P~ui", source, "reads `item~2`").message;
            let told = format!("t.P~ui: `{source}`: reads `item`");
            assert!(said.ends_with(&told), "{said}");
        }
    }
}

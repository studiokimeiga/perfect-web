//! **The tests an author writes beside their code** (ADR-0465).
//!
//! ```text
//! test "a name is trimmed" {
//!     expect tidy("  Ada ") == "Ada"
//! }
//! ```
//!
//! A test is checked with the program and is in no build of it: it has no
//! contract, no component and no WIT among the program's, so what ships is
//! the same whether a program has tests or none.
//!
//! `pw test` compiles each to a component of its own, by the lowering, the
//! encoder and the audit every component of the program goes through, and a
//! host runs it by the engine that serves the app. Each `expect` is a call of
//! that host's, given what came and what should have, so what a test found is
//! known up to the line that stops it. This module compiles and describes;
//! it runs nothing, since this compiler links no engine.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::backend::ir::{
    self, BackendSignature, BuiltinCase, CallableImport, Function, ImportBinding, ImportId, Instr,
    Lowering, Type,
};
use crate::backend::lower::{Context, Expected};
use crate::binding::Interface;
use crate::check::Unit;
use crate::codes;
use crate::diagnostics::{Detector, Diagnostic, Related, Repair, Severity};
use crate::effects::Inference;
use crate::hir::{Body, DeclId, DeclKind, Expr, ExprId, Hir, Span};
use crate::resolve::{DefId, Resolution, Workspace};
use crate::resolved::{Builtin, Primitive, ResolvedType, TypeKey, TypeResolution};
use crate::signatures::Signatures;
use crate::values::Ty;

/// The word that says what a test holds to be so: a keyword inside a test's
/// braces, and a name like any other outside them.
pub const EXPECT: &str = "expect";

/// The package every function a test is given by its host is in.
pub const PACKAGE: &str = "pw:test";

/// What a test reports each `expect` to: its `n`th, in the order the compiler
/// reads them, is `e<n>`.
pub const EXPECT_INTERFACE: &str = "pw:test/expect";

/// **What a test's component requires of its host**: that it takes what a test
/// reports. A host of an app grants it to nothing, so a test's component is
/// admitted by no server, whoever puts one there.
pub const CAPABILITY: &str = "test.report";

/// A test's component exports one function, which runs it.
pub const EXPORT: &str = "run";

pub(crate) fn expect_binding(n: usize) -> ImportId {
    ImportId {
        interface: EXPECT_INTERFACE.to_string(),
        name: format!("e{n}"),
    }
}

// --- the rules --------------------------------------------------------------

/// **What `hir`'s tests are held to** (PW71xx): each expects something, each
/// `expect` is the test's own, what a test works out it holds the program to,
/// and each name is one test's.
pub(crate) fn check(hir: &Hir, unit: usize, ws: &Workspace, sigs: &Signatures) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    let mut named: BTreeMap<(&str, &str), Span> = BTreeMap::new();
    for (id, decl) in hir.all_decls() {
        let is_test = decl.kind == DeclKind::Test;
        if is_test && !decl.name.trim().is_empty() {
            let module = hir.module_of(id).unwrap_or_default();
            if let Some(first) = named.get(&(module, decl.name.as_str())) {
                out.push(refused(
                    codes::TEST_NAMED,
                    "two_tests_of_one_name",
                    format!("two tests of this module are named \"{}\"", decl.name),
                    decl.name_span.clone(),
                    vec![Related::new(first.clone(), "the first of them")],
                    "A run names each test it tells of, and `--only` picks tests by their \
                     names, so one name is one test.",
                    "say what this one holds that the other does not",
                ));
            } else {
                named.insert((module, decl.name.as_str()), decl.name_span.clone());
            }
        }
        let Some(body) = decl.body.map(|b| hir.body(b)) else {
            continue;
        };
        // What a function value of the test's holds is that function's.
        let within: BTreeSet<_> = body
            .walk()
            .into_iter()
            .filter_map(|e| match body.expr(e) {
                Expr::Lambda { body: inner, .. } => Some(body.walk_from(*inner)),
                _ => None,
            })
            .flatten()
            .collect();
        let mut expects = 0usize;
        for e in body.walk() {
            if !matches!(body.expr(e), Expr::Keyword { keyword, .. } if keyword == EXPECT) {
                continue;
            }
            expects += 1;
            if is_test && !within.contains(&e) {
                continue;
            }
            out.push(refused(
                codes::EXPECT_IN_A_TEST,
                "expect_in_a_function",
                match is_test {
                    true => "`expect` is written in a test's own body, and this one is in a \
                             function the test makes"
                        .to_string(),
                    false => "`expect` is written in a `test`, and this is outside one".to_string(),
                },
                body.expr_span(e),
                Vec::new(),
                "A function may run many times, or never, and a run tells of each `expect` by \
                 the line it is on.",
                "compute the value in the function, and `expect` it in the test: a `for` loop \
                 may hold one",
            ));
        }
        if is_test {
            let module = hir.module_of(id);
            let types = crate::values::BodyTypes::new(sigs, ws, unit, module, decl, body);
            answers_nothing(body, &types, &within, &mut out);
        }
        if is_test && expects == 0 {
            out.push(refused(
                codes::TEST_EXPECTS,
                "nothing_expected",
                format!("the test \"{}\" expects nothing", decl.name),
                decl.name_span.clone(),
                Vec::new(),
                "A test that expects nothing passes whatever the program does.",
                "say what should be so: `expect total(cart) == 1200`",
            ));
        }
    }
    out
}

/// **What a test's body answers with, or drops** (PW7106). A test holds the
/// program to its `expect`s alone, so `total(cart) == 1200` on a line of its
/// own, with no `expect`, passes whatever the total is.
fn answers_nothing(
    body: &Body,
    types: &crate::values::BodyTypes<'_>,
    within: &BTreeSet<ExprId>,
    out: &mut Vec<Diagnostic>,
) {
    let mut tell = |e: ExprId, reason, message: &str, why: &str, repair: &str| {
        out.push(refused(
            codes::TEST_ANSWERS_NOTHING,
            reason,
            message.to_string(),
            body.expr_span(e),
            Vec::new(),
            why,
            repair,
        ));
    };
    for e in dropped(body) {
        if matches!(types.of(e).0, Ty::Primitive(Primitive::Bool)) {
            tell(
                e,
                "a_bool_dropped",
                "this is worked out and dropped, so the test passes whatever it is",
                "A test holds the program to what it expects, and to nothing else.",
                "write `expect` before it, or `let _ =` where it is not meant to hold",
            );
        }
    }
    for e in body.walk() {
        match body.expr(e) {
            _ if within.contains(&e) => {}
            Expr::Try { .. } => tell(
                e,
                "a_question_in_a_test",
                "`?` leaves a function with its failure, and a test answers nothing",
                "A test that left here would have checked nothing after this line.",
                "`expect` the whole of it, `expect half(4) == Some(2)`, or `match` on it",
            ),
            Expr::Name(n) if n == "return" => tell(
                e,
                "a_return_in_a_test",
                "`return` leaves a function with its answer, and a test answers nothing",
                "A test that left here would have checked nothing after this line.",
                "put what comes after it in an `else`, or in a test of its own",
            ),
            _ => {}
        }
    }
}

/// **Each value a test's body works out and nothing takes**: a statement
/// before a block's last, and the last of a block, a branch, an arm or a loop
/// whose own value nothing takes, as nothing takes a test's. What a `return`
/// gives is the `return`'s.
fn dropped(body: &Body) -> BTreeSet<ExprId> {
    fn each(body: &Body, statements: &[ExprId], out: &mut BTreeSet<ExprId>) {
        let returns = |e: &ExprId| matches!(body.expr(*e), Expr::Name(n) if n == "return");
        for (i, e) in statements.iter().enumerate() {
            if i == 0 || !returns(&statements[i - 1]) {
                one(body, *e, out);
            }
        }
    }
    fn one(body: &Body, e: ExprId, out: &mut BTreeSet<ExprId>) {
        match body.expr(e) {
            Expr::Block { stmts } => each(body, stmts, out),
            Expr::If { then, els, .. } => {
                one(body, *then, out);
                if let Some(e) = els {
                    one(body, *e, out);
                }
            }
            Expr::Match { arms, .. } => arms.iter().for_each(|a| one(body, a.body, out)),
            Expr::For { body: b, .. } => one(body, *b, out),
            _ => {
                out.insert(e);
            }
        }
    }
    let mut out = BTreeSet::new();
    one(body, body.root, &mut out);
    for e in body.walk() {
        if let Expr::Block { stmts } = body.expr(e)
            && let Some((_, before)) = stmts.split_last()
        {
            each(body, before, &mut out);
        }
    }
    out
}

fn refused(
    code: codes::Code,
    reason: &'static str,
    message: String,
    at: Span,
    related: Vec<Related>,
    why: &str,
    repair: &str,
) -> Diagnostic {
    Diagnostic {
        code: code.id,
        invariant: code.invariant,
        reason,
        detector: Detector::DeclarationRule,
        severity: Severity::Error,
        message,
        primary_span: at,
        related,
        explanation: Some(why.to_string()),
        repairs: vec![Repair {
            description: repair.to_string(),
            replacement: None,
        }],
    }
}

// --- what a run is given ----------------------------------------------------

/// **Every test of a program, compiled**: what `tests.json` holds beside the
/// components it names.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Suite {
    pub tests: Vec<Test>,
    /// Each compiled test's component, in the order of `tests`: written as
    /// files, never in the JSON.
    #[serde(skip)]
    components: Vec<Vec<u8>>,
}

/// One test, as the program writes it, and what running it needs.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Test {
    /// Its sentence.
    pub name: String,
    /// The module it is in.
    pub module: String,
    pub file: String,
    pub line: usize,
    /// **Why it did not compile**, at a line. Such a test is a failure: the
    /// program holds a sentence nothing has tried.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refused: Option<Refused>,
    /// What the host admits its component by.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contract: Option<crate::contract::ComponentContract>,
    /// Its component, a file beside `tests.json`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub component: String,
    /// What it expects, by the function each is reported to: `e<n>`.
    pub expects: Vec<Expectation>,
    /// The program's types those report, which [`Shown::Declared`] indexes.
    pub types: Vec<Declared>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Refused {
    /// The file `line` is of: the test's, or that of a function it reaches.
    pub file: String,
    pub line: usize,
    pub why: String,
}

/// One `expect`, and how what it reports is read.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Expectation {
    /// Where it begins in its file. One of a pattern's two cases is compiled
    /// for each, and is one `expect` of the program.
    pub at: usize,
    pub line: usize,
    /// As the program writes it, `tidy("  Ada ") == "Ada"`, on one line.
    pub text: String,
    /// The comparison between what came and what should have, `==`; `None`
    /// where it is one `Bool` that holds or does not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compares: Option<String>,
    pub shown: Shown,
}

/// **How a value is written in the program**, which a component's own type
/// does not say: a declared type by its name, and its fields by theirs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Shown {
    Int,
    Float,
    Bool,
    String,
    Unit,
    Option(Box<Shown>),
    Result(Box<Shown>, Box<Shown>),
    List(Box<Shown>),
    Map(Box<Shown>, Box<Shown>),
    Set(Box<Shown>),
    /// The test's `types` at this index.
    Declared(usize),
}

/// A type the program declares, as a value of it is written.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Declared {
    Record {
        name: String,
        fields: Vec<(String, Shown)>,
    },
    Sum {
        name: String,
        cases: Vec<(String, Vec<Shown>)>,
    },
    Opaque {
        name: String,
        of: Shown,
    },
}

impl Suite {
    /// **Write the tests under `dir`**: `tests.json`, and each component it
    /// names.
    pub fn write(&self, dir: &std::path::Path) -> Result<(), String> {
        let write = |rel: &str, bytes: &[u8]| {
            std::fs::write(dir.join(rel), bytes).map_err(|e| format!("{rel}: {e}"))
        };
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let mut components = self.components.iter();
        for test in self.tests.iter().filter(|t| t.refused.is_none()) {
            let bytes = components.next().ok_or("a test has no component")?;
            write(&test.component, bytes)?;
        }
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        write("tests.json", format!("{json}\n").as_bytes())
    }

    /// Read back what [`Suite::write`] wrote.
    pub fn read(dir: &std::path::Path) -> Result<Suite, String> {
        let text = std::fs::read_to_string(dir.join("tests.json"))
            .map_err(|e| format!("tests.json: {e}"))?;
        serde_json::from_str(&text).map_err(|e| format!("tests.json: {e}"))
    }
}

// --- compiling --------------------------------------------------------------

/// **Compile every test of a program that checks**, `files` each a path and
/// its source, as `pw build` is given them. A test the backend refuses is in
/// the suite, refused, beside the ones it compiles.
pub fn compile(files: &[(String, String)]) -> Result<Suite, String> {
    let units = files
        .iter()
        .map(|(path, src)| {
            let parsed = pw_syntax::parse_tree(src);
            match parsed.errors.first() {
                Some(e) => Err(format!("{path}: [{}] {}", e.code, e.message)),
                None => Ok(Unit {
                    path: path.clone(),
                    src: src.clone(),
                    hir: crate::lower::lower_file(src, &parsed.green),
                }),
            }
        })
        .collect::<Result<Vec<_>, _>>()?;
    crate::program::with_tests(&units, |checked, inference| {
        let cx = checked.context();
        let idents = crate::wit::type_idents(cx.hirs, cx.ws);
        let mut suite = Suite::default();
        for (unit, u) in units.iter().enumerate() {
            for (id, decl) in u.hir.all_decls() {
                if decl.kind != DeclKind::Test {
                    continue;
                }
                let at = suite.tests.len();
                let mut test = Test {
                    name: decl.name.clone(),
                    module: u.hir.module_of(id).unwrap_or_default().to_string(),
                    file: u.path.clone(),
                    line: line_of(&u.src, decl.name_span.start),
                    refused: None,
                    contract: None,
                    component: String::new(),
                    expects: Vec::new(),
                    types: Vec::new(),
                };
                match compiled(cx, inference, &idents, unit, id, at) {
                    Ok(built) => {
                        test.contract = Some(built.contract);
                        test.component = format!("test-{at}.wasm");
                        test.expects = built
                            .expects
                            .iter()
                            .map(|(e, shown)| Expectation {
                                at: e.span.start,
                                line: line_of(&u.src, e.span.start),
                                text: on_one_line(&u.src[e.span.clone()]),
                                compares: e.compares.clone(),
                                shown: shown.clone(),
                            })
                            .collect();
                        test.types = built.types;
                        suite.components.push(built.bytes);
                    }
                    Err(Why { why, at }) => {
                        let (unit, span) = at.unwrap_or((unit, decl.name_span.clone()));
                        test.refused = Some(Refused {
                            file: units[unit].path.clone(),
                            line: line_of(&units[unit].src, span.start),
                            why,
                        });
                    }
                }
                suite.tests.push(test);
            }
        }
        Ok(suite)
    })
}

struct Compiled {
    bytes: Vec<u8>,
    contract: crate::contract::ComponentContract,
    expects: Vec<(Expected, Shown)>,
    types: Vec<Declared>,
}

/// Why a test is not run, and where that is: in which file, and at what.
/// Nowhere more exact than the test's name, where it says nothing of it.
struct Why {
    why: String,
    at: Option<(usize, Span)>,
}

impl Why {
    fn of_the_test(why: impl Into<String>) -> Why {
        Why {
            why: why.into(),
            at: None,
        }
    }
}

fn compiled(
    cx: &Context<'_>,
    inference: &Inference<'_>,
    idents: &BTreeMap<DefId, String>,
    unit: usize,
    id: DeclId,
    at: usize,
) -> Result<Compiled, Why> {
    let hir = cx.hirs[unit];
    let declaration = DefId { unit, decl: id.0 };
    let span = hir.decl_span(id);
    if let Some(why) = not_given(cx, inference, declaration) {
        return Err(why);
    }
    let (function, expects) = match crate::backend::lower::test(cx, unit, id, span.clone()) {
        (Lowering::Lowered(lowered), _) => lowered,
        (Lowering::Unsupported { span, .. } | Lowering::Blocked { span, .. }, None)
            if span.end > hir.decl_span(id).end || span.start < hir.decl_span(id).start =>
        {
            return Err(Why::of_the_test(
                "something it reaches does not compile yet",
            ));
        }
        (refused, reached) => return Err(not_compiled(cx, refused, unit, reached)),
    };
    let given = given(cx, declaration, &function, &expects, &span)?;
    let component_id = format!("test.t{at}");
    let interfaces: Vec<(ImportId, Interface)> = given
        .iter()
        .map(|g| (g.callable.id.clone(), g.interface.clone()))
        .collect();
    let (wit, world) = crate::wit::test_package(
        cx.hirs,
        cx.ws,
        cx.sigs,
        &component_id,
        declaration,
        &interfaces,
    )
    .map_err(|e| Why::of_the_test(format!("what it reports has no form at a boundary: {e}")))?;
    let contract = contract(&component_id, &given);
    let unencoded = unencoded(cx, &function);
    let mut program = crate::backend::lower::program_of(cx, vec![function]);
    program.imports = given.into_iter().map(|g| g.callable).collect();
    let component = crate::backend::component::compile_test(&wit, &world, &program, idents)
        .map_err(|why| {
            // The encoder speaks of the function it was given, which the
            // author did not write.
            Why::of_the_test(unencoded.unwrap_or_else(|| {
                why.trim_start_matches("blocked upstream: ")
                    .replace(&format!("`{EXPORT}`"), "the test")
            }))
        })?;
    let mut types = Types {
        program: &program,
        found: Vec::new(),
        declared: Vec::new(),
    };
    let expects = expects
        .into_iter()
        .map(|e| {
            let shown = types.shown(&e.ty);
            (e, shown)
        })
        .collect();
    Ok(Compiled {
        bytes: component.bytes,
        contract,
        expects,
        types: types.declared,
    })
}

/// **What the backend refused**, at the line of the construct, which may be in
/// a function the test reaches.
fn not_compiled<T>(
    cx: &Context<'_>,
    refused: Lowering<T>,
    unit: usize,
    reached: Option<DefId>,
) -> Why {
    let (why, span) = match refused {
        Lowering::Unsupported {
            construct: crate::backend::lower::UNCOMPARED,
            reason,
            span,
        } => {
            let equal = reason.starts_with("`==`") || reason.starts_with("`!=`");
            let why = match equal {
                true => " does not compile outside an `expect` yet: `match` on it",
                false => " does not compile yet",
            };
            (reason + why, span)
        }
        Lowering::Unsupported {
            construct,
            reason,
            span,
        } => (
            format!("the backend does not lower {construct} yet: {reason}"),
            span,
        ),
        Lowering::Blocked { why, span } => (why, span),
        Lowering::Lowered(_) => unreachable!("only a refusal is told"),
    };
    let named = reached.and_then(|def| crate::resolve::declaration(cx.hirs, def));
    Why {
        why: match named {
            Some(decl) => format!("in `{}`, which the test reaches: {why}", decl.name),
            None => why,
        },
        at: Some((reached.map_or(unit, |def| def.unit), span)),
    }
}

/// **What the test reaches that a host of tests does not give it** (ADR-0465),
/// at the line of the test's that reaches it.
///
/// A query, a resource, a subscription or a predicate first, which an app's host
/// runs, and asks things of before it does: as a function it would answer what no page is answered. Then
/// any effect, since what performs one may have a body that stands for the
/// host's: `clock.now()` was 0.
fn not_given(cx: &Context<'_>, inference: &Inference<'_>, test: DefId) -> Option<Why> {
    let decl = crate::resolve::declaration(cx.hirs, test)?;
    let body = cx.hirs[test.unit].body(decl.body?);
    for (e, def) in named(cx, inference, test) {
        // A function by itself, and whatever it reaches in turn.
        let mut seen = BTreeSet::new();
        let mut left = vec![def];
        while let Some(reached) = left.pop() {
            if !seen.insert(reached) {
                continue;
            }
            let Some(asked) = crate::resolve::declaration(cx.hirs, reached) else {
                continue;
            };
            let through = match crate::resolve::declaration(cx.hirs, def) {
                Some(first) if reached != def => format!(" through `{}`", first.name),
                _ => String::new(),
            };
            let name = &asked.name;
            let why = match asked.kind {
                kind @ (DeclKind::Query | DeclKind::Resource | DeclKind::Subscription) => format!(
                    "it reads the {} `{name}`{through}, and a test runs none yet: move what it \
                     computes into a function, and test that",
                    crate::check::described(kind).trim_start_matches("a ")
                ),
                DeclKind::Predicate => format!(
                    "it asks the predicate `{name}`{through}, which the app's host answers of the \
                     reader: move what it decides into a function, and test that"
                ),
                _ => {
                    left.extend(named(cx, inference, reached).into_iter().map(|(_, d)| d));
                    continue;
                }
            };
            return Some(Why {
                why,
                at: Some((test.unit, body.expr_span(e))),
            });
        }
    }
    let performed = inference.performed_of(test)?;
    let source = performed.sources.iter().min_by_key(|s| s.span.start)?;
    Some(Why {
        why: format!(
            "it performs `{}`: {}. A test has no table, no signed-in user, no clock and no log: \
             give a function the value it needs, and test that",
            source.effect,
            source.via.describe()
        ),
        at: Some((test.unit, source.span.clone())),
    })
}

/// Each declaration the body of `def` names, and where, in the order written:
/// called, read by `query`, or passed as a value.
fn named(cx: &Context<'_>, inference: &Inference<'_>, def: DefId) -> Vec<(ExprId, DefId)> {
    use crate::resolve::Namespace;
    let Some(body) = crate::resolve::declaration(cx.hirs, def).and_then(|d| d.body) else {
        return Vec::new();
    };
    let body = cx.hirs[def.unit].body(body);
    let lexical = inference.lexical(def.unit, DeclId(def.decl));
    body.walk()
        .into_iter()
        .filter_map(|e| {
            let path = match body.expr(e) {
                Expr::Name(_) | Expr::Field { .. }
                    if lexical.is_none_or(|l| l.unbound_path(body, e)) =>
                {
                    crate::effects::path_of(body, e)
                }
                Expr::Keyword { modifiers, .. } => modifiers.first()?.clone(),
                _ => return None,
            };
            [Namespace::Term, Namespace::Predicate]
                .into_iter()
                .find_map(|ns| match cx.ws.resolve_path_in(def.unit, ns, &path) {
                    Resolution::Local(def) | Resolution::Imported { def, .. } => Some((e, def)),
                    _ => None,
                })
        })
        .collect()
}

/// **What of `function` the encoder is known not to write yet**, in the
/// program's words: asked only where it refused the test.
fn unencoded(cx: &Context<'_>, function: &Function) -> Option<String> {
    all_code(function).find_map(|i| match i {
        Instr::Variant {
            case,
            ty: Type::Result(ok, err),
            ..
        } if [(BuiltinCase::Ok, ok), (BuiltinCase::Err, err)]
            .iter()
            .any(|(c, held)| c == case && ***held == Type::Unit) =>
        {
            Some(format!(
                "it makes `{case:?}(())`, and a `()` held in another value does not compile yet"
            ))
        }
        Instr::Construct { ty, args, .. } if args.is_empty() => {
            let name = crate::backend::lower::written(cx.sigs, ty);
            Some(format!(
                "it makes `{} {{}}`, and a record of no fields does not compile yet",
                name.trim_matches('`')
            ))
        }
        _ => None,
    })
}

/// Every instruction of a test's code: its own, and its callees'.
fn all_code(function: &Function) -> impl Iterator<Item = &Instr> {
    std::iter::once(function)
        .chain(&function.callees)
        .chain(function.closures.iter().map(|c| &c.function))
        .flat_map(|f| &f.blocks)
        .flat_map(|block| ir::all_instrs(&block.instrs))
}

/// One function a test is given by its host.
struct Given {
    callable: CallableImport,
    interface: Interface,
}

/// **Every function the test's code calls across**, and no other. What a host
/// of tests answers is `pw:test`'s: a test that reaches anything else of the
/// platform's is refused, by its name, rather than given an answer nobody
/// chose.
fn given(
    cx: &Context<'_>,
    declaration: DefId,
    function: &Function,
    expects: &[Expected],
    span: &Span,
) -> Result<Vec<Given>, Why> {
    let mut called: BTreeMap<ImportId, usize> = BTreeMap::new();
    for i in all_code(function) {
        if let Instr::ImportCall { import, .. } = i {
            *called.entry(import.clone()).or_default() += 1;
        }
    }
    let named = |def: DefId| cx.sigs.path_of(def).map(str::to_string);
    let mut out = Vec::new();
    for (id, times) in called {
        let n = (id.interface == EXPECT_INTERFACE)
            .then(|| id.name.strip_prefix('e')?.parse::<usize>().ok())
            .flatten();
        // Each is called at one place, its `expect`'s: at another too, a
        // function of the program's says it is the host's.
        let Some(expected) = n.and_then(|n| expects.get(n)).filter(|_| times == 1) else {
            return Err(Why::of_the_test(format!(
                "it reaches `{}`, which a test is not given: a test runs the program's own \
                 functions, and has no table, no signed-in user, no clock and no log",
                id.qualified()
            )));
        };
        let not_compared = |what: String| Why {
            why: what,
            at: Some((declaration.unit, expected.span.clone())),
        };
        let params = expected.params();
        let typed = match uncompared(cx, &expected.ty) {
            Some(why) => return Err(not_compared(why)),
            None => params
                .iter()
                .map(|t| ResolvedType::inferred(&key_of(t)?, &named, span))
                .map(|t| t.map(TypeResolution::Resolved))
                .collect::<Option<Vec<_>>>()
                .ok_or_else(|| {
                    not_compared("what it compares is of a type no declaration fixes".to_string())
                })?,
        };
        out.push(Given {
            callable: CallableImport {
                id,
                callee: declaration,
                binding: ImportBinding::PlatformHost,
                signature: BackendSignature {
                    params,
                    result: Type::Unit,
                },
                required_capabilities: Vec::new(),
            },
            interface: Interface {
                params: typed.into_iter().map(Some).collect(),
                returns: None,
            },
        });
    }
    Ok(out)
}

/// **Why a run cannot compare two values of `ty`**, if it cannot: a component
/// hands its host no function, no `()` but one a result holds, `Ok(())`, and no
/// record or case of a type that is given another, `Held<Int>`. An opaque type,
/// `Money<USD>`, crosses as what it is made of.
fn uncompared(cx: &Context<'_>, ty: &Type) -> Option<String> {
    let written = |t: &Type| crate::backend::lower::written(cx.sigs, t);
    let opaque = |def| {
        cx.sigs
            .type_decl(def)
            .is_some_and(|d| d.representation.is_some())
    };
    let mut why = None;
    // The sides a result crosses with no payload for (ADR-0485), each walked after it.
    let mut empty_sides = 0;
    ty.walk(&mut |t| {
        let part = match t {
            Type::Result(ok, err) => {
                empty_sides += [ok, err]
                    .iter()
                    .filter(|t| *t.as_ref() == Type::Unit)
                    .count();
                return;
            }
            Type::Unit if empty_sides > 0 => {
                empty_sides -= 1;
                return;
            }
            Type::Function(..) => "a function is not a value that can be compared or shown".into(),
            Type::Unit => "a `()` has no form a component can hand its host".into(),
            Type::Nominal(def, args) if !args.is_empty() && !opaque(*def) => format!(
                "{}, a type that is given another, has no form a component can hand its host",
                written(t)
            ),
            _ => return,
        };
        why.get_or_insert(part);
    });
    why.map(|part: String| format!("a run cannot compare values of {} yet: {part}", written(ty)))
}

/// What the host admits a test by, as it admits a component of the app: the
/// one capability, and the functions it is given.
fn contract(component_id: &str, given: &[Given]) -> crate::contract::ComponentContract {
    use crate::contract::{Capability, Export, Import, ImportKind, Ownership};
    let reports = Capability::parse(CAPABILITY);
    let imports = given
        .iter()
        .map(|g| Import {
            interface: g.callable.id.interface.clone(),
            name: g.callable.id.name.clone(),
            capability: reports.name(),
            capabilities: vec![reports.clone()],
            signature: None,
            owner: Ownership::Platform,
            kind: ImportKind::HostCapability,
            bounded: Vec::new(),
            event: None,
            invalidates: None,
            every: Vec::new(),
            reads: None,
            schedules: None,
        })
        .collect();
    let exports = vec![Export {
        name: EXPORT.to_string(),
        kind: "test".to_string(),
        binding: crate::binding::BindingSupport {
            local: crate::binding::LocalSupport::Direct,
            remote: crate::binding::RemoteSupport::Transferable,
        },
        component: Some(crate::wit::component_export(component_id, EXPORT)),
    }];
    crate::contract::ComponentContract {
        component_id: component_id.to_string(),
        capability_mapping: crate::contract::CAPABILITY_MAPPING,
        abi_schema: String::new(),
        required_capabilities: vec![reports],
        allowed_placements: vec!["origin".to_string()],
        imports,
        exports,
    }
}

/// A lowered type's identity, as the WIT generator reads one.
fn key_of(ty: &Type) -> Option<TypeKey> {
    let all = |types: &[&Type]| types.iter().map(|t| key_of(t)).collect::<Option<Vec<_>>>();
    Some(match ty {
        Type::Int => TypeKey::Primitive(Primitive::Int),
        Type::Float => TypeKey::Primitive(Primitive::Float),
        Type::Bool => TypeKey::Primitive(Primitive::Bool),
        Type::Str => TypeKey::Primitive(Primitive::Str),
        Type::Unit => TypeKey::Primitive(Primitive::Unit),
        Type::Nominal(def, args) => TypeKey::Nominal(*def, all(&args.iter().collect::<Vec<_>>())?),
        Type::Result(a, b) => TypeKey::Builtin(Builtin::Result, all(&[a, b])?),
        Type::Option(a) => TypeKey::Builtin(Builtin::Option, all(&[a])?),
        Type::List(a) => TypeKey::Builtin(Builtin::List, all(&[a])?),
        Type::Map(a, b) => TypeKey::Builtin(Builtin::Map, all(&[a, b])?),
        Type::Set(a) => TypeKey::Builtin(Builtin::Set, all(&[a])?),
        Type::Function(..) => return None,
    })
}

/// The program's types a test's values are of, each described once.
struct Types<'a> {
    program: &'a ir::Program,
    found: Vec<(DefId, Vec<Type>)>,
    declared: Vec<Declared>,
}

impl Types<'_> {
    fn shown(&mut self, ty: &Type) -> Shown {
        match ty {
            Type::Int => Shown::Int,
            Type::Float => Shown::Float,
            Type::Bool => Shown::Bool,
            Type::Str => Shown::String,
            // A function's value is refused where it is expected.
            Type::Unit | Type::Function(..) => Shown::Unit,
            Type::Option(a) => Shown::Option(Box::new(self.shown(a))),
            Type::Result(a, b) => Shown::Result(Box::new(self.shown(a)), Box::new(self.shown(b))),
            Type::List(a) => Shown::List(Box::new(self.shown(a))),
            Type::Map(a, b) => Shown::Map(Box::new(self.shown(a)), Box::new(self.shown(b))),
            Type::Set(a) => Shown::Set(Box::new(self.shown(a))),
            Type::Nominal(def, args) => self.nominal(*def, args),
        }
    }

    fn nominal(&mut self, def: DefId, args: &[Type]) -> Shown {
        if let Some(i) = self
            .found
            .iter()
            .position(|(d, a)| *d == def && a.as_slice() == args)
        {
            return Shown::Declared(i);
        }
        let Some(t) = self
            .program
            .types
            .iter()
            .find(|t| t.def == def && t.args.as_slice() == args)
        else {
            return Shown::Unit;
        };
        // Its place is taken first, so a type that contains itself names it.
        let at = self.declared.len();
        self.found.push((def, args.to_vec()));
        self.declared.push(Declared::Opaque {
            name: t.name.clone(),
            of: Shown::Unit,
        });
        let name = t.name.clone();
        let mut all = |types: &[Type]| types.iter().map(|t| self.shown(t)).collect::<Vec<_>>();
        let declared = match &t.shape {
            ir::Shape::Record { fields } => {
                let types: Vec<Type> = fields.iter().map(|(_, t)| t.clone()).collect();
                let names = fields.iter().map(|(n, _)| n.clone());
                Declared::Record {
                    name,
                    fields: names.zip(all(&types)).collect(),
                }
            }
            ir::Shape::Variant { cases } => Declared::Sum {
                name,
                cases: cases.iter().map(|(n, f)| (n.clone(), all(f))).collect(),
            },
            ir::Shape::Alias(of) => Declared::Opaque {
                name,
                of: self.shown(of),
            },
        };
        self.declared[at] = declared;
        Shown::Declared(at)
    }
}

fn line_of(src: &str, at: usize) -> usize {
    1 + src.as_bytes()[..at.min(src.len())]
        .iter()
        .filter(|b| **b == b'\n')
        .count()
}

/// An expression as written, its lines joined by a space each. The spaces
/// within a line stay: they may be a string's.
fn on_one_line(text: &str) -> String {
    text.lines().map(str::trim).collect::<Vec<_>>().join(" ")
}

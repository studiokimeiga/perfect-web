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
    self, BackendSignature, CallableImport, Function, ImportBinding, ImportId, Instr, Lowering,
    Type,
};
use crate::backend::lower::Expected;
use crate::binding::Interface;
use crate::check::Unit;
use crate::codes;
use crate::diagnostics::{Detector, Diagnostic, Related, Repair, Severity};
use crate::hir::{DeclId, DeclKind, Expr, Hir, Span};
use crate::resolve::DefId;
use crate::resolved::{Builtin, Primitive, ResolvedType, TypeKey, TypeResolution};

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
/// `expect` is the test's own, and each name is one test's.
pub fn check(hir: &Hir) -> Vec<Diagnostic> {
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
    pub line: usize,
    pub why: String,
}

/// One `expect`, and how what it reports is read.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Expectation {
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
    crate::program::with_backend(&units, |checked| {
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
                match compiled(cx, &idents, unit, id, at) {
                    Ok(built) => {
                        test.contract = Some(built.contract);
                        test.component = format!("test-{at}.wasm");
                        test.expects = built
                            .expects
                            .iter()
                            .map(|(e, shown)| Expectation {
                                line: line_of(&u.src, e.span.start),
                                text: on_one_line(&u.src[e.span.clone()]),
                                compares: e.compares.clone(),
                                shown: shown.clone(),
                            })
                            .collect();
                        test.types = built.types;
                        suite.components.push(built.bytes);
                    }
                    Err((why, span)) => {
                        let start = span.map_or(decl.name_span.start, |s| s.start);
                        test.refused = Some(Refused {
                            line: line_of(&u.src, start),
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

type Why = (String, Option<Span>);

fn compiled(
    cx: &crate::backend::lower::Context<'_>,
    idents: &BTreeMap<DefId, String>,
    unit: usize,
    id: DeclId,
    at: usize,
) -> Result<Compiled, Why> {
    let hir = cx.hirs[unit];
    let declaration = DefId { unit, decl: id.0 };
    let span = hir.decl_span(id);
    if let Some(query) = query_read(hir, id) {
        return Err((
            "it reads a query, which a test does not run yet: move what the query computes \
             into a function, and test that"
                .to_string(),
            Some(query),
        ));
    }
    let (function, expects) = match crate::backend::lower::test(cx, unit, id, span.clone()) {
        Lowering::Lowered(lowered) => lowered,
        Lowering::Unsupported { span, .. } | Lowering::Blocked { span, .. }
            if span.end > hir.decl_span(id).end || span.start < hir.decl_span(id).start =>
        {
            // The refused construct is in a function the test calls: said of
            // the test, since a line of another file would mislead.
            let why = crate::backend::lower::test(cx, unit, id, hir.decl_span(id)).to_string();
            return Err((why, None));
        }
        Lowering::Unsupported {
            construct,
            span,
            reason,
        } => {
            return Err((
                format!("the backend does not lower {construct} yet: {reason}"),
                Some(span),
            ));
        }
        Lowering::Blocked { why, span } => return Err((why, Some(span))),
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
    .map_err(|e| {
        (
            format!("what it reports has no form at a boundary: {e}"),
            None,
        )
    })?;
    let contract = contract(&component_id, &given);
    let mut program = crate::backend::lower::program_of(cx, vec![function]);
    program.imports = given.into_iter().map(|g| g.callable).collect();
    let component = crate::backend::component::compile_test(&wit, &world, &program, idents)
        .map_err(|why| (why, None))?;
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

/// Where a test reads a query, as a page does: how one is to be written
/// (ADR-0465, "Next"), and refused in a person's words until it runs.
fn query_read(hir: &Hir, id: DeclId) -> Option<Span> {
    let body = hir.body(hir.decl(id).body?);
    body.walk().into_iter().find_map(|e| match body.expr(e) {
        Expr::Keyword { keyword, .. } if keyword == "query" => Some(body.expr_span(e)),
        _ => None,
    })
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
    cx: &crate::backend::lower::Context<'_>,
    declaration: DefId,
    function: &Function,
    expects: &[Expected],
    span: &Span,
) -> Result<Vec<Given>, Why> {
    let compiled = std::iter::once(function)
        .chain(&function.callees)
        .chain(function.closures.iter().map(|c| &c.function));
    let mut called: BTreeSet<ImportId> = BTreeSet::new();
    for block in compiled.flat_map(|f| &f.blocks) {
        for i in ir::all_instrs(&block.instrs) {
            if let Instr::ImportCall { import, .. } = i {
                called.insert(import.clone());
            }
        }
    }
    let named = |def: DefId| cx.sigs.path_of(def).map(str::to_string);
    let mut out = Vec::new();
    for id in called {
        let n = (id.interface == EXPECT_INTERFACE)
            .then(|| id.name.strip_prefix('e')?.parse::<usize>().ok())
            .flatten();
        let Some(expected) = n.and_then(|n| expects.get(n)) else {
            return Err((
                format!(
                    "it reaches `{}`, which a test is not given: a test runs the program's own \
                     functions, and has no table, no signed-in user and no clock",
                    id.qualified()
                ),
                None,
            ));
        };
        let params = expected.params();
        let typed = params
            .iter()
            .map(|t| ResolvedType::inferred(&key_of(t)?, &named, span))
            .map(|t| t.map(TypeResolution::Resolved))
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| {
                (
                    "what this compares is of a type no declaration fixes".to_string(),
                    Some(expected.span.clone()),
                )
            })?;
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

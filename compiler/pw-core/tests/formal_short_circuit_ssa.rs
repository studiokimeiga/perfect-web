//! Export the checked HIR and actual backend SSA for the Lean validator.
//!
//! This adapter is intentionally small and fail-closed. The validator, not
//! this Rust file, interprets SSA references, compares regions and decides
//! the certificate. The ordinary workspace test exercises the exporter;
//! the research workflow supplies Lean and checks the emitted certificates.

use std::fmt::Write as _;

use pw_core::backend::ir::{BinaryOp, Const, Function, Instr, Terminator, Type, ValueId};
use pw_core::backend::lower::{Checked, program_by_declaration};
use pw_core::check::Unit;
use pw_core::hir::{BinOp, Body, DeclId, DeclKind, Expr, ExprId, Literal};
use pw_core::lexical::{Binder, Lexical};
use pw_core::resolve::{DefId, Namespace, Resolution};
use pw_core::resolved::Primitive;

const CASES: &str = include_str!("../../../research/verification/short-circuit/cases.tsv");
type Projection<T> = Result<T, &'static str>;

fn units(text: &str) -> Vec<Unit> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut paths = Vec::new();
    for dir in ["packages/pw-std", "packages/pw-platform-web"] {
        paths.extend(
            std::fs::read_dir(root.join(dir))
                .expect("read library")
                .map(|p| p.expect("entry").path())
                .filter(|p| p.extension().is_some_and(|x| x == "pw")),
        );
    }
    paths.sort();
    let unit = |path: String, src: String| Unit {
        hir: pw_core::lower::lower_file(&src, &pw_syntax::parse_tree(&src).green),
        path,
        src,
    };
    let mut units: Vec<_> = paths
        .into_iter()
        .map(|p| {
            unit(
                p.display().to_string(),
                std::fs::read_to_string(&p).expect("read file"),
            )
        })
        .collect();
    units.push(unit("logic.pw".into(), text.into()));
    units
}

fn suite() -> Vec<Unit> {
    let mut program = String::from("module logic\n\n");
    let mut count = 0;
    for (i, row) in CASES.lines().skip(50).enumerate() {
        let (expr, _) = row.split_once('\t').expect("expression and oracle");
        writeln!(
            program,
            "public query Case{i}(flag: Bool, x: Int, y: Int) -> Bool {{ {expr} }}\n"
        )
        .unwrap();
        count += 1;
    }
    assert_eq!(count, 42);
    // Distinct arithmetic subtrees are needed to detect reordering.
    // The parameter names in Renamed deliberately differ from the model;
    // only resolved binder positions determine which input a name denotes.
    program.push_str(
        "public query Order(flag: Bool, x: Int, y: Int) -> Bool { ((x + 1) > (y + 2)) }\n\
         public query Renamed(gate: Bool, first: Int, second: Int) -> Bool { (gate & (first > second)) }\n\
         public query Outside(flag: Bool, x: Int, y: Int) -> Bool { if flag { true } else { false } }\n",
    );
    units(&program)
}

struct Source<'a> {
    body: &'a Body,
    lexical: Lexical,
    ws: &'a pw_core::resolve::Workspace,
    unit: usize,
}

impl Source<'_> {
    fn num(&self, e: ExprId) -> Projection<String> {
        match self.body.expr(e) {
            Expr::Block { stmts } if stmts.len() == 1 => self.num(stmts[0]),
            Expr::Name(_) => match self.lexical.binder(e) {
                Some(Binder::Param(1)) => Ok("Pleris.NumExpr.x".into()),
                Some(Binder::Param(2)) => Ok("Pleris.NumExpr.y".into()),
                _ => Err("unsupported numeric binding"),
            },
            Expr::Literal(Literal::Int(n)) => {
                let n = n.parse::<i64>().map_err(|_| "unsupported integer")?;
                Ok(format!("(Pleris.NumExpr.lit ({n}))"))
            }
            Expr::Binary {
                op: BinOp::Add,
                lhs,
                rhs,
            } => Ok(format!(
                "(Pleris.NumExpr.add {} {})",
                self.num(*lhs)?,
                self.num(*rhs)?
            )),
            _ => Err("unsupported numeric HIR"),
        }
    }

    fn logic(&self, e: ExprId) -> Projection<String> {
        let atom = |a: &str| format!("(Pleris.Expr.atom {a})");
        match self.body.expr(e) {
            Expr::Block { stmts } if stmts.len() == 1 => self.logic(stmts[0]),
            Expr::Name(n) => match self.lexical.binder(e) {
                Some(Binder::Param(0)) => Ok(atom("Pleris.Atom.flag")),
                None if (n == "true" || n == "false")
                    && matches!(
                        self.ws.resolve_in(self.unit, Namespace::Term, n),
                        Resolution::Unresolved
                    ) =>
                {
                    Ok(atom(&format!("(Pleris.Atom.lit {n})")))
                }
                _ => Err("unsupported Boolean binding"),
            },
            Expr::Binary {
                op: BinOp::Cmp(op),
                lhs,
                rhs,
            } if op == ">" => Ok(atom(&format!(
                "(Pleris.Atom.gt {} {})",
                self.num(*lhs)?,
                self.num(*rhs)?
            ))),
            Expr::Binary {
                op: op @ (BinOp::And | BinOp::Or),
                lhs,
                rhs,
            } => {
                let op = if *op == BinOp::And { "both" } else { "either" };
                Ok(format!(
                    "(Pleris.Expr.{op} {} {})",
                    self.logic(*lhs)?,
                    self.logic(*rhs)?
                ))
            }
            _ => Err("unsupported Boolean HIR"),
        }
    }
}

fn source(checked: &Checked<'_>, def: DefId) -> Projection<String> {
    let cx = checked.context();
    let hir = cx.hirs[def.unit];
    let id = DeclId(def.decl);
    let decl = hir.decl(id);
    if decl.kind != DeclKind::Query
        || !decl.type_params.is_empty()
        || !decl.policies.is_empty()
        || !decl.children.is_empty()
    {
        return Err("unsupported declaration");
    }
    let sig = cx.sigs.by_def(def).ok_or("missing resolved signature")?;
    let primitive =
        |ty: &Option<pw_core::resolved::TypeResolution>| ty.as_ref()?.resolved()?.as_primitive();
    if sig.params.iter().map(primitive).collect::<Vec<_>>()
        != [
            Some(Primitive::Bool),
            Some(Primitive::Int),
            Some(Primitive::Int),
        ]
        || primitive(&sig.returns) != Some(Primitive::Bool)
        || !sig.effects.is_empty()
    {
        return Err("unsupported resolved signature");
    }
    let body = hir.body(decl.body.ok_or("missing body")?);
    // Use the same resolved binder identities as semantic checking, but no
    // backend lowering helper. Unknown names and unsupported nodes stop here.
    let lexical = Lexical::build_in(hir, id).ok_or("missing lexical resolution")?;
    Source {
        body,
        lexical,
        ws: cx.ws,
        unit: def.unit,
    }
    .logic(body.root)
}

// Encode every actual instruction and the region's yielded ValueId.
// The adapter neither rewrites nor normalizes them. Parentheses and numeric
// tokens are constructed from typed data; user-written names are never code.
fn code(instrs: &[Instr], result: ValueId) -> Projection<String> {
    let mut tail = format!("(.ret {})", result.0);
    for i in instrs.iter().rev() {
        tail = match i {
            Instr::Const {
                result,
                value: Const::Int(n),
                ty: Type::Int,
            } => format!("(.intConst {} ({n}) {tail})", result.0),
            Instr::Const {
                result,
                value: Const::Bool(b),
                ty: Type::Bool,
            } => format!("(.boolConst {} {b} {tail})", result.0),
            Instr::Binary {
                result,
                op: BinaryOp::Add,
                lhs,
                rhs,
                ty: Type::Int,
            } => format!("(.add {} {} {} {tail})", result.0, lhs.0, rhs.0),
            Instr::Binary {
                result,
                op: BinaryOp::Gt,
                lhs,
                rhs,
                ty: Type::Bool,
            } => format!("(.gt {} {} {} {tail})", result.0, lhs.0, rhs.0),
            Instr::If {
                result,
                cond,
                then,
                els,
                ty: Type::Bool,
            } => format!(
                "(.branch {} {} {} {} {tail})",
                result.0,
                cond.0,
                code(&then.instrs, then.value)?,
                code(&els.instrs, els.value)?
            ),
            _ => return Err("unsupported IR instruction or type"),
        };
    }
    Ok(tail)
}

fn target(f: &Function) -> Projection<(String, String)> {
    if f.ret != Type::Bool
        || f.params.iter().map(|(_, t)| t).collect::<Vec<_>>()
            != [&Type::Bool, &Type::Int, &Type::Int]
        || !f.capabilities.is_empty()
        || !f.instance.is_empty()
        || !f.callees.is_empty()
        || !f.closures.is_empty()
    {
        return Err("unsupported IR signature or metadata");
    }
    let [block] = f.blocks.as_slice() else {
        return Err("unsupported block count");
    };
    if block.id.0 != 0 {
        return Err("unsupported entry block");
    }
    let Terminator::Return(value) = &block.terminator else {
        return Err("unsupported terminator");
    };
    let [(flag, _), (x, _), (y, _)] = f.params.as_slice() else {
        return Err("unsupported parameters");
    };
    Ok((
        format!("⟨{}, {}, {}⟩", flag.0, x.0, y.0),
        code(&block.instrs, *value)?,
    ))
}

fn candidate(out: &mut String, name: &str, e: &str, f: &Function, expected: bool) {
    let (params, code) = target(f).expect("supported actual IR");
    writeln!(
        out,
        "theorem {name} : Pleris.Certificate.validate {params} {e} {code} = {expected} := by decide"
    )
    .unwrap();
}

fn find(functions: &[Function], def: DefId) -> &Function {
    let mut hits = functions.iter().filter(|f| f.def == def);
    let f = hits.next().expect("the exact declaration lowered");
    assert!(hits.next().is_none(), "one function per declaration");
    f
}

fn write_requested(var: &str, out: &str) {
    if let Some(path) = std::env::var_os(var) {
        std::fs::write(path, out).expect("write generated certificates");
    }
}

// Exercise the actual checked program and every supported source declaration.
// No test result or expected output is used to construct the HIR or SSA.
#[test]
fn export_actual_certificates() {
    let units = suite();
    let unit = units.len() - 1;
    let out = pw_core::program::with_semantic_program(&units, |checked| {
        let (p, refusals) = program_by_declaration(checked);
        let hir = checked.context().hirs[unit];
        let mut out = String::from("import Certificate\n");
        let mut accepted = 0;
        let mut outside = 0;
        for (id, decl) in hir.all_decls().filter(|(_, d)| d.kind == DeclKind::Query) {
            let def = DefId { unit, decl: id.0 };
            assert!(!refusals.iter().any(|(d, _)| *d == def));
            let f = find(&p.functions, def);
            if decl.name == "Outside" {
                assert_eq!(source(checked, def), Err("unsupported Boolean HIR"));
                // A valid compiler output, explicitly unsupported by this
                // source fragment, must never receive a positive certificate.
                target(f).expect("the real if lowered");
                outside += 1;
                continue;
            }
            let canonical_name = (0..42)
                .map(|i| format!("Case{i}"))
                .chain(["Order".to_owned(), "Renamed".to_owned()])
                .find(|n| n == &decl.name)
                .expect("known candidate name");
            let e = source(checked, def).expect("known fragment");
            candidate(&mut out, &format!("actual_{canonical_name}"), &e, f, true);
            accepted += 1;
        }
        assert_eq!((accepted, outside), (44, 1));
        out
    })
    .expect("actual sources checked");
    assert_eq!(
        out.lines().filter(|l| l.starts_with("theorem ")).count(),
        44
    );
    write_requested("PLERIS_SSA_ACTUAL", &out);
    if let Some(dir) = std::env::var_os("PLERIS_JS_ARTIFACTS") {
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).expect("artifact directory");
        let names = (0..42)
            .map(|i| format!("Case{i}"))
            .chain(["Order".to_owned(), "Renamed".to_owned()]);
        for name in names {
            let id = format!("logic.{name}");
            let text = pw_core::backend::js_pure::module(&units, &id)
                .expect("emit actual JavaScript module");
            std::fs::write(dir.join(format!("{name}.mjs")), text).expect("write actual module");
        }
        println!("44 actual JavaScript modules exported");
    }
    println!("44 actual HIR/IR candidates; 1 explicitly unsupported source");
}

// Mutate actual lowered Functions, not a second fabricated IR generator.
// Each is otherwise supported by the serializer and has a false certificate
// checked by Lean. The shape checks make the mutation non-vacuous.
#[test]
fn export_corrupted_certificates() {
    let units = suite();
    let unit = units.len() - 1;
    let out = pw_core::program::with_semantic_program(&units, |checked| {
        let (p, _) = program_by_declaration(checked);
        let hir = checked.context().hirs[unit];
        let lookup = |name: &str| {
            let (id, _) = hir.all_decls().find(|(_, d)| d.name == name).expect("case");
            let def = DefId { unit, decl: id.0 };
            (
                source(checked, def).expect("source"),
                find(&p.functions, def),
            )
        };
        let (e, original) = lookup("Case1");
        let mut out = String::from("import Certificate\n");

        let mut hoisted = original.clone();
        let mut last = hoisted.blocks[0].instrs.pop().expect("branch");
        let Instr::If { then, .. } = &mut last else {
            panic!("expected and branch");
        };
        assert!(!then.instrs.is_empty());
        hoisted.blocks[0].instrs.append(&mut then.instrs);
        hoisted.blocks[0].instrs.push(last);
        candidate(&mut out, "reject_hoisted_computation", &e, &hoisted, false);

        let mut swapped = original.clone();
        let Some(Instr::If { then, els, .. }) = swapped.blocks[0].instrs.last_mut() else {
            panic!("expected branch");
        };
        std::mem::swap(then, els);
        candidate(&mut out, "reject_swapped_arms", &e, &swapped, false);

        let mut wrong_input = original.clone();
        let x = wrong_input.params[1].0;
        let y = wrong_input.params[2].0;
        let Some(Instr::If { then, .. }) = wrong_input.blocks[0].instrs.last_mut() else {
            panic!("expected branch");
        };
        let lhs = then
            .instrs
            .iter_mut()
            .find_map(|i| match i {
                Instr::Binary {
                    op: BinaryOp::Add,
                    lhs,
                    ..
                } => Some(lhs),
                _ => None,
            })
            .expect("an addition");
        assert_eq!(*lhs, x);
        *lhs = y;
        candidate(&mut out, "reject_wrong_input", &e, &wrong_input, false);

        let mut wrong_return = original.clone();
        wrong_return.blocks[0].terminator = Terminator::Return(wrong_return.params[0].0);
        candidate(&mut out, "reject_wrong_return", &e, &wrong_return, false);

        let mut duplicate = original.clone();
        let id = duplicate.params[0].0;
        let Some(Instr::If { result, .. }) = duplicate.blocks[0].instrs.last_mut() else {
            panic!("expected branch");
        };
        *result = id;
        duplicate.blocks[0].terminator = Terminator::Return(id);
        candidate(
            &mut out,
            "reject_parameter_overwrite",
            &e,
            &duplicate,
            false,
        );

        let (e, original) = lookup("Order");
        let mut reordered = original.clone();
        let ins = &mut reordered.blocks[0].instrs;
        assert_eq!(ins.len(), 5);
        assert!(matches!(
            ins[1],
            Instr::Binary {
                op: BinaryOp::Add,
                ..
            }
        ));
        assert!(matches!(
            ins[3],
            Instr::Binary {
                op: BinaryOp::Add,
                ..
            }
        ));
        ins[..4].rotate_left(2);
        candidate(
            &mut out,
            "reject_reordered_arithmetic",
            &e,
            &reordered,
            false,
        );

        let mut extra = original.clone();
        extra.blocks[0].instrs.insert(
            0,
            Instr::Const {
                result: ValueId(u32::MAX),
                value: Const::Int(77),
                ty: Type::Int,
            },
        );
        candidate(&mut out, "reject_unused_instruction", &e, &extra, false);

        let mut unsupported = original.clone();
        unsupported.blocks[0].instrs.insert(
            0,
            Instr::Const {
                result: ValueId(u32::MAX),
                value: Const::Str("outside".into()),
                ty: Type::Str,
            },
        );
        assert_eq!(
            target(&unsupported),
            Err("unsupported IR instruction or type")
        );
        out
    })
    .expect("actual sources checked");
    assert_eq!(out.lines().filter(|l| l.starts_with("theorem ")).count(), 7);
    write_requested("PLERIS_SSA_CORRUPTED", &out);
    println!("7 corrupted actual IR candidates; 1 explicitly unsupported instruction");
}

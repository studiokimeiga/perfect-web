//! **An early `return`, `?`, and `for` loops, compiled** (ADR-0051).
//!
//! Until 2026-09-25 the backend refused all three: a body's value was its
//! last expression, and a compiled body bound each name once. Each query
//! runs as a component through the E8 host and is compared with Rust doing
//! the same.
//!
//! Until 2027-01-01 a name that a block bound was still bound after it. No
//! test bound one name twice, in a block and around it, so the functions that
//! do are generated here, and each is compared with an interpreter.

use std::collections::BTreeMap;

use pw_conformance::{Runnable, compile, units};
use pw_host::engine::Val;

const PROGRAM: &str = r#"module c

import List

public query Clamp(n: Int) -> Int {
    if n < 0 {
        return 0
    }
    if n > 100 {
        return 100
    }
    n
}

public query FirstEven(xs: List<Int>) -> Option<Int> {
    for x in xs {
        if x % 2 == 0 {
            return Some(x)
        }
    }
    None
}

public query Total(xs: List<Int>) -> Int {
    let mut total = 0
    for x in xs {
        total = total + x
    }
    total
}

public query Occurrences(words: List<String>, word: String) -> Int {
    let mut n = 0
    for w in words {
        if w == word {
            n = n + 1
        }
    }
    n
}

public query Ordered(xs: List<Int>) -> Int {
    let mut count = 0
    for a in xs {
        for b in xs {
            if a < b {
                count = count + 1
            }
        }
    }
    count
}

public query Joined(words: List<String>) -> String {
    let mut out = ""
    let mut first = true
    for w in words {
        if first {
            out = w
        } else {
            out = "{out}, {w}"
        }
        first = false
    }
    out
}

public query Held(o: Option<Int>) -> Int {
    let mut held = 1
    match o {
        Some(n) => { held = n }
        None => {}
    }
    if held > 9 {} else { held = held + 1 }
    for _x in [1, 2] {}
    nothing(held)
    held
}

fn nothing(n: Int) -> () {}

fn half(n: Int) -> Result<Int, String> {
    if n % 2 == 0 { Ok(n / 2) } else { Err("odd: {n}") }
}

public query Quarter(n: Int) -> Result<Int, String> {
    let h = half(n)?
    let q = half(h)?
    Ok(q)
}

public query SumOf(xs: List<Int>, i: Int, j: Int) -> Option<Int> {
    let a = List.get(xs, i)?
    let b = List.get(xs, j)?
    Some(a + b)
}

fn sign(n: Int) -> Int {
    if n < 0 {
        return -1
    }
    if n == 0 {
        return 0
    }
    1
}

public query Signs(xs: List<Int>) -> List<Int> { List.map(xs, sign) }

public query SignOf(n: Int) -> Int { sign(n) * 10 }

public query Doubled(n: Int) -> Int {
    let d = if n < 0 { return -1 } else { n * 2 }
    d + 1
}

public query Head(xs: List<Int>) -> Int {
    let first = match List.get(xs, 0) {
        None => return 0,
        Some(x) => x,
    }
    first * 100
}

public query Swapped(a: Int, b: Int) -> Int {
    let mut x = a
    let mut y = b
    let t = x
    x = y
    y = t
    x * 10 + y
}
"#;

fn call(id: &str, args: &[Val]) -> Result<Val, String> {
    Runnable::new(compile(&units(&[("c.pw", PROGRAM)]), id))
        .call(&BTreeMap::new(), args)
        .map(|mut out| out.remove(0))
}

fn int(n: i64) -> Val {
    Val::S64(n)
}

fn ints(xs: &[i64]) -> Val {
    Val::List(xs.iter().map(|x| int(*x)).collect())
}

fn words(ws: &[&str]) -> Val {
    Val::List(ws.iter().map(|w| Val::String(w.to_string())).collect())
}

fn some(v: Val) -> Val {
    Val::Option(Some(Box::new(v)))
}

#[test]
fn a_return_leaves_the_body_early() {
    for (n, want) in [
        (-5, 0),
        (0, 0),
        (42, 42),
        (100, 100),
        (101, 100),
        (i64::MAX, 100),
    ] {
        assert_eq!(call("c.Clamp", &[int(n)]), Ok(int(want)), "clamp({n})");
    }
}

#[test]
fn a_return_leaves_a_loop_and_the_body() {
    assert_eq!(
        call("c.FirstEven", &[ints(&[1, 3, 4, 6])]),
        Ok(some(int(4)))
    );
    assert_eq!(
        call("c.FirstEven", &[ints(&[1, 3, 5])]),
        Ok(Val::Option(None))
    );
    assert_eq!(call("c.FirstEven", &[ints(&[])]), Ok(Val::Option(None)));
}

#[test]
fn a_loop_updates_a_mutable_binding() {
    assert_eq!(call("c.Total", &[ints(&[1, 2, 3, 4])]), Ok(int(10)));
    assert_eq!(call("c.Total", &[ints(&[])]), Ok(int(0)));
    assert_eq!(
        call(
            "c.Occurrences",
            &[words(&["a", "b", "a", "人"]), Val::String("a".into())]
        ),
        Ok(int(2))
    );
    // Two loops, one inside the other: every ordered pair.
    assert_eq!(call("c.Ordered", &[ints(&[3, 1, 2])]), Ok(int(3)));
    assert_eq!(
        call("c.Joined", &[words(&["x", "y", "z"])]),
        Ok(Val::String("x, y, z".into()))
    );
    assert_eq!(call("c.Joined", &[words(&[])]), Ok(Val::String("".into())));
}

#[test]
fn a_branch_that_returns_takes_the_other_branchs_type() {
    // The `if`'s and the `match`'s values are bound, and one side returns:
    // it has no value, and the binding is the other side's type.
    assert_eq!(call("c.Doubled", &[int(5)]), Ok(int(11)));
    assert_eq!(call("c.Doubled", &[int(-5)]), Ok(int(-1)));
    assert_eq!(call("c.Head", &[ints(&[3, 4])]), Ok(int(300)));
    assert_eq!(call("c.Head", &[ints(&[])]), Ok(int(0)));
}

#[test]
fn a_read_is_a_copy_a_later_assignment_does_not_change() {
    // `t` is what `x` held when it was read. Were a read the variable
    // itself, `y = t` would give `y` the value `x` was just assigned.
    assert_eq!(call("c.Swapped", &[int(1), int(2)]), Ok(int(21)));
    assert_eq!(call("c.Swapped", &[int(7), int(-3)]), Ok(int(-23)));
}

/// `None => {}`. Until 2027-01-01 it checked, and the build said "the backend does not lower an
/// empty block yet".
#[test]
fn a_block_that_says_nothing_does_nothing() {
    for (o, want) in [(None, 2), (Some(4), 5), (Some(12), 12)] {
        let o = Val::Option(o.map(|n| Box::new(int(n))));
        assert_eq!(
            call("c.Held", std::slice::from_ref(&o)),
            Ok(int(want)),
            "{o:?}"
        );
    }
}

#[test]
fn a_question_mark_returns_the_failure() {
    let ok = |n: i64| Val::Result(Ok(Some(Box::new(int(n)))));
    let err = |s: &str| Val::Result(Err(Some(Box::new(Val::String(s.into())))));
    assert_eq!(call("c.Quarter", &[int(12)]), Ok(ok(3)));
    assert_eq!(call("c.Quarter", &[int(6)]), Ok(err("odd: 3")));
    assert_eq!(call("c.Quarter", &[int(7)]), Ok(err("odd: 7")));

    let xs = ints(&[10, 20, 30]);
    assert_eq!(
        call("c.SumOf", &[xs.clone(), int(0), int(2)]),
        Ok(some(int(40)))
    );
    assert_eq!(
        call("c.SumOf", &[xs.clone(), int(0), int(9)]),
        Ok(Val::Option(None))
    );
    assert_eq!(
        call("c.SumOf", &[xs, int(-1), int(0)]),
        Ok(Val::Option(None))
    );
}

#[test]
fn a_callee_that_returns_early_returns_from_itself() {
    // `sign` is compiled beside the export rather than inlined, so its
    // `return` leaves `sign` and not the query.
    assert_eq!(call("c.SignOf", &[int(-7)]), Ok(int(-10)));
    assert_eq!(call("c.SignOf", &[int(0)]), Ok(int(0)));
    assert_eq!(call("c.SignOf", &[int(9)]), Ok(int(10)));
    assert_eq!(call("c.Signs", &[ints(&[-2, 0, 5])]), Ok(ints(&[-1, 0, 1])));
}

/// Functions whose blocks bind again a name that is bound around them.
const SCOPES: &str = r#"module s

public query Statement(n: Int) -> Int {
    let x = 1
    if n > 0 {
        let x = 2
        let _y = x
    }
    x
}

public query Bare(n: Int) -> Int {
    let x = 3
    {
        let x = 4
        let _y = x
    }
    x + n
}

public query Assigned(n: Int) -> Int {
    let mut total = 0
    let x = 1
    if n > 0 {
        let mut x = 7
        x = x + 1
        total = x
    }
    total * 10 + x
}

public query Value(n: Int) -> Int {
    let x = 1
    let r = if n > 0 {
        let x = 20
        x + 1
    } else {
        x
    }
    r * 10 + x
}

public query Loop(n: Int) -> Int {
    let x = 1
    let mut sum = 0
    for x in [5, 6] {
        let y = x + n
        sum = sum + y
    }
    sum * 10 + x
}

public query Arm(n: Int) -> Int {
    let x = 1
    let some: Option<Int> = if n > 0 { Some(n) } else { None }
    let r = match some {
        Some(x) => x + 1,
        None => x,
    }
    r * 10 + x
}

public query Within(n: Int) -> Int {
    let x = 3
    let next: fn(Int) -> Int = (x: Int) => x + 1
    next(n) * 10 + x
}
"#;

#[test]
fn a_name_a_block_binds_ends_with_the_block() {
    for (query, over, otherwise) in [
        ("Statement", 1, 1),
        ("Bare", 8, 3),
        ("Assigned", 81, 1),
        ("Value", 211, 11),
        ("Loop", 211, 111),
        ("Arm", 61, 11),
        ("Within", 63, 13),
    ] {
        let id = format!("s.{query}");
        let ran = Runnable::new(compile(&units(&[("s.pw", SCOPES)]), &id));
        for (n, want) in [(5, over), (0, otherwise)] {
            let out = ran.call(&BTreeMap::new(), &[int(n)]);
            assert_eq!(out, Ok(vec![int(want)]), "{query}({n})");
        }
    }
}

/// A generated function's statement, over the names `a`, `b` and `c`.
enum Does {
    Let(&'static str, bool, Gives),
    Set(&'static str, Gives),
    If(i64, Vec<Does>),
    Block(Vec<Does>),
    For(&'static str, Vec<i64>, Vec<Does>),
}

enum Gives {
    Plus(&'static str, i64),
    /// `if n > k { .. } else { .. }`, each side its statements and what it gives.
    Either(i64, Box<[(Vec<Does>, Gives); 2]>),
}

/// The names in scope, the innermost last, and whether each can be assigned.
type Scope = Vec<(&'static str, bool)>;

struct Made {
    seed: u64,
}

impl Made {
    fn upto(&mut self, n: u64) -> u64 {
        self.seed = self
            .seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.seed >> 33) % n
    }

    fn name(&mut self) -> &'static str {
        ["a", "b", "c"][self.upto(3) as usize]
    }

    fn gives(&mut self, scope: &mut Scope, depth: u32) -> Gives {
        if depth == 0 || self.upto(3) > 0 {
            return Gives::Plus(self.name(), self.upto(9) as i64);
        }
        let over = self.upto(4) as i64;
        let mut side = || {
            let held = scope.len();
            let does = self.block(scope, depth - 1);
            let gives = self.gives(scope, 0);
            scope.truncate(held);
            (does, gives)
        };
        let sides = [side(), side()];
        Gives::Either(over, Box::new(sides))
    }

    fn block(&mut self, scope: &mut Scope, depth: u32) -> Vec<Does> {
        (0..1 + self.upto(3))
            .map(|_| self.does(scope, depth))
            .collect()
    }

    fn inside(&mut self, scope: &mut Scope, depth: u32) -> Vec<Does> {
        let held = scope.len();
        let does = self.block(scope, depth);
        scope.truncate(held);
        does
    }

    fn does(&mut self, scope: &mut Scope, depth: u32) -> Does {
        let (kind, name) = (self.upto(if depth == 0 { 3 } else { 7 }), self.name());
        let set = scope
            .iter()
            .rev()
            .find(|(n, _)| *n == name)
            .is_some_and(|(_, m)| *m);
        match kind {
            0 if set => Does::Set(name, self.gives(scope, 0)),
            0..=2 => {
                let (mutable, gives) = (self.upto(2) == 0, self.gives(scope, depth));
                scope.push((name, mutable));
                Does::Let(name, mutable, gives)
            }
            3 | 4 => Does::If(self.upto(4) as i64, self.inside(scope, depth - 1)),
            5 => Does::Block(self.inside(scope, depth - 1)),
            _ => {
                let over = (0..1 + self.upto(2)).map(|_| self.upto(9) as i64).collect();
                let held = scope.len();
                scope.push((name, false));
                let does = self.block(scope, depth - 1);
                scope.truncate(held);
                Does::For(name, over, does)
            }
        }
    }
}

/// The statements as the program writes them, each on its lines.
fn written(does: &[Does]) -> String {
    let mut out = String::new();
    for d in does {
        out += &match d {
            Does::Let(n, mutable, g) => {
                format!(
                    "let {}{n} = {}\n",
                    if *mutable { "mut " } else { "" },
                    said(g)
                )
            }
            Does::Set(n, g) => format!("{n} = {}\n", said(g)),
            Does::If(k, d) => format!("if n > {k} {{\n{}}}\n", written(d)),
            Does::Block(d) => format!("{{\n{}}}\n", written(d)),
            Does::For(n, xs, d) => format!("for {n} in {xs:?} {{\n{}}}\n", written(d)),
        };
    }
    out
}

fn said(g: &Gives) -> String {
    match g {
        Gives::Plus(n, k) => format!("{n} + {k}"),
        Gives::Either(k, sides) => {
            let [(d, g), (e, h)] = &**sides;
            let (then, els) = (written(d) + &said(g), written(e) + &said(h));
            format!("if n > {k} {{\n{then}\n}} else {{\n{els}\n}}")
        }
    }
}

/// What the statements do, each block's names gone where it ends.
fn run(does: &[Does], n: i64, held: &mut Vec<(&'static str, i64)>) {
    for d in does {
        let scope = held.len();
        match d {
            Does::Let(name, _, g) => {
                let v = value(g, n, held);
                held.push((name, v));
                continue;
            }
            Does::Set(name, g) => {
                let v = value(g, n, held);
                held.iter_mut()
                    .rev()
                    .find(|(m, _)| m == name)
                    .expect("bound")
                    .1 = v;
            }
            Does::If(k, d) if n > *k => run(d, n, held),
            Does::If(..) => {}
            Does::Block(d) => run(d, n, held),
            Does::For(name, xs, d) => {
                for x in xs {
                    held.push((name, *x));
                    run(d, n, held);
                    held.truncate(scope);
                }
            }
        }
        held.truncate(scope);
    }
}

fn value(g: &Gives, n: i64, held: &mut Vec<(&'static str, i64)>) -> i64 {
    match g {
        Gives::Plus(name, k) => held.iter().rev().find(|(m, _)| m == name).expect("bound").1 + k,
        Gives::Either(k, sides) => {
            let (does, gives) = &sides[usize::from(n <= *k)];
            let scope = held.len();
            run(does, n, held);
            let v = value(gives, n, held);
            held.truncate(scope);
            v
        }
    }
}

#[test]
fn generated_functions_bind_names_as_an_interpreter_does() {
    // Each query asks forty of them: what a query costs to compile is the program's size.
    const FUNCTIONS: usize = 160;
    const ASKED: usize = 40;
    let mut made = Made { seed: 20270101 };
    let start = || vec![("a", 100), ("b", 200), ("c", 300)];
    let mut program = "module g\n\n".to_string();
    let bodies: Vec<Vec<Does>> = (0..FUNCTIONS)
        .map(|i| {
            let mut scope: Scope = start().iter().map(|(n, _)| (*n, true)).collect();
            let body = (0..3)
                .flat_map(|_| made.block(&mut scope, 3))
                .collect::<Vec<_>>();
            program += &format!(
                "fn f{i}(n: Int) -> List<Int> {{\nlet mut a = 100\nlet mut b = 200\n\
                 let mut c = 300\n{}[a, b, c]\n}}\n\n",
                written(&body)
            );
            body
        })
        .collect();
    for q in 0..FUNCTIONS / ASKED {
        let asked: Vec<String> = (q * ASKED..(q + 1) * ASKED)
            .map(|i| format!("f{i}(n)"))
            .collect();
        program += &format!(
            "public query Q{q}(n: Int) -> List<List<Int>> {{\n[{}]\n}}\n\n",
            asked.join(", ")
        );
    }
    let of = units(&[("g.pw", &program)]);
    for (q, asked) in bodies.chunks(ASKED).enumerate() {
        let ran = Runnable::new(compile(&of, &format!("g.Q{q}")));
        for n in 0..5 {
            let out = ran
                .call(&BTreeMap::new(), &[int(n)])
                .expect("runs")
                .remove(0);
            let Val::List(out) = out else {
                panic!("a list, not {out:?}")
            };
            for (i, (does, got)) in asked.iter().zip(out).enumerate() {
                let mut held = start();
                run(does, n, &mut held);
                let last = |name| {
                    held.iter()
                        .rev()
                        .find(|(m, _)| *m == name)
                        .expect("bound")
                        .1
                };
                let want = ints(&["a", "b", "c"].map(last));
                assert_eq!(got, want, "f{}({n}):\n{}", q * ASKED + i, written(does));
            }
        }
    }
}

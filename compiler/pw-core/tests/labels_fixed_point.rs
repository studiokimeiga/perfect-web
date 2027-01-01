//! **A label reaches its fixed point, follows an early way out, and follows a
//! function value** (the ADR titled "A label is followed to its fixed point,
//! past an early return and through a function value").
//!
//! At `7b6f9c17` each of these checked clean:
//! - a secret joined to a binding that already carried a session's label, and
//!   one carried through eight assignments of a loop;
//! - a public log after a `return` or a `?` that a secret decided, in the same
//!   block, in the block around it and in a loop's next turn;
//! - a public log inside a function that was bound, passed, piped to or asked
//!   as a query, rather than called by its name;
//! - a function whose own body hands its secret to the function it is given;
//! - a helper with no effect row written, and one whose row names another
//!   level first.
//!
//! Each case is one function of a program, judged by what is reported inside
//! it, so a defect and its neighbours are read in the same check.

use pw_core::check::check_sources;

fn sources(src: &str) -> Vec<(String, String)> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut out = Vec::new();
    for d in [
        "packages/pw-std",
        "packages/pw-platform-web",
        "examples/lib",
    ] {
        let mut paths: Vec<std::path::PathBuf> = std::fs::read_dir(root.join(d))
            .unwrap_or_else(|e| panic!("{d}: {e}"))
            .map(|e| e.expect("entry").path())
            .filter(|p| p.extension().is_some_and(|x| x == "pw"))
            .collect();
        paths.sort();
        for p in paths {
            out.push((
                p.display().to_string(),
                std::fs::read_to_string(&p).expect("read"),
            ));
        }
    }
    out.push((
        "domain.pw".to_string(),
        std::fs::read_to_string(root.join("examples/domain.pw")).expect("domain.pw"),
    ));
    out.push(("t.pw".to_string(), src.to_string()));
    out
}

const IMPORTS: &str = "module t\n\nimport log\nimport secrets\nimport List\n\
     import context.{ current_session }\n\
     import capability.{ Payments, Private, Public, Secret, Session, SessionId }\n\
     import domain.{ OrderId }\n\n";

/// What a case must be told.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Told {
    /// PW5006, naming the secret: a value or a condition of a public log.
    Logged,
    /// PW5003: a secret in markup.
    Rendered,
    Nothing,
}

struct Case {
    name: &'static str,
    told: Told,
    source: String,
}

/// A function that holds a secret, `token`, with `body`.
fn audit(name: &'static str, told: Told, body: &str) -> Case {
    answering(name, told, "()", body)
}

fn answering(name: &'static str, told: Told, ret: &str, body: &str) -> Case {
    Case {
        name,
        told,
        source: format!(
            "fn {name}(order: OrderId) -> {ret} !{{ log<Public>, log<Private>, \
             secret<Payments>, session.read }} {{\n    \
             let token = secrets.payments()\n    {body}\n}}\n\n"
        ),
    }
}

/// A component that holds a secret, `key`, renders `shown`, and before that
/// runs `body`.
fn badge(name: &'static str, told: Told, body: &str) -> Case {
    Case {
        name,
        told,
        source: format!(
            "component {name}() {{\n    placement origin\n    \
             let key = secrets.payments()\n    {body}\n    view {{\n        \
             <div><p>{{\"{{shown}}\"}}</p></div>\n    }}\n}}\n\n"
        ),
    }
}

/// **Every case is told what it says, and nothing else is told.** One
/// program: `helpers`, then a declaration for each case. A diagnostic is the
/// case's whose text it points into, and one in a helper is nobody's.
fn judge(helpers: &str, cases: &[Case]) {
    let mut src = format!("{IMPORTS}{helpers}\n");
    let mut ranges = Vec::new();
    for c in cases {
        let from = src.len();
        src += &c.source;
        ranges.push(from..src.len());
    }
    let found: Vec<(usize, String)> = check_sources(&sources(&src))
        .into_iter()
        .filter(|(n, _)| n == "t.pw")
        .flat_map(|(_, ds)| ds)
        .map(|d| (d.primary_span.start, format!("{} {}", d.code, d.message)))
        .collect();
    let mut wrong = Vec::new();
    for (at, d) in &found {
        if !ranges.iter().any(|r| r.contains(at)) {
            wrong.push(format!("outside every case: {d}"));
        }
    }
    for (c, r) in cases.iter().zip(&ranges) {
        let said: Vec<&String> = found
            .iter()
            .filter(|(at, _)| r.contains(at))
            .map(|(_, d)| d)
            .collect();
        let code = match c.told {
            Told::Logged => "PW5006",
            Told::Rendered => "PW5003",
            Told::Nothing => {
                if !said.is_empty() {
                    wrong.push(format!("{}: expected nothing, got {said:?}", c.name));
                }
                continue;
            }
        };
        if said.is_empty()
            || !said.iter().all(|d| d.starts_with(code))
            || !said.iter().any(|d| d.contains("Secret<Payments>"))
        {
            wrong.push(format!("{}: expected {code}, got {said:?}", c.name));
        }
    }
    assert!(wrong.is_empty(), "{}\n\n{src}", wrong.join("\n"));
}

/// `v0` takes `from` at the end of each turn, and each turn begins by moving
/// it one binding on: `v{n}` holds it `n` turns later.
fn chain(name: &'static str, told: Told, n: usize, from: &str) -> Case {
    let mut b = String::new();
    for i in 0..=n {
        b += &format!("let mut v{i} = \"none\"\n    ");
    }
    b += "for t in [1, 2, 3] {\n        ";
    b += &format!("log.public(v{n})\n        ");
    for i in (1..=n).rev() {
        b += &format!("v{i} = v{}\n        ", i - 1);
    }
    b += &format!("v0 = {from}\n    }}");
    audit(name, told, &b)
}

#[test]
fn a_secret_is_followed_through_as_many_assignments_as_there_are() {
    use Told::*;
    judge(
        "",
        &[
            chain("seven", Logged, 7, "\"{token}\""),
            chain("eight", Logged, 8, "\"{token}\""),
            chain("thirty", Logged, 30, "\"{token}\""),
            chain("thirty_public", Nothing, 30, "\"{order}\""),
        ],
    );
}

#[test]
fn a_binding_keeps_every_label_a_later_round_finds() {
    use Told::*;
    // `t` is found to hold the key only once its assignment has been read,
    // and by then `shown` already carried the session.
    let late = "let s = current_session()\n    let mut t = \"none\"\n    t = \"{key}\"\n    ";
    judge(
        "",
        &[
            badge("AtOnce", Rendered, "let shown = \"{key}\""),
            badge(
                "ByLet",
                Rendered,
                &format!("{late}let shown = \"{{s}}{{t}}\""),
            ),
            badge(
                "ByMatch",
                Rendered,
                &format!("{late}let shown = match \"{{s}}{{t}}\" {{\n        x => x,\n    }}"),
            ),
            // A lambda's parameter, read where it is logged.
            audit(
                "by_lambda",
                Logged,
                "let s = current_session()\n    let mut t = \"none\"\n    t = \"{token}\"\n    \
                 let u = List.map([\"{s}{t}\"], fn(x) log.public(x))",
            ),
            badge(
                "Public",
                Nothing,
                "let mut t = \"none\"\n    t = \"some\"\n    let shown = \"{t}\"",
            ),
        ],
    );
}

#[test]
fn what_follows_an_early_way_out_is_told_what_decided_it() {
    use Told::*;
    let ok = "fn ok() -> Result<String, String> !{} {\n    Ok(\"a\")\n}\n\n\
              fn both(a: String, b: ()) -> () !{} {\n    ()\n}\n\n";
    let tried = "let r: Result<String, String> = if token == token { Ok(\"a\") } \
                 else { Err(\"b\") }\n    ";
    let result = "Result<(), String>";
    judge(
        ok,
        &[
            // The control: the branch itself was refused already.
            audit(
                "branch",
                Logged,
                "if token == token {\n        log.public(\"yes\")\n    }",
            ),
            audit(
                "after_a_branch",
                Logged,
                "if token == token {\n        return ()\n    }\n    log.public(\"no\")",
            ),
            audit(
                "after_the_block_around",
                Logged,
                "if order == order {\n        if token == token {\n            return ()\n        \
                 }\n    }\n    log.public(\"no\")",
            ),
            audit(
                "after_an_arm",
                Logged,
                "match token == token {\n        true => { return () },\n        false => (),\n    \
                 }\n    log.public(\"no\")",
            ),
            audit(
                "the_next_turn",
                Logged,
                "for t in [1, 2, 3] {\n        log.public(\"tick\")\n        \
                 if token == token {\n            return ()\n        }\n    }",
            ),
            audit(
                "after_the_loop",
                Logged,
                "for t in [1, 2, 3] {\n        if token == token {\n            return ()\n        \
                 }\n    }\n    log.public(\"no\")",
            ),
            // What was tried is public. That it was tried is not.
            answering(
                "a_public_try_under_a_secret",
                Logged,
                result,
                "if token == token {\n        let a = ok()?\n    }\n    log.public(\"no\")\n    Ok(())",
            ),
            answering(
                "a_later_argument",
                Logged,
                result,
                &format!("{tried}both(r?, log.public(\"yes\"))\n    Ok(())"),
            ),
            audit(
                "a_public_way_out",
                Nothing,
                "if order == order {\n        return ()\n    }\n    log.public(\"no\")",
            ),
            audit(
                "before_the_way_out",
                Nothing,
                "log.public(\"start\")\n    if token == token {\n        return ()\n    }\n    ()",
            ),
            answering(
                "before_the_try",
                Nothing,
                result,
                &format!("{tried}log.public(\"start\")\n    let a = r?\n    Ok(())"),
            ),
            // A `return` inside a function value leaves that function alone.
            audit(
                "a_lambdas_own",
                Nothing,
                "let u = List.map([\"a\"], fn(x) {\n        if token == token {\n            \
                 return \"b\"\n        }\n        \"c\"\n    })\n    log.public(\"no\")",
            ),
            audit(
                "a_bound_lambdas_own",
                Nothing,
                "let f = fn(x) {\n        if token == token {\n            return \"b\"\n        \
                 }\n        \"c\"\n    }\n    log.public(\"no\")",
            ),
        ],
    );
}

const SHOW: &str = "fn show(x: String) -> () !{ log<Public> } {\n    log.public(x)\n}\n\n\
     fn quiet(x: String) -> () !{ log<Private> } {\n    log.private(x)\n}\n\n\
     fn apply(f: fn(String) -> (), x: String) -> () !{} {\n    f(x)\n}\n\n";

#[test]
fn a_function_that_logs_is_a_sink_wherever_its_value_goes() {
    use Told::*;
    judge(
        SHOW,
        &[
            audit("called", Logged, "show(\"{token}\")"),
            audit("bound", Logged, "let f = show\n    f(\"{token}\")"),
            audit(
                "a_bound_lambda",
                Logged,
                "let f = fn(x) log.public(x)\n    f(\"{token}\")",
            ),
            audit(
                "assigned",
                Logged,
                "let mut f = quiet\n    f = show\n    f(\"{token}\")",
            ),
            audit(
                "chosen",
                Logged,
                "let f = if order == order { show } else { quiet }\n    f(\"{token}\")",
            ),
            audit("mapped", Logged, "let u = List.map([\"{token}\"], show)"),
            audit(
                "mapped_itself",
                Logged,
                "let u = List.map([\"{token}\"], log.public)",
            ),
            audit(
                "mapped_when_bound",
                Logged,
                "let f = fn(x) log.public(x)\n    let u = List.map([\"{token}\"], f)",
            ),
            audit("applied", Logged, "apply(show, \"{token}\")"),
            audit("piped", Logged, "\"{token}\" |> show()"),
            audit("piped_to_the_log", Logged, "\"{token}\" |> log.public()"),
            audit("bound_public", Nothing, "let f = show\n    f(\"{order}\")"),
            audit("bound_quiet", Nothing, "let f = quiet\n    f(\"{token}\")"),
            audit(
                "mapped_public",
                Nothing,
                "let u = List.map([\"{order}\"], show)",
            ),
            audit(
                "mapped_quiet",
                Nothing,
                "let u = List.map([\"{token}\"], quiet)",
            ),
            audit("applied_public", Nothing, "apply(show, \"{order}\")"),
            audit("piped_public", Nothing, "\"{order}\" |> show()"),
        ],
    );
}

#[test]
fn a_declaration_is_a_sink_by_what_it_performs() {
    use Told::*;
    let helpers = "fn unwritten(x: String) -> () {\n    log.public(x)\n}\n\n\
         fn private_first(x: String) -> () !{ log<Private>, log<Public> } {\n    \
         log.private(\"p\")\n    log.public(x)\n}\n\n\
         query Q(x: String) -> String !{ log<Public> } {\n    log.public(x)\n    x\n}\n\n\
         query Silent(x: String) -> String !{} {\n    x\n}\n\n";
    judge(
        helpers,
        &[
            audit("no_row_written", Logged, "unwritten(\"{token}\")"),
            audit("another_level_first", Logged, "private_first(\"{token}\")"),
            audit("a_query_that_logs", Logged, "let q = query Q(\"{token}\")"),
            audit("no_row_public", Nothing, "unwritten(\"{order}\")"),
            audit("a_query_public", Nothing, "let q = query Q(\"{order}\")"),
            audit(
                "a_silent_query",
                Nothing,
                "let q = query Silent(\"{token}\")",
            ),
        ],
    );
}

#[test]
fn a_member_read_as_a_field_is_a_call_of_it() {
    use Told::*;
    let helpers = "type Note = Note { text: String }\n\n\
         fn tell(n: Note) -> String !{ log<Public> } {\n    log.public(n.text)\n    n.text\n}\n\n\
         fn silent(n: Note) -> String !{} {\n    n.text\n}\n\n";
    let note = "let n = Note { text: \"{token}\" }\n    ";
    let public = "let n = Note { text: \"{order}\" }\n    ";
    judge(
        helpers,
        &[
            audit("called", Logged, &format!("{note}let u = n.tell()")),
            audit("read", Logged, &format!("{note}let u = n.tell")),
            audit(
                "read_where_a_secret_says",
                Logged,
                &format!("{public}if token == token {{\n        let u = n.tell\n    }}"),
            ),
            audit(
                "called_in_a_bound_lambda",
                Logged,
                "let f = fn(x) Note { text: x }.tell()\n    let u = f(\"{token}\")",
            ),
            audit(
                "read_in_a_bound_lambda",
                Logged,
                "let f = fn(x) {\n        let n = Note { text: x }\n        n.tell\n    }\n    \
                 let u = f(\"{token}\")",
            ),
            audit(
                "mapped",
                Logged,
                "let u = List.map([Note { text: \"{token}\" }], fn(n) n.tell)",
            ),
            audit("public", Nothing, &format!("{public}let u = n.tell")),
            audit("quiet", Nothing, &format!("{note}let u = n.silent")),
        ],
    );
}

#[test]
fn what_a_body_hands_a_function_it_is_given_is_followed() {
    use Told::*;
    let helpers = format!(
        "{SHOW}\
         fn with_key(f: fn(String) -> ()) -> () !{{ secret<Payments> }} {{\n    \
         let k = secrets.payments()\n    f(\"{{k}}\")\n}}\n\n\
         fn through(f: fn(String) -> ()) -> () !{{ secret<Payments> }} {{\n    with_key(f)\n}}\n\n\
         fn perhaps(f: fn(String) -> ()) -> () !{{ secret<Payments> }} {{\n    \
         let k = secrets.payments()\n    if k == k {{\n        f(\"tick\")\n    }}\n}}\n\n\
         fn beside(f: fn(String) -> ()) -> () !{{ secret<Payments> }} {{\n    \
         let k = secrets.payments()\n    f(\"tick\")\n}}\n\n"
    );
    judge(
        &helpers,
        &[
            audit("its_secret", Logged, "with_key(fn(k) log.public(k))"),
            audit("its_secret_named", Logged, "with_key(show)"),
            audit("its_callees_secret", Logged, "through(show)"),
            audit(
                "only_where_it_says",
                Logged,
                "perhaps(fn(k) log.public(\"tick\"))",
            ),
            audit("only_where_it_says_named", Logged, "perhaps(show)"),
            audit("a_secret_it_keeps", Nothing, "beside(show)"),
            audit("a_quiet_function", Nothing, "with_key(quiet)"),
        ],
    );
}

#[test]
fn a_functions_answer_tells_only_a_callee_that_can_read_it() {
    use Told::*;
    judge(
        "",
        &[
            // `find` stops at the first `true`.
            audit(
                "found",
                Logged,
                "let u = List.find([\"a\", \"b\"], fn(x) {\n        log.public(\"tick\")\n        \
                 token == token\n    })",
            ),
            // `map` calls it once an item, whatever it makes.
            audit(
                "mapped",
                Nothing,
                "let u = List.map([\"a\"], fn(x) {\n        log.public(x)\n        \"{token}\"\n    })",
            ),
            audit(
                "found_public",
                Nothing,
                "let u = List.find([\"a\", \"b\"], fn(x) {\n        log.public(\"tick\")\n        \
                 x == \"b\"\n    })",
            ),
        ],
    );
}

#[test]
fn a_binding_carries_what_its_own_type_says() {
    use Told::*;
    let held = "type Held = Got(Secret<Payments>) | Nothing\n\n\
         type Creds = Creds { key: Secret<Payments>, name: String }\n\n";
    let case = |name, told, params: &str, body: &str| Case {
        name,
        told,
        source: format!("fn {name}({params}) -> () !{{ log<Public> }} {{\n    {body}\n}}\n\n"),
    };
    judge(
        held,
        &[
            case(
                "a_payload",
                Logged,
                "h: Held",
                "match h {\n        Got(k) => log.public(\"{k}\"),\n        Nothing => (),\n    }",
            ),
            case("a_field", Logged, "c: Creds", "log.public(\"{c.key}\")"),
            case(
                "a_field_beside_it",
                Nothing,
                "c: Creds",
                "log.public(c.name)",
            ),
            // An annotation adds to what the value carries, and hides none
            // of it: which session's id this is, the secret decided.
            audit(
                "annotated",
                Logged,
                "let s: Session<SessionId> = if token == token { current_session() } \
                 else { current_session() }\n    log.public(\"{s}\")",
            ),
        ],
    );
}

#[test]
fn a_pages_address_carries_what_it_is_made_of() {
    use Told::*;
    let helpers = "page Word(id: String) !{} {\n    route \"/w/{id}\"\n    view {\n        \
         <title>Word</title>\n        <main><h1>{id}</h1></main>\n    }\n}\n\n\
         query Keyed() -> String !{ secret<Payments> } {\n    \
         let key = secrets.payments()\n    \"{key}\"\n}\n\n\
         query Plain() -> String !{} {\n    \"plain\"\n}\n\n";
    let page = |name, told, query: &str| Case {
        name,
        told,
        source: format!(
            "page {name}(id: String) !{{}} {{\n    route \"/{name}/{{id}}\"\n    \
             let word = query {query}()\n    view {{\n        <title>Page</title>\n        \
             <link rel=\"canonical\" href={{Word(word)}} />\n        \
             <main><h1>{{id}}</h1></main>\n    }}\n}}\n\n"
        ),
    };
    judge(
        helpers,
        &[
            page("Leaks", Rendered, "Keyed"),
            page("Links", Nothing, "Plain"),
        ],
    );
}

/// The declaration `source` whole, where a case is more than one function.
fn whole(name: &'static str, told: Told, source: &str) -> Case {
    Case {
        name,
        told,
        source: format!("{source}\n\n"),
    }
}

#[test]
fn a_function_values_own_way_out_is_in_what_it_makes() {
    use Told::*;
    let early = "fn(x) {\n        if x == \"a\" { return \"{token}\" }\n        x\n    }";
    let decided = "fn(x) {\n        if token == token { return \"b\" }\n        \"c\"\n    }";
    let tried = "fn(x) {\n        let r: Result<String, String> = Err(\"{token}\")\n        \
                 let y = r?\n        Ok(\"a\")\n    }";
    let public = "fn(x) {\n        if x == \"a\" { return \"{order}\" }\n        x\n    }";
    judge(
        "",
        &[
            audit(
                "returned",
                Logged,
                &format!("let f = {early}\n    log.public(f(\"a\"))"),
            ),
            audit(
                "returned_where_a_secret_says",
                Logged,
                &format!("let f = {decided}\n    log.public(f(\"a\"))"),
            ),
            audit(
                "returned_to_a_map",
                Logged,
                &format!("let u = List.map(List.map([\"a\"], {early}), fn(y) log.public(y))"),
            ),
            audit(
                "tried",
                Logged,
                &format!(
                    "let f = {tried}\n    match f(\"a\") {{\n        Ok(v) => (),\n        \
                     Err(e) => log.public(e),\n    }}"
                ),
            ),
            badge(
                "Returned",
                Rendered,
                "let f = fn(x) {\n        if x == \"a\" { return \"{key}\" }\n        x\n    }\n    \
                 let shown = f(\"a\")",
            ),
            audit(
                "a_public_answer",
                Nothing,
                &format!("let f = {public}\n    log.public(f(\"a\"))"),
            ),
        ],
    );
}

#[test]
fn a_function_is_given_back_what_it_answered() {
    use Told::*;
    let helpers = "fn twice<T>(x: T, f: fn(T) -> T) -> T !{} {\n    f(f(x))\n}\n\n\
         fn is_true(b: Bool) -> Bool !{} {\n    b\n}\n\n\
         fn until<T>(step: fn() -> T, done: fn(T) -> Bool) -> () !{} {\n    \
         if done(step()) { () } else { until(step, done) }\n}\n\n\
         fn echo(x: String) -> String !{} {\n    x\n}\n\n\
         fn swing<T, U>(seed: U, to: fn(U) -> T, fro: fn(T) -> U) -> T !{} {\n    \
         to(fro(to(seed)))\n}\n\n\
         fn keep(acc: String, x: String) -> String !{ log<Public>, secret<Payments> } {\n    \
         log.public(acc)\n    let k = secrets.payments()\n    \"{k}\"\n}\n\n";
    let fold = |logged: &str, answer: &str| {
        format!(
            "let u = List.fold([\"a\", \"b\"], \"none\", fn(acc, x) {{\n        \
             log.public({logged})\n        \"{answer}\"\n    }})"
        )
    };
    judge(
        helpers,
        &[
            audit("folded", Logged, &fold("acc", "{token}")),
            audit(
                "folded_by_name",
                Logged,
                "let u = List.fold([\"a\"], \"none\", keep)",
            ),
            audit(
                "twice_over",
                Logged,
                "let u = twice(\"a\", fn(s) {\n        log.public(s)\n        \"{token}\"\n    })",
            ),
            // `done` reads what `step` made, and so says when it is called.
            audit(
                "until_it_says",
                Logged,
                "until(fn() {\n        log.public(\"tick\")\n        token == token\n    }, is_true)",
            ),
            audit(
                "a_logger_folded",
                Logged,
                "let u = List.fold([1, 2], log.private, fn(acc, n) {\n        \
                 acc(\"{token}\")\n        log.public\n    })",
            ),
            // `to` never takes what it answers. `fro` does, and answers it.
            audit(
                "by_way_of_another",
                Logged,
                "let u = swing(\"a\", fn(x) {\n        log.public(x)\n        \"{token}\"\n    }, echo)",
            ),
            // What a fold answers is the next turn's first argument, and no
            // turn's second.
            audit("the_item_beside_it", Nothing, &fold("x", "{token}")),
            audit("folded_public", Nothing, &fold("acc", "{acc}{x}")),
        ],
    );
}

#[test]
fn what_a_value_hands_is_followed_as_a_declarations_is() {
    use Told::*;
    let helpers = format!(
        "{SHOW}\
         type Runner = Runner {{ run: fn(fn(String) -> ()) -> () }}\n\n\
         fn with_key(f: fn(String) -> ()) -> () !{{ secret<Payments> }} {{\n    \
         let k = secrets.payments()\n    f(\"{{k}}\")\n}}\n\n\
         fn partial(x: String) -> fn(fn(String) -> ()) -> () {{\n    fn(f) f(x)\n}}\n\n\
         query Run(f: fn(String) -> ()) -> String !{{ secret<Payments> }} {{\n    \
         let k = secrets.payments()\n    f(\"{{k}}\")\n    \"a\"\n}}\n\n\
         fn beside(f: fn() -> ()) -> () !{{ secret<Payments>, log<Private> }} {{\n    \
         let k = secrets.payments()\n    let audit = fn(x: String) log.private(x)\n    \
         audit(\"{{k}}\")\n    f()\n}}\n\n\
         fn tick() -> () !{{ log<Public> }} {{\n    log.public(\"tick\")\n}}\n\n"
    );
    let give =
        "let give = fn(f: fn(String) -> ()) {\n        f(\"{token}\")\n        ()\n    }\n    ";
    let when =
        "let run = fn(f: fn() -> ()) {\n        if token == token { f() }\n        ()\n    }\n    ";
    judge(
        &helpers,
        &[
            audit("by_another_name", Logged, "let h = with_key\n    h(show)"),
            audit("by_a_lambda", Logged, &format!("{give}give(show)")),
            audit(
                "to_a_lambda",
                Logged,
                &format!("{give}give(fn(k) log.public(k))"),
            ),
            audit(
                "only_where_it_says",
                Logged,
                &format!("{when}run(fn() log.public(\"tick\"))"),
            ),
            audit(
                "by_a_records_function",
                Logged,
                "let r = Runner { run: fn(f: fn(String) -> ()) {\n        f(\"{token}\")\n        \
                 ()\n    } }\n    r.run(show)",
            ),
            audit(
                "by_a_function_it_answered",
                Logged,
                "let p = partial(\"{token}\")\n    p(show)",
            ),
            // `map` gives `show` to the function that holds the secret.
            audit(
                "by_another_it_is_given",
                Logged,
                &format!("{give}let u = List.map([show], give)"),
            ),
            audit("by_a_query", Logged, "let q = query Run(show)"),
            audit(
                "a_public_word",
                Nothing,
                "let give = fn(f: fn(String) -> ()) {\n        f(\"{order}\")\n        ()\n    }\n    \
                 give(show)",
            ),
            audit("to_a_quiet_one", Nothing, &format!("{give}give(quiet)")),
            // What a body gives a function of its own is not given to one it
            // was handed.
            audit("what_it_gives_its_own", Nothing, "beside(tick)"),
        ],
    );
}

#[test]
fn a_logger_is_followed_from_wherever_it_comes() {
    use Told::*;
    let helpers = format!(
        "{SHOW}\
         type Ctx = Ctx {{ key: String, say: fn(String) -> () }}\n\n\
         fn with_logger(g: fn(fn(String) -> ()) -> ()) -> () !{{ log<Public> }} {{\n    \
         g(show)\n}}\n\n\
         fn logger() -> fn(String) -> () {{\n    show\n}}\n\n\
         fn early(n: Int) -> fn(String) -> () {{\n    if n == 1 {{ return show }}\n    quiet\n}}\n\n\
         fn whisper() -> fn(String) -> () {{\n    quiet\n}}\n\n"
    );
    judge(
        &helpers,
        &[
            audit(
                "the_callee_gives_it",
                Logged,
                "with_logger(fn(l) {\n        l(\"{token}\")\n        ()\n    })",
            ),
            audit(
                "the_callee_gives_it_to_one_named",
                Logged,
                "let give = fn(l: fn(String) -> ()) {\n        l(\"{token}\")\n        ()\n    }\n    \
                 with_logger(give)",
            ),
            audit(
                "the_callee_gives_it_to_one_with_a_word",
                Nothing,
                "let give = fn(l: fn(String) -> ()) {\n        l(\"{order}\")\n        ()\n    }\n    \
                 with_logger(give)",
            ),
            audit("answered", Logged, "let f = logger()\n    f(\"{token}\")"),
            audit(
                "answered_early",
                Logged,
                "let f = early(1)\n    f(\"{token}\")",
            ),
            audit(
                "of_a_record",
                Logged,
                "let c = Ctx { key: \"a\", say: show }\n    c.say(\"{token}\")",
            ),
            audit(
                "of_a_list",
                Logged,
                "for f in [quiet, show] {\n        f(\"{token}\")\n    }",
            ),
            audit(
                "of_an_option",
                Logged,
                "match Some(show) {\n        Some(f) => f(\"{token}\"),\n        None => (),\n    }",
            ),
            audit(
                "of_an_arm",
                Logged,
                "let f = match order == order {\n        true => show,\n        false => quiet,\n    \
                 }\n    f(\"{token}\")",
            ),
            audit("used", Logged, "use f = show\n    f(\"{token}\")"),
            // A binding with a logger's name is no call of it.
            audit(
                "used_by_its_name",
                Nothing,
                "use show = \"{token}\"\n    log.private(show)",
            ),
            // Which function was called is what the secret was.
            audit(
                "chosen_by_a_secret",
                Logged,
                "let f = if token == token { show } else { quiet }\n    f(\"a\")",
            ),
            audit(
                "assigned_where_a_secret_says",
                Logged,
                "let mut f = quiet\n    if token == token {\n        f = show\n    }\n    f(\"a\")",
            ),
            audit(
                "chosen_by_a_secret_and_handed_on",
                Logged,
                "let f = if token == token { show } else { quiet }\n    let r = List.map([\"a\"], f)",
            ),
            audit(
                "chosen_by_a_public_word",
                Nothing,
                "let f = if order == order { show } else { quiet }\n    f(\"a\")",
            ),
            whole(
                "around_a_nested_function",
                Logged,
                "fn around_a_nested_function() -> () !{ log<Public>, secret<Payments> } {\n    \
                 let token = secrets.payments()\n    let f = show\n    \
                 fn inside(x: String) -> () {\n        f(x)\n    }\n    inside(\"{token}\")\n}",
            ),
            whole(
                "a_nested_functions_parent_was_given_it",
                Nothing,
                "fn a_nested_functions_parent_was_given_it(f: fn(String) -> ()) -> () !{} {\n    \
                 fn within(x: String) -> () {\n        f(x)\n    }\n    within(\"a\")\n}",
            ),
            audit(
                "the_callee_gives_it_a_word",
                Nothing,
                "with_logger(fn(l) {\n        l(\"{order}\")\n        ()\n    })",
            ),
            audit(
                "answered_quiet",
                Nothing,
                "let f = whisper()\n    f(\"{token}\")",
            ),
            // The log is told what `say` is given, not what lies beside it.
            audit(
                "beside_a_secret",
                Nothing,
                "let c = Ctx { key: \"{token}\", say: show }\n    c.say(\"hello\")",
            ),
            audit(
                "of_a_quiet_record",
                Nothing,
                "let c = Ctx { key: \"a\", say: quiet }\n    c.say(\"{token}\")",
            ),
        ],
    );
}

#[test]
fn a_nested_function_calls_what_its_parent_was_given() {
    use Told::*;
    let helpers = format!(
        "{SHOW}\
         fn hands(f: fn(String) -> ()) -> () !{{ secret<Payments> }} {{\n    \
         let k = secrets.payments()\n    fn inner() -> () {{\n        f(\"{{k}}\")\n    }}\n    \
         inner()\n}}\n\n\
         fn hands_a_word(f: fn(String) -> ()) -> () !{{ secret<Payments> }} {{\n    \
         let k = secrets.payments()\n    fn within() -> () {{\n        f(\"a\")\n    }}\n    \
         within()\n}}\n\n"
    );
    judge(
        &helpers,
        &[
            audit("its_secret", Logged, "hands(show)"),
            audit("a_word", Nothing, "hands_a_word(show)"),
            audit("to_a_quiet_one", Nothing, "hands(quiet)"),
        ],
    );
}

#[test]
fn every_way_of_writing_a_call_is_one() {
    use Told::*;
    let helpers = format!(
        "{SHOW}\
         fn with_it(s: String, f: fn(String) -> ()) -> () !{{}} {{\n    f(s)\n}}\n\n\
         fn times(b: Bool, f: fn() -> ()) -> () !{{}} {{\n    if b {{ f() }}\n}}\n\n\
         fn shout(x: String) -> () !{{ log<capability.Public> }} {{\n    log.public(x)\n}}\n\n"
    );
    judge(
        &helpers,
        &[
            audit("a_bare_pipe", Logged, "\"{token}\" |> log.public"),
            audit("a_bare_pipe_to_a_name", Logged, "\"{token}\" |> show"),
            audit(
                "piped_beside_a_lambda",
                Logged,
                "\"{token}\" |> with_it(fn(k) log.public(k))",
            ),
            audit(
                "piped_to_say_whether",
                Logged,
                "(token == token) |> times(fn() log.public(\"tick\"))",
            ),
            // This module is `t`, and so is the binding: what it holds is
            // given, whatever the module declares.
            audit(
                "a_binding_with_a_modules_name",
                Logged,
                "let t = \"{token}\"\n    t.with_it(fn(k) log.public(k))",
            ),
            audit("a_level_by_its_path", Logged, "shout(\"{token}\")"),
            audit("a_bare_pipe_public", Nothing, "\"{order}\" |> log.public"),
            audit("a_bare_pipe_quiet", Nothing, "\"{token}\" |> log.private"),
            audit(
                "piped_beside_a_quiet_lambda",
                Nothing,
                "\"{token}\" |> with_it(fn(k) log.private(k))",
            ),
        ],
    );
}

#[test]
fn a_helper_is_a_sink_for_what_its_body_lets_reach_the_log() {
    use Told::*;
    let helpers = "fn constant(key: Secret<Payments>, order: OrderId) -> String {\n    \
         log.public(\"charging\")\n    \"receipt\"\n}\n\n\
         fn says_so(x: String) -> () !{ log<Public> } {\n    log.public(\"a\")\n}\n\n\
         fn says_so_by_path(x: String) -> () !{ log<capability.Public> } {\n    \
         log.public(\"a\")\n}\n\n\
         fn sign(key: Secret<Payments>, word: String) -> String {\n    \"signed\"\n}\n\n\
         fn signs(key: Secret<Payments>) -> () {\n    log.public(sign(key, \"a\"))\n}\n\n\
         fn passes_on(x: String, y: String) -> () {\n    let z = \"{y}\"\n    log.public(z)\n}\n\n\
         fn relays(x: String, y: String) -> () {\n    passes_on(x, y)\n}\n\n\
         fn decides(x: Bool) -> () {\n    if x { log.public(\"tick\") }\n}\n\n\
         fn leaves(x: Bool) -> () {\n    if x { return () }\n    log.public(\"tick\")\n}\n\n\
         fn nests(x: String) -> () {\n    fn inner() -> () {\n        log.public(x)\n    }\n    \
         inner()\n}\n\n\
         fn gives(x: String) -> () {\n    let u = List.map([x], log.public)\n}\n\n\
         fn promises(x: String) -> () !{ log<Public> } {\n    log.public(\"tick\")\n}\n\n\
         fn promises_of_a_key(key: Secret<Payments>) -> () !{ log<Public> } {\n    \
         log.public(\"tick\")\n}\n\n\
         query Mine(x: String, y: String) -> String !{ log<Public> } {\n    log.public(x)\n    \
         \"mine\"\n}\n\n";
    judge(
        helpers,
        &[
            audit("its_second", Logged, "passes_on(\"a\", \"{token}\")"),
            audit(
                "its_second_by_name",
                Logged,
                "passes_on(y: \"{token}\", x: \"a\")",
            ),
            audit("through_another", Logged, "relays(\"a\", \"{token}\")"),
            audit("what_it_decides", Logged, "decides(token == token)"),
            audit("where_it_leaves", Logged, "leaves(token == token)"),
            audit("by_a_nested_function", Logged, "nests(\"{token}\")"),
            audit("by_a_function_it_gives", Logged, "gives(\"{token}\")"),
            // A written row is a promise to the caller, whatever the body does
            // with it today.
            audit("a_promise", Logged, "promises(\"{token}\")"),
            // Though its parameter states that it is one.
            audit("a_promise_of_a_key", Logged, "promises_of_a_key(token)"),
            audit(
                "a_querys_first",
                Logged,
                "let q = query Mine(\"{token}\", \"a\")",
            ),
            audit("a_key_it_uses", Nothing, "let r = constant(token, order)"),
            // Its row says it logs publicly, by whichever name.
            audit("a_row_that_says_so", Logged, "says_so(\"{token}\")"),
            audit(
                "a_row_that_says_so_by_path",
                Logged,
                "says_so_by_path(\"{token}\")",
            ),
            audit("a_key_it_signs_with", Nothing, "signs(token)"),
            audit("its_first", Nothing, "passes_on(\"{token}\", \"a\")"),
            audit(
                "its_first_by_name",
                Nothing,
                "passes_on(y: \"a\", x: \"{token}\")",
            ),
            audit(
                "its_first_through_another",
                Nothing,
                "relays(\"{token}\", \"a\")",
            ),
            audit(
                "a_querys_second",
                Nothing,
                "let q = query Mine(\"a\", \"{token}\")",
            ),
        ],
    );
}

#[test]
fn markup_a_secret_decides_is_told_what_decided_it() {
    use Told::*;
    let component = |name, told, body: &str| Case {
        name,
        told,
        source: format!(
            "component {name}() {{\n    placement origin\n    let key = secrets.payments()\n    \
             let word = \"a\"\n    {body}\n    view {{\n        <div><p>\"a\"</p></div>\n    }}\n}}\n\n"
        ),
    };
    let tried = |by: &str| {
        format!("let r: Option<String> = if {by} {{ Some(\"a\") }} else {{ None }}\n    let z = r?")
    };
    judge(
        "",
        &[
            component("Left", Rendered, "if key == key { return () }"),
            component("Tried", Rendered, &tried("key == key")),
            component("LeftPublic", Nothing, "if word == \"b\" { return () }"),
            component("TriedPublic", Nothing, &tried("word == \"b\"")),
        ],
    );
}

/// **A resource's clauses are its work, and its `acquire` is what it answers**
/// (ADR-0251): a function one is given, answers, or gives its `release` is
/// followed there as through a body's own lines.
#[test]
fn a_resources_clauses_are_followed_as_a_body_is() {
    let row = "!{ secret<Payments> }";
    let helpers = format!(
        "fn quiet(t: String) -> () !{{}} {{ () }}\n\n\
         resource gives(f: fn(String) -> ()) {row} {{\n    \
         acquire {{ f(\"{{secrets.payments()}}\") }}\n    release(h) {{ () }}\n}}\n\n\
         resource ends(f: fn(String) -> ()) {row} {{\n    \
         acquire {{ 1 }}\n    release(h) {{ f(\"{{secrets.payments()}}\") }}\n}}\n\n\
         resource keeps(f: fn(String) -> ()) {row} {{\n    \
         acquire {{ f(\"a\") }}\n    release(h) {{ () }}\n}}\n\n\
         resource loud() {{\n    acquire {{ log.public }}\n    release(h) {{ () }}\n}}\n\n\
         resource still() {{\n    acquire {{ quiet }}\n    release(h) {{ () }}\n}}\n\n"
    );
    let own = |name, told, acquire: &str, release: &str| {
        let src = format!(
            "resource {name}(order: OrderId) !{{ log<Public>, secret<Payments> }} {{\n    \
             acquire {{ {acquire} }}\n    release(h) {{ {release} }}\n}}\n\n"
        );
        whole(name, told, &src)
    };
    judge(
        &helpers,
        &[
            // What a clause gives the function its resource is given.
            audit("given", Told::Logged, "gives(s => log.public(s))"),
            audit("ended", Told::Logged, "ends(s => log.public(s))"),
            audit("kept", Told::Nothing, "keeps(s => log.public(s))"),
            audit("hushed", Told::Nothing, "gives(s => quiet(s))"),
            // A function that its `acquire` makes is its answer.
            audit(
                "answered",
                Told::Logged,
                "let f = loud()\n    f(\"{token}\")",
            ),
            audit(
                "unheard",
                Told::Nothing,
                "let f = still()\n    f(\"{token}\")",
            ),
            // And is what its `release` is given.
            own(
                "released",
                Told::Logged,
                "log.public",
                "h(\"{secrets.payments()}\")",
            ),
            own(
                "hushes",
                Told::Nothing,
                "quiet",
                "h(\"{secrets.payments()}\")",
            ),
        ],
    );
}

/// **A `return` in a clause of a resource that a component holds gives that
/// clause's value** (ADR-0251), so it decides nothing that comes after the
/// clause. A failure passed on with `?` still does.
#[test]
fn a_return_in_a_held_resources_clause_leaves_the_clause() {
    let held = |name, told, acquire: &str| {
        let src = format!(
            "component {name}() {{\n    placement origin\n    \
             let key = secrets.payments()\n    let mut shown = \"a\"\n    \
             resource map {{\n        scope component\n        \
             acquire {{\n            {acquire}\n            \"b\"\n        }}\n        \
             release(h) {{ shown = \"c\" }}\n    }}\n    shown = \"d\"\n    \
             view {{ <p>{{\"{{shown}}\"}}</p> }}\n}}\n\n"
        );
        whole(name, told, &src)
    };
    judge(
        "fn tried(t: String) -> Result<Int, String> !{} { Ok(1) }\n\n",
        &[
            held("Returns", Told::Nothing, "if key == key { return \"e\" }"),
            held("Fails", Told::Rendered, "let n = tried(\"{key}\")?"),
            held("Plain", Told::Nothing, "let n = tried(\"a\")?"),
        ],
    );
}

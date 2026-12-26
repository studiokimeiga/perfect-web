//! **The page the site draws is held to what a server would allow it**
//! (ADR-0448): `pw_playground::meter` writes a function's module again to
//! count what it does, and the count is held here to the engine's own fuel.

use pw_core::backend::component::Built;
use pw_playground::meter::{FUEL, PAGES, metered};
use wasmtime::{Config, Engine, Instance, Module, Store, Val};

/// The module of what a page with the signal `n` works out by `works`, whose
/// functions are `fns`. It takes `n` and answers an `Int`.
fn module(fns: &str, works: &str) -> Vec<u8> {
    let source = format!(
        "module Notes\n\nimport List\nimport String\n\n{fns}\n\npage Home() {{\n    route \"/\"\n\n    \
         signal n: Int = 1\n\n    view {{\n        <title>Notes</title>\n        <main><p>{{{works}}}</p>\n        \
         <button on:click={{() => {{ n = 2 }}}}>More</button></main>\n    }}\n}}\n"
    );
    let files: Vec<(String, String)> = ["List", "String"]
        .iter()
        .map(|name| {
            let path = format!("../../packages/pw-std/{name}.pw");
            (
                format!("{name}.pw"),
                std::fs::read_to_string(path).expect("a package"),
            )
        })
        .chain([("Notes.pw".to_string(), source)])
        .collect();
    let validation = pw_core::program::validate_sources(&files);
    let build = match validation.into_build() {
        Ok(build) => build,
        Err(findings) => panic!("{findings:#?}"),
    };
    let mut found = build
        .components
        .iter()
        .filter_map(|(id, built)| match built {
            Built::Component { compiled, .. } if id.contains(".derived") => {
                Some(&compiled.component.core)
            }
            _ => None,
        });
    found.next().expect("what the page works out").clone()
}

/// A run of a module: what it answers, the fuel it took to begin and then to
/// answer, and its memory before and after, in pages.
struct Ran {
    answer: i64,
    to_begin: u64,
    to_answer: u64,
    began_with: u64,
    pages: u64,
}

/// `module`, asked `n`; or None where it trapped.
fn run(module: &[u8], n: i64) -> Option<Ran> {
    let mut config = Config::new();
    config.consume_fuel(true);
    let engine = Engine::new(&config).expect("an engine");
    let mut store = Store::new(&engine, ());
    let all = 1 << 40;
    store.set_fuel(all).expect("fuel");
    let module = Module::new(&engine, module).expect("a module");
    let instance = Instance::new(&mut store, &module, &[]).expect("an instance");
    let left = store.get_fuel().expect("fuel");
    let memory = instance.get_memory(&mut store, "memory").expect("memory");
    let began_with = memory.size(&store);
    let mut names = module.exports().map(|e| e.name().to_string());
    let name = names.find(|name| name.starts_with("pw:app/"));
    let function = instance.get_func(&mut store, &name.expect("an export"));
    let mut answer = [Val::I64(0)];
    let function = function.expect("a function");
    function
        .call(&mut store, &[Val::I64(n)], &mut answer)
        .ok()?;
    Some(Ran {
        answer: answer[0].unwrap_i64(),
        to_begin: all - left,
        to_answer: left - store.get_fuel().expect("fuel"),
        began_with,
        pages: memory.size(&store),
    })
}

const FIB: &str = "fn fib(n: Int) -> Int {\n    if n < 2 { n } else { fib(n - 1) + fib(n - 2) }\n}";
const GROW: &str = "fn grow(s: String, n: Int) -> String {\n    if n == 0 { s } else { grow(String.join([s, s], \"\"), n - 1) }\n}";

#[test]
fn a_function_is_charged_at_least_the_fuel_it_takes_and_answers_alike() {
    for (fns, works, n) in [
        (FIB, "fib(n)", 18),
        ("", "List.fold(List.range(0, n), 0, (a, x) => a + x)", 5000),
        (
            "",
            "String.length(List.fold(List.range(0, n), \"\", (a, x) => String.join([a, \"x\"], \"\")))",
            200,
        ),
        (
            "",
            "List.fold(List.range(0, n), 0, (a, x) => a + List.length(List.filter(List.range(0, 30), y => y < x)))",
            300,
        ),
        (GROW, "String.length(grow(\"ab\", n))", 10),
        ("", "n + 1", 1),
    ] {
        let module = module(fns, works);
        let took = run(&module, n).expect("an answer");
        let to_begin = took.began_with * 64 * 1024;
        assert!(took.to_begin <= to_begin, "{works}: {}", took.to_begin);
        let within = |fuel: u64| {
            let fuel = i32::try_from(to_begin + fuel).expect("little fuel");
            run(&metered(&module, fuel, took.pages).expect("a module"), n)
        };
        assert!(
            within(took.to_answer - 1).is_none(),
            "{works}: charged less than {}",
            took.to_answer
        );
        // Nor is it charged so much more that a small one is refused.
        let metered = within(took.to_answer * 4).expect(works);
        assert_eq!(metered.answer, took.answer, "{works}");
    }
}

#[test]
fn a_function_has_the_memory_it_is_given_and_no_more() {
    let module = module(GROW, "String.length(grow(\"ab\", n))");
    let took = run(&module, 18).expect("an answer");
    assert!(took.pages > 8, "it takes {} pages", took.pages);
    let within = |pages| run(&metered(&module, FUEL, pages).expect("a module"), 18);
    assert_eq!(within(took.pages).expect("an answer").answer, took.answer);
    assert!(within(took.pages - 1).is_none());
}

/// The numbers are `pw-dev-server`'s, which the tutorial runs a page on.
#[test]
fn a_page_is_allowed_what_the_tutorials_server_allows() {
    let server = std::fs::read_to_string("../../spikes/own-renderer/server/src/main.rs");
    let server = server.expect("the server");
    let (_, limits) = server
        .split_once("fn invocation_limits() -> Limits {")
        .expect("its limits");
    let (limits, _) = limits.split_once("table_elements").expect("its limits");
    let digits = limits.replace('_', "");
    assert!(digits.contains(&format!("fuel: Some({FUEL})")), "{limits}");
    let mib = PAGES / 16;
    assert!(
        digits.contains(&format!("memorybytes: Some({mib} * 1024 * 1024)")),
        "{limits}"
    );
}

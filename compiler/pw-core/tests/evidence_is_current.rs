//! **Committed evidence must be what the compiler produces today.**
//!
//! `docs/evidence/E8/store.wit` lagged the code on 2026-08-21. The `SessionId`
//! migration changed every export's parameter type from `domain-session-id` to
//! `capability-session-id`, and the file kept saying the old thing for two
//! commits — through a green `just ci`, because nothing compares them.
//!
//! That is worse here than in most projects. `CLAUDE.md`:
//!
//! > Do not claim a gate item passed without a file under `docs/evidence/` that
//! > a recorded command produced.
//!
//! Evidence that a recorded command produced *at some point* is not evidence
//! that the command produces it now. A stale artifact is a claim about a
//! compiler that no longer exists, and it looks exactly like a fresh one.
//!
//! # Why a test rather than a `just` recipe
//!
//! `just ci` is the unit of evidence, and a recipe nobody runs is a check that
//! does not exist. This makes staleness a build failure with a repair in the
//! message, which is the same reasoning that made `just ci` run
//! `clippy -D warnings`.

use pw_core::contract::contracts;
use pw_core::hir::Hir;
use pw_core::lower::lower_file;
use pw_core::resolve::Workspace;
use pw_core::signatures::Signatures;
use pw_core::wit;
use pw_syntax::parse_tree;

/// The same sources `just e8-wit` passes to `pw emit-wit`, in the same order.
///
/// Duplicated from the recipe deliberately — if the recipe's file list changes
/// and this does not, the two disagree and the assertion below says so. A test
/// that read the recipe would agree with it by construction and prove nothing.
fn store_sources(root: &std::path::Path) -> Vec<String> {
    let mut out = Vec::new();
    for dir in ["packages/pw-std", "packages/pw-platform-web"] {
        let mut ps: Vec<std::path::PathBuf> = std::fs::read_dir(root.join(dir))
            .unwrap_or_else(|e| panic!("{dir}: {e}"))
            .map(|e| e.expect("entry").path())
            .filter(|p| p.extension().is_some_and(|x| x == "pw"))
            .collect();
        ps.sort();
        for p in ps {
            out.push(std::fs::read_to_string(&p).expect("read"));
        }
    }
    out.push(std::fs::read_to_string(root.join("examples/domain.pw")).expect("domain.pw"));
    for dir in ["examples/lib", "examples/store"] {
        let mut ps: Vec<std::path::PathBuf> = std::fs::read_dir(root.join(dir))
            .unwrap_or_else(|e| panic!("{dir}: {e}"))
            .map(|e| e.expect("entry").path())
            .filter(|p| p.extension().is_some_and(|x| x == "pw"))
            .collect();
        ps.sort();
        for p in ps {
            out.push(std::fs::read_to_string(&p).expect("read"));
        }
    }
    out
}

#[test]
fn the_committed_wit_is_what_the_compiler_emits_now() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let sources = store_sources(&root);
    let hirs: Vec<Hir> = sources
        .iter()
        .map(|s| lower_file(s, &parse_tree(s).green))
        .collect();
    let refs: Vec<&Hir> = hirs.iter().collect();
    let ws = Workspace::build(&refs);
    let sigs = Signatures::build(&ws, &refs);
    let cs = contracts(&refs, &sigs, &ws);
    let (fresh, _) = wit::package(&refs, &ws, &cs).expect("the store demo generates");

    let committed =
        std::fs::read_to_string(root.join("docs/evidence/E8/store.wit")).expect("store.wit");

    if fresh.trim() == committed.trim() {
        return;
    }

    // Name the first divergent line rather than dumping two files: a diff a
    // reader has to scan is a diff a reader skips.
    let (a, b): (Vec<&str>, Vec<&str>) = (fresh.lines().collect(), committed.lines().collect());
    let at = a
        .iter()
        .zip(&b)
        .position(|(x, y)| x != y)
        .unwrap_or(a.len().min(b.len()));
    panic!(
        "docs/evidence/E8/store.wit is stale — it describes a compiler that no \
         longer exists.\n\n  line {}\n  committed: {}\n  now:       {}\n\n\
         Run `just e8-wit` and commit the result. If the change is intended, \
         say in the commit message which declaration moved and why.",
        at + 1,
        b.get(at).unwrap_or(&"<end of file>"),
        a.get(at).unwrap_or(&"<end of file>"),
    );
}

/// **The committed contracts are what the compiler derives now**
/// (ADR-0208). Nothing compared them, and they were last emitted at ADR-0181:
/// the pages and the order ADR-0190 to ADR-0193 added were in no committed
/// contract, and the host's planning tests read them.
#[test]
fn the_committed_contracts_are_what_the_compiler_derives_now() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let sources = store_sources(&root);
    let hirs: Vec<Hir> = sources
        .iter()
        .map(|s| lower_file(s, &parse_tree(s).green))
        .collect();
    let refs: Vec<&Hir> = hirs.iter().collect();
    let ws = Workspace::build(&refs);
    let sigs = Signatures::build(&ws, &refs);
    let fresh = serde_json::to_value(contracts(&refs, &sigs, &ws)).expect("contracts encode");
    let committed: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(root.join("docs/evidence/E8/component-contracts.json"))
            .expect("component-contracts.json"),
    )
    .expect("the committed contracts parse");
    assert!(
        fresh == committed,
        "docs/evidence/E8/component-contracts.json is stale. Run `just e8-contracts` \
         and commit the result."
    );
}

#[test]
fn the_check_would_notice_a_change() {
    // **A comparison against a file that is always equal proves nothing.** So
    // the detector is shown noticing: the committed evidence must not equal a
    // trivially perturbed version of itself, which is what would happen if the
    // read or the generation silently produced nothing.
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let committed =
        std::fs::read_to_string(root.join("docs/evidence/E8/store.wit")).expect("store.wit");
    assert!(
        committed.len() > 500,
        "the evidence is {} bytes, which is too small to be describing the \
         store's ten worlds",
        committed.len()
    );
    assert!(
        committed.contains("package store:data"),
        "and it contains the generated host package, so this is comparing the \
         artifact the compiler actually emits"
    );
    let perturbed = committed.replace("world ", "wrld ");
    assert_ne!(
        perturbed.trim(),
        committed.trim(),
        "the comparison is against real content"
    );
}

/// The store's sources as compilation units, in `store_sources`' order.
fn units_of(sources: Vec<String>) -> Vec<pw_core::check::Unit> {
    sources
        .into_iter()
        .enumerate()
        .map(|(i, src)| pw_core::check::Unit {
            path: format!("{i}.pw"),
            hir: lower_file(&src, &parse_tree(&src).green),
            src,
        })
        .collect()
}

/// **Every component a build emits, by id, with its bytes**: what `pw build`
/// writes as `components/<id>.wasm`, a command's, a query's or a member's a
/// page reads through, in the build's order. The list is the build's, never
/// one kept beside it: kept by hand until train-11, it named 14 of the 20
/// committed components, and three of the six it left out went stale with
/// nothing to see it (`store.hours.StoreStatus`, `StoresOpen`, `CartHours`).
fn built_components(built: &pw_core::build::Build) -> Vec<(String, Vec<u8>)> {
    built
        .components
        .iter()
        .filter_map(|(id, b)| match b {
            pw_core::backend::component::Built::Component { compiled, .. } => {
                Some((id.clone(), compiled.component.bytes.clone()))
            }
            _ => None,
        })
        .collect()
}

/// **Each way the components committed in `dir` are not `built`**: one built
/// and not committed, one committed with other bytes, and one committed that
/// the build no longer emits. None where `dir` holds exactly the build's
/// components, byte for byte.
fn components_against(built: &[(String, Vec<u8>)], dir: &std::path::Path) -> Vec<String> {
    let mut problems = Vec::new();
    for (id, bytes) in built {
        match std::fs::read(dir.join(format!("{id}.wasm"))) {
            Err(_) => problems.push(format!("{id}: built, not committed")),
            Ok(committed) if committed != *bytes => problems.push(format!(
                "{id}: committed {} bytes, built {} now",
                committed.len(),
                bytes.len()
            )),
            Ok(_) => {}
        }
    }
    let emitted: std::collections::BTreeSet<&str> =
        built.iter().map(|(id, _)| id.as_str()).collect();
    let mut committed: Vec<String> = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .filter_map(|e| {
            let path = e.expect("entry").path();
            let id = path
                .file_name()?
                .to_str()?
                .strip_suffix(".wasm")?
                .to_string();
            Some(id)
        })
        .collect();
    committed.sort();
    for id in committed {
        if !emitted.contains(id.as_str()) {
            problems.push(format!("{id}: committed, not built"));
        }
    }
    problems
}

/// **The committed E10 components are what the compiler builds now**, every
/// one the store's build emits, and no other.
///
/// `runtime/pw-host/tests/pleris_component.rs` and the development server run
/// `docs/evidence/E10/<component id>.wasm` without linking the compiler, so the
/// bytes they run must be these: a stale artifact would let them pass against
/// a command the compiler no longer produces. Byte-for-byte, which also holds
/// the build to determinism. `just e10-component` commits what the build
/// emits, whole.
#[test]
fn the_committed_components_are_what_the_compiler_builds_now() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let built = pw_core::program::build(&units_of(store_sources(&root))).expect("the store builds");
    let built = built_components(&built);
    // Not nothing: the commands and queries the host's and the development
    // server's tests run are among them.
    for id in [
        "store.page.add_to_cart",
        "store.page.Store",
        "UserCarts.line_count",
    ] {
        assert!(built.iter().any(|(b, _)| b == id), "{id} is built");
    }
    let problems = components_against(&built, &root.join("docs/evidence/E10"));
    assert!(
        problems.is_empty(),
        "docs/evidence/E10's components are not the build's: {problems:?}. Run \
         `just e10-component` and commit the result, saying in the commit message what \
         changed in the compiled components."
    );
}

/// **A component the build adds fails the check until it is committed
/// current**: the store with one query more, built; its components but that
/// one, committed: the check names it as not committed; committed with other
/// bytes, as stale; committed as built, not at all. And one committed that the
/// build no longer emits is named too.
#[test]
fn a_component_the_build_adds_fails_the_check_until_it_is_committed_current() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut sources = store_sources(&root);
    let places = "public query Places() -> List<Place>\n";
    let app = sources
        .iter_mut()
        .find(|s| s.contains(places))
        .expect("the store's app declares `Places`");
    app.push_str(
        "\npublic query PlacesAgain() -> List<Place>\n    freshness   1.hours\n    \
         consistency snapshot\n    cache       shared\n    concurrency one_per_key\n    \
         timeout     2.seconds\n{\n    Addresses.places()\n}\n",
    );
    let built =
        pw_core::program::build(&units_of(sources)).expect("the store and its query more build");
    let built = built_components(&built);
    let id = "store.page.PlacesAgain";
    let bytes = built
        .iter()
        .find(|(b, _)| b == id)
        .map(|(_, bytes)| bytes.clone())
        .expect("the query more is a component the build emits");
    let dir = tempfile::tempdir().expect("a directory");
    for (other, bytes) in built.iter().filter(|(b, _)| b != id) {
        std::fs::write(dir.path().join(format!("{other}.wasm")), bytes).expect("written");
    }
    assert_eq!(
        components_against(&built, dir.path()),
        vec![format!("{id}: built, not committed")]
    );
    std::fs::write(dir.path().join(format!("{id}.wasm")), b"stale").expect("written");
    assert_eq!(
        components_against(&built, dir.path()),
        vec![format!(
            "{id}: committed 5 bytes, built {} now",
            bytes.len()
        )]
    );
    std::fs::write(dir.path().join(format!("{id}.wasm")), &bytes).expect("written");
    assert_eq!(components_against(&built, dir.path()), Vec::<String>::new());
    std::fs::write(dir.path().join("store.page.Gone.wasm"), b"gone").expect("written");
    assert_eq!(
        components_against(&built, dir.path()),
        vec!["store.page.Gone: committed, not built".to_string()]
    );
}

/// **The committed page plan is what the compiler plans now** (ADR-0125).
///
/// The development server's tests render the store page by
/// `docs/evidence/E10/pages/store.page.StorePage.json` without linking the
/// compiler. A stale plan would let them pass against bindings or reads the
/// compiler no longer produces.
#[test]
fn the_committed_page_plan_is_what_the_compiler_plans_now() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let units: Vec<pw_core::check::Unit> = store_sources(&root)
        .into_iter()
        .enumerate()
        .map(|(i, src)| pw_core::check::Unit {
            path: format!("{i}.pw"),
            hir: lower_file(&src, &parse_tree(&src).green),
            src,
        })
        .collect();
    // As `pw build` plans it, which `just e10-component` commits: the plan,
    // and each signal's first value, which the build computes (ADR-0130).
    // `page_values::pages` alone leaves the first values out, and agreed with
    // the build only while the store held no signal.
    let built = pw_core::program::build(&units).expect("the store builds");
    let store = built
        .pages
        .iter()
        .find(|p| p.page == "store.page.StorePage~ui")
        .expect("the store page is planned");
    let fresh = serde_json::to_value(store.plan.as_ref().expect("its plan")).expect("serializes");
    let path = "docs/evidence/E10/pages/store.page.StorePage~ui.json";
    let committed: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(root.join(path))
            .unwrap_or_else(|e| panic!("{path}: {e} — run `just e10-component`")),
    )
    .expect("the committed plan parses");
    assert_eq!(
        committed, fresh,
        "{path} is stale. Run `just e10-component` and commit it."
    );
}

/// **The committed handler modules are what the compiler emits now.**
///
/// `docs/evidence/E10/handlers/<identity>.mjs` is what `just e10-handlers`
/// recorded `pw emit-handlers` writing for the store. A stale one would record
/// a handler the compiler no longer produces, under an identity the document
/// may no longer name. The directory holds exactly the current set.
#[test]
fn the_committed_handlers_are_what_the_compiler_emits_now() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let units: Vec<pw_core::check::Unit> = store_sources(&root)
        .into_iter()
        .enumerate()
        .map(|(i, src)| pw_core::check::Unit {
            path: format!("{i}.pw"),
            hir: lower_file(&src, &parse_tree(&src).green),
            src,
        })
        .collect();
    let dir = root.join("docs/evidence/E10/handlers");
    let mut fresh: Vec<(String, String)> = pw_core::backend::js::compile(&units)
        .expect("the store checks")
        .into_iter()
        .map(|c| match c.module {
            pw_core::backend::wasm::Encoding::Encoded(m) => {
                (format!("{}.mjs", m.identity), m.source)
            }
            other => panic!("a handler in `{}` was not compiled: {other}", c.declaration),
        })
        .collect();
    fresh.sort();
    let mut committed: Vec<(String, String)> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("{}: {e} — run `just e10-handlers`", dir.display()))
        .map(|e| {
            let path = e.expect("entry").path();
            (
                path.file_name().unwrap().to_string_lossy().to_string(),
                std::fs::read_to_string(&path).expect("read"),
            )
        })
        .collect();
    committed.sort();
    let differing: std::collections::BTreeSet<&String> = fresh
        .iter()
        .chain(&committed)
        .filter(|entry| !(fresh.contains(entry) && committed.contains(entry)))
        .map(|(name, _)| name)
        .collect();
    assert!(
        differing.is_empty(),
        "docs/evidence/E10/handlers/ is stale: {differing:?} differ between what is \
         committed and what the compiler emits now. Run `just e10-handlers` and commit \
         the result, saying in the commit message what changed in the compiled handlers."
    );
}

/// **The kiokun slice's committed build is what `pw build` produces now.**
///
/// `spikes/kiokun/server` serves `docs/evidence/E10/kiokun/` without linking
/// the compiler, so a stale file there would be a slice running something the
/// compiler no longer builds. Every file, byte for byte, and no extra ones.
#[test]
fn the_committed_kiokun_build_is_what_the_compiler_builds_now() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut units = Vec::new();
    for dir in [
        "packages/pw-std",
        "packages/pw-platform-web",
        "examples/kiokun",
    ] {
        let mut ps: Vec<std::path::PathBuf> = std::fs::read_dir(root.join(dir))
            .unwrap_or_else(|e| panic!("{dir}: {e}"))
            .map(|e| e.expect("entry").path())
            .filter(|p| p.extension().is_some_and(|x| x == "pw"))
            .collect();
        ps.sort();
        for p in ps {
            let src = std::fs::read_to_string(&p).expect("read");
            units.push(pw_core::check::Unit {
                path: p.display().to_string(),
                hir: lower_file(&src, &parse_tree(&src).green),
                src,
            });
        }
    }
    let b = pw_core::program::build(&units).expect("the slice checks");
    assert!(b.refusals().is_empty(), "{:?}", b.refusals());

    // What `pw build` writes, as it writes it: every file, in every
    // directory. Until 2026-10-05 this compared four kinds of file, and `pw
    // build` had come to write a graph and page plans beside them, so the
    // recipe that rebuilds the directory made it fail here.
    let built = std::env::temp_dir().join(format!("pw-kiokun-build-{}", std::process::id()));
    std::fs::remove_dir_all(&built).ok();
    b.write(&built).expect("the build writes");
    fn files(dir: &std::path::Path) -> Vec<(String, Vec<u8>)> {
        let mut out = Vec::new();
        let mut stack = vec![dir.to_path_buf()];
        while let Some(at) = stack.pop() {
            for e in std::fs::read_dir(&at)
                .unwrap_or_else(|e| panic!("{}: {e} — run `just e10-kiokun`", at.display()))
            {
                let path = e.expect("entry").path();
                if path.is_dir() {
                    stack.push(path);
                } else {
                    let name = path.strip_prefix(dir).unwrap().display().to_string();
                    out.push((name, std::fs::read(&path).expect("read")));
                }
            }
        }
        out.sort();
        out
    }
    let fresh = files(&built);
    std::fs::remove_dir_all(&built).ok();
    let committed = files(&root.join("docs/evidence/E10/kiokun"));
    let differing: std::collections::BTreeSet<&String> = fresh
        .iter()
        .chain(&committed)
        .filter(|entry| !(fresh.contains(entry) && committed.contains(entry)))
        .map(|(name, _)| name)
        .collect();
    assert!(
        differing.is_empty(),
        "docs/evidence/E10/kiokun/ is stale: {differing:?} differ from what `pw build` \
         produces now. Run `just e10-kiokun` and commit the result."
    );
}

//! **A resource's clauses are held to PW2005** (ADR-0251): what its
//! `acquire` clause makes, the resource holds; what its `release` clause is
//! given, it ends, exactly once on every path.
//!
//! A `resource` declaration's clauses are terms, lowered outside the body
//! the affine check walked; a statement's, in a component, are a call and
//! the block after it. Until ADR-0251 neither `release` was held to
//! anything: one that never ended its handle passed, in either form. Each
//! test states one case, with its control.

use pw_core::check::check_sources;
use pw_core::effects::Inference;
use pw_core::lower::lower_file;
use pw_core::resolve::Workspace;
use pw_core::signatures::Signatures;
use pw_syntax::parse_tree;

/// The `.pw` files of `dir`, under the repository, by name.
fn files(dir: &str) -> Vec<(String, String)> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut paths: Vec<std::path::PathBuf> = std::fs::read_dir(root.join(dir))
        .unwrap_or_else(|e| panic!("{dir}: {e}"))
        .map(|e| e.expect("entry").path())
        .filter(|p| p.extension().is_some_and(|x| x == "pw"))
        .collect();
    paths.sort();
    paths
        .into_iter()
        .map(|p| {
            let src = std::fs::read_to_string(&p).expect("read");
            (p.display().to_string(), src)
        })
        .collect()
}

/// One diagnostic of `app.pw`: its code, its message, the text it
/// underlines, its related labels, and its repairs.
type Found = (String, String, String, Vec<String>, Vec<String>);

/// What the checker reports of `app.pw`, with the platform and the store's
/// domain and library.
fn found(src: &str) -> Vec<Found> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut program = Vec::new();
    for d in ["packages/pw-std", "packages/pw-platform-web"] {
        program.extend(files(d));
    }
    program.push((
        "examples/domain.pw".to_string(),
        std::fs::read_to_string(root.join("examples/domain.pw")).expect("domain"),
    ));
    program.extend(files("examples/lib"));
    program.push(("app.pw".to_string(), src.to_string()));
    check_sources(&program)
        .into_iter()
        .filter(|(n, _)| n == "app.pw")
        .flat_map(|(_, ds)| ds)
        .map(|d| {
            (
                d.code.to_string(),
                d.message.clone(),
                src[d.primary_span.clone()].to_string(),
                d.related.iter().map(|r| r.label.clone()).collect(),
                d.repairs.into_iter().map(|r| r.description).collect(),
            )
        })
        .collect()
}

/// Each diagnostic's code and message.
fn said(f: &[Found]) -> Vec<(&str, &str)> {
    f.iter().map(|f| (f.0.as_str(), f.1.as_str())).collect()
}

/// A `resource` declaration, as A-007 writes it: `ACQUIRE` its `acquire`
/// clause's body, `RELEASE` its `release` clause's.
const DECLARED: &str = "module m\n\nimport browser.{ ElementRef, MapHandle, MapError }\n\
     import domain.{ LatLng }\n\nimport Maps\nimport VendorSdk\n\n\
     resource StoreMap(container: ElementRef, center: LatLng)\n    \
     -> Result<MapHandle, MapError>\n{\n    placement browser\n    affine\n    \
     acquire {\n        ACQUIRE\n    }\n    \
     release(handle) {\n        RELEASE\n    }\n}\n";

/// A component's `resource` statement, as A-019 writes it.
const STATEMENT: &str = "module m\n\nimport Maps\nimport VendorSdk\nimport domain.{ LatLng }\n\n\
     component LazyMap(center: LatLng) {\n    placement browser\n\n    \
     let visible = observe intersection(self, threshold = 0.1) -> Bool\n\n    \
     resource map when visible {\n        scope component\n        \
     acquire {\n            ACQUIRE\n        }\n        \
     release(handle) {\n            RELEASE\n        }\n    }\n\n    \
     view { <section aria-label=\"Store location\" /> }\n}\n";

/// The resource in each form, acquiring with `acquire` and releasing with
/// `release`: `container` is `self` in the component.
fn both(acquire: &str, release: &str) -> [String; 2] {
    [
        DECLARED
            .replace("ACQUIRE", acquire)
            .replace("RELEASE", release),
        STATEMENT
            .replace("ACQUIRE", &acquire.replace("container", "self"))
            .replace("RELEASE", &release.replace("container", "self")),
    ]
}

const CREATE: &str = "Maps.create(container, center)";

#[test]
fn a_release_clause_ends_what_it_is_given() {
    for src in both(CREATE, "Maps.destroy(handle)") {
        assert_eq!(found(&src), vec![], "{src}");
    }
    // The control: a `release` that ends nothing, in each form.
    for src in both(CREATE, "()") {
        let f = found(&src);
        assert_eq!(
            said(&f),
            vec![(
                "PW2005",
                "affine resource `handle: MapHandle` is not consumed on every path"
            )],
            "{src}"
        );
        assert_eq!(
            f[0].3[0],
            "`handle` is what its resource's `acquire` made, and this `release` must end it"
        );
        assert_eq!(
            f[0].4,
            vec!["end `handle` on this path, with `destroy`".to_string()]
        );
    }
}

/// `handle.closed` runs `closed(handle)` (ADR-0048), in a clause as in a body, and each of
/// `handle.closed()` and `handle.closed` is one run.
#[test]
fn a_member_read_in_a_clause_runs_what_it_names() {
    let with = |src: String| {
        let closed = "fn closed(h: MapHandle) -> () !{ dom.mutate, resource.release<MapHandle> } {\n    \
                      Maps.destroy(h)\n}\n\n";
        let import = "import browser.{ MapHandle }\n";
        src.replace("resource StoreMap", &format!("{closed}resource StoreMap"))
            .replace(
                "import Maps\nimport VendorSdk\nimport domain",
                &format!("{import}import Maps\nimport VendorSdk\nimport domain"),
            )
            .replace("component LazyMap", &format!("{closed}component LazyMap"))
    };
    // What an `acquire` clause makes by one, its `release` ends as well.
    let made = "fn made(e: ElementRef) -> Result<MapHandle, MapError>\n    \
                !{ dom.mutate, layout.measure, resource.acquire<MapHandle> }\n\
                { Maps.create(e, LatLng { lat: 1.0, lng: 1.0 }) }\n\n";
    for acquire in ["made(container)", "container.made", "container.made()"] {
        for (release, says) in [
            ("Maps.destroy(handle)", None),
            (
                "()",
                Some("`handle: MapHandle` is not consumed on every path"),
            ),
        ] {
            let [declared, _] = both(acquire, release);
            let src = declared.replace("resource StoreMap", &format!("{made}resource StoreMap"));
            let found = found(&src);
            assert_eq!(found.len(), usize::from(says.is_some()), "{src}{found:#?}");
            for (told, says) in found.iter().zip(says) {
                assert!(told.1.contains(says), "{acquire}: {found:#?}");
            }
        }
    }
    for end in ["closed(handle)", "handle.closed", "handle.closed()"] {
        for src in both(CREATE, end) {
            assert_eq!(found(&with(src)), vec![], "{end}");
        }
        for src in both(CREATE, &format!("{end}\n        {end}")) {
            let src = with(src);
            let f = found(&src);
            assert_eq!(f.len(), 1, "{src}{f:#?}");
            assert!(f[0].1.contains("is released twice on one path"), "{f:#?}");
        }
    }
}

#[test]
fn a_release_clause_ends_it_once_on_every_path() {
    for src in both(CREATE, "Maps.destroy(handle)\n        Maps.destroy(handle)") {
        assert_eq!(
            said(&found(&src)),
            vec![(
                "PW2005",
                "affine resource `handle: MapHandle` is released twice on one path"
            )],
            "{src}"
        );
    }
    for src in both(
        CREATE,
        "if center.lat > 0.0 {\n            Maps.destroy(handle)\n        }",
    ) {
        assert_eq!(
            said(&found(&src)),
            vec![(
                "PW2005",
                "affine resource `handle: MapHandle` is not consumed on every path"
            )],
            "{src}"
        );
    }
}

#[test]
fn a_release_owes_nothing_where_its_acquire_acquires_nothing() {
    // `VendorSdk.mount` declares no `resource.acquire`, so what it makes is
    // no resource, and its `release` may end it any way it likes (A-024).
    for src in both("VendorSdk.mount(container, center)", "()") {
        assert_eq!(found(&src), vec![], "{src}");
    }
}

#[test]
fn an_acquisition_in_a_release_clause_is_held_or_refused() {
    // The `acquire` clause holds its value; a `release` clause's statement
    // drops one, and so does the clause, in which it is the last.
    for (release, drops) in [
        (
            format!("{CREATE}\n        Maps.destroy(handle)"),
            "affine resource `MapHandle` is acquired, and its statement drops it",
        ),
        (
            format!("Maps.destroy(handle)\n        {CREATE}"),
            "affine resource `MapHandle` is acquired, and its clause drops it",
        ),
    ] {
        for src in both(CREATE, &release) {
            let f = found(&src);
            assert!(said(&f).contains(&("PW2005", drops)), "{src}: {f:#?}");
        }
    }
}

#[test]
fn an_acquisition_in_a_key_is_the_clauses() {
    // A command gives its caller its body's value, and not a clause's: a
    // key's value names an entry, and nothing ends what it acquires.
    let src = "module m\n\nimport Carts\nimport Database\nimport context.{ current_session }\n\
               import Events.{ CartChanged }\nimport domain.{ CartError }\n\n\
               command clear_cart() -> Result<(), CartError>\n    requires SignedIn\n    \
               emits CartChanged(Database.begin())\n{\n    \
               let _cleared = Carts.clear(current_session())\n    Ok(())\n}\n";
    let f = found(src);
    assert!(
        said(&f).contains(&(
            "PW2005",
            "affine resource `DatabaseTransaction` is acquired, and its clause drops it"
        )),
        "{f:#?}"
    );
}

#[test]
fn a_release_clause_reads_its_own_bindings() {
    // `let end = Maps.destroy` in the clause is `Maps.destroy` where it is
    // called (ADR-0080), in a declaration's clause as in a statement's.
    for src in both(CREATE, "let end = Maps.destroy\n        end(handle)") {
        assert_eq!(found(&src), vec![], "{src}");
    }
}

#[test]
fn what_an_acquire_clause_binds_moves_to_its_resource() {
    // Bound, then the clause's value: the resource holds it.
    for src in both(
        &format!("let made = {CREATE}\n        made"),
        "Maps.destroy(handle)",
    ) {
        assert_eq!(found(&src), vec![], "{src}");
    }
    // The control: bound, and not its value.
    for src in both(
        &format!("let made = {CREATE}\n        {CREATE}"),
        "Maps.destroy(handle)",
    ) {
        let f = found(&src);
        assert!(
            said(&f).contains(&(
                "PW2005",
                "affine resource `made: MapHandle` is not consumed on every path"
            )),
            "{src}: {f:#?}"
        );
    }
}

/// A `return` in a clause gives back the clause's value: an `acquire`'s is the resource's to
/// hold, and a `release`'s is no one's.
#[test]
fn a_return_in_a_clause_gives_what_the_clause_does() {
    let early = format!("if center.lat > 0.0 {{ return {CREATE} }}\n        ");
    for made in [
        format!("return {CREATE}"),
        format!("{early}{CREATE}"),
        format!("let made = {CREATE}\n        return made"),
        format!("let made = {CREATE}\n        if center.lat > 0.0 {{ return made }}\n        made"),
    ] {
        for src in both(&made, "Maps.destroy(handle)") {
            assert_eq!(found(&src), vec![], "{src}");
        }
    }
    let dropped = both(CREATE, &format!("{early}Maps.destroy(handle)"));
    let f = found(&dropped[0]);
    let clause = "affine resource `MapHandle` is acquired, and its clause drops it";
    assert!(said(&f).contains(&("PW2005", clause)), "{f:#?}");
    // The nearest clause's, in a resource that an `acquire` holds.
    let nested = |release: &str| {
        let inner = format!(
            "resource inner {{\n            scope component\n            \
             acquire {{ {CREATE} }}\n            release(j) {{ {release} }}\n        }}\n        \
             {CREATE}"
        );
        both(&inner, "Maps.destroy(handle)")
    };
    for src in nested("Maps.destroy(j)") {
        assert_eq!(found(&src), vec![], "{src}");
    }
    for (release, says) in [
        (format!("Maps.destroy(j)\n return {CREATE}"), clause),
        (
            "return j".to_string(),
            "affine resource `j: MapHandle` is not consumed on every path",
        ),
        (
            format!("let y = {CREATE}\n Maps.destroy(j)\n return y"),
            "affine resource `y: MapHandle` is not consumed on every path",
        ),
    ] {
        for src in nested(&release) {
            assert_eq!(said(&found(&src)), [("PW2005", says)], "{src}");
        }
    }
    // Nor is one that stands in the held resource, in no clause of it.
    let loose = format!(
        "resource inner {{\n            scope component\n            return {CREATE}\n            \
         acquire {{ {CREATE} }}\n            release(j) {{ Maps.destroy(j) }}\n        }}\n        \
         {CREATE}"
    );
    for src in both(&loose, "Maps.destroy(handle)") {
        let dropped = "affine resource `MapHandle` is acquired, and its statement drops it";
        assert_eq!(said(&found(&src)), [("PW2005", dropped)], "{src}");
    }
    // A block after a call of the module's own `release` is no clause of a resource.
    let own = "fn release(k: Int) -> () { () }\n\n\
               fn made(c: ElementRef, l: LatLng) -> Result<MapHandle, MapError> {\n    \
               release(1)\n    { return Maps.create(c, l) }\n}\n";
    let src = format!(
        "module m\n\nimport Maps\nimport browser.{{ ElementRef, MapHandle, MapError }}\n\
         import domain.{{ LatLng }}\n\n{own}"
    );
    assert_eq!(found(&src), vec![], "{src}");
}

/// **What a `release` is given is what its resource acquired**: whose it is, and its type, in a
/// `resource` that a module declares as in a component's. A declared one's was nothing's, so a
/// secret was logged by the way it is ended; and once ADR-0473 read these clauses below a
/// line of the body too, one there, which had been told, was not.
#[test]
fn what_a_release_is_given_is_what_was_acquired() {
    let program = |row: &str, answer: &str, clauses: &str| {
        format!(
            "module m\n\nimport log\nimport secrets\n\
             import capability.{{ Payments, Public, Secret }}\n\n\
             type Handle = Handle {{ id: Int }}\n\nfn sized(n: Int) -> () !{{}} {{ () }}\n\n\
             fn tried() -> Result<Handle, String> !{{}} {{ Ok(Handle {{ id: 1 }}) }}\n\n\
             resource map(n: Int){answer} !{{{row}}}{clauses}\n"
        )
    };
    let row = " log<Public>, secret<Payments> ";
    let labelled = "acquire { secrets.payments() }";
    let logs = "release(h) { log.public(h) }";
    let refused = "cannot log a `Secret<Payments>` value at privacy level `Public`";
    for clauses in [
        format!(" {{\n    {labelled}\n    {logs}\n}}"),
        format!(" {{\n    let k = 1\n    {labelled}\n    {logs}\n}}"),
        format!(" {{\n    {labelled}\n    let k = 1\n    {logs}\n}}"),
        format!(" {{\n    log.public(\"a\")\n    {labelled}\n    {logs}\n}}"),
        format!(" {{\n    scope component\n    {logs}\n    {labelled}\n}}"),
        " {\n    acquire {\n        let k = secrets.payments()\n        k\n    }\n    \
             release(h) {\n        let same = h\n        log.public(\"it is {same}\")\n    }\n}"
            .to_string(),
    ] {
        let src = program(row, "", &clauses);
        assert_eq!(said(&found(&src)), [("PW5006", refused)], "{src}");
        // The control: what is no one's may be logged so.
        let right = src
            .replace("secrets.payments()", "\"a\"")
            .replace(", secret<Payments>", "");
        assert_eq!(said(&found(&right)), [], "{right}");
    }
    // By an early return too, and by what decides which value that is.
    let whose = "import context.{ current_session }\n\nfn own() -> String {\n    \
                 if current_session() == current_session() { \"b\" } else { \"c\" }\n}\n\ntype Handle";
    for (acquire, right) in [
        ("if n > 0 { return own() }\n \"a\"", "own()"),
        ("let k = own()\n if n > 0 { return k }\n \"a\"", "own()"),
        (
            "if current_session() == current_session() { return \"b\" }\n \"a\"",
            "current_session() == current_session()",
        ),
        (
            "let mut k = \"a\"\n if n > 0 { k = own() }\n return k",
            "own()",
        ),
    ] {
        let clauses = format!(" {{\n    acquire {{\n {acquire}\n }}\n    {logs}\n}}");
        let src = program(" log<Public>, session.read ", "", &clauses)
            .replace("\ntype Handle", &format!("\n{whose}"));
        let told = found(&src);
        let codes: Vec<&str> = told.iter().map(|f| f.0.as_str()).collect();
        assert_eq!(codes, ["PW5006"], "{src}\n{told:?}");
        let public = if right == "own()" { "\"b\"" } else { "n > 0" };
        let src = src.replace(acquire, &acquire.replace(right, public));
        assert_eq!(said(&found(&src)), [], "{src}");
    }
    // Its type, or its success where it can fail.
    for (answer, acquire, held) in [
        ("", "Handle { id: 1 }", "m.Handle"),
        (" -> Result<Handle, String>", "tried()", "m.Handle"),
        ("", "\"a\"", "String"),
    ] {
        let clauses =
            format!(" {{\n    acquire {{ {acquire} }}\n    release(h) {{ sized(h) }}\n}}");
        let src = program("", answer, &clauses);
        let told = found(&src);
        let codes: Vec<&str> = told.iter().map(|f| f.0.as_str()).collect();
        assert_eq!(codes, ["PW0605"], "{src}\n{told:?}");
        assert!(told[0].1.contains(&format!("`{held}`")), "{told:?}");
        assert_eq!(told[0].2, "h", "{told:?}");
    }
    let right = " {\n    acquire { 1 }\n    release(h) { sized(h) }\n}";
    assert_eq!(said(&found(&program("", "", right))), []);
}

/// A declaration of each kind with `WORK` in its body or its clause, the clause alone and
/// below a line of its declaration's own.
fn each_with(work: &str, row: &str) -> Vec<String> {
    let mut out = vec![format!(
        "fn made(n: Int) -> Int !{{{row}}} {{\n{work}\n}}\n"
    )];
    for line in ["", "    let k = 1\n"] {
        out.extend([
            format!(
                "resource made(n: Int) -> Int !{{{row}}} {{\n{line}    acquire {{\n{work}\n    \
                 }}\n    release(h) {{ () }}\n}}\n"
            ),
            format!(
                "resource made(n: Int) -> Int !{{{row}}} {{\n{line}    acquire {{ 1 }}\n    \
                 release(h) {{\n{work}\n    }}\n}}\n"
            ),
            format!("paint made(n: Int) !{{{row}}} {{\n{line}    draw(c) {{\n{work}\n    }}\n}}\n"),
        ]);
    }
    out
}

/// The module every program below is written in.
const MODULE: &str = "module m\n\nimport log\nimport secrets\nimport List\n\
     import capability.{ Payments, Public, Secret }\n\n\
     type Price = Price { id: Int }\n\n\
     fn row(n: Int) -> Int !{ database.read<Price> }\n    host \"store:data/x#a\"\n\n\
     fn tried(n: Int) -> Result<Int, String> !{} { Ok(n) }\n\n\
     fn says() -> () !{ log<Public> } { log.public(\"a\") }\n\n\
     fn fails() -> Result<Int, Secret<Payments>> !{ secret<Payments> } {\n    \
     Err(secrets.payments())\n}\n\n";

/// **A clause's block is work as a function's is**, wherever it stands: what a function is
/// told of a statement, a clause that holds it is told. Until 2026-12-31 a rule that goes
/// down through a body from its root read a declared clause's block where a line of its
/// declaration stood above it, and not where none did.
#[test]
fn a_clause_is_told_what_a_function_is() {
    let logs = " log<Public>, secret<Payments> ";
    let decided = |then: &str| format!("        let s = secrets.payments()\n{then}\n        1");
    let reads = " database.read<Price> ";
    for (row, work, told) in [
        ("", "        tried(1)\n        2".to_string(), "PW0618"),
        (
            "",
            "        if n == 1 { tried(1) }\n        2".into(),
            "PW0618",
        ),
        (
            "",
            "        for i in [1] { tried(i) }\n        2".into(),
            "PW0618",
        ),
        (
            logs,
            decided("        if s == s { log.public(\"a\") }"),
            "PW5006",
        ),
        (logs, decided("        if s == s { says() }"), "PW5006"),
        (
            logs,
            decided("        if n == 1 { () } else if s == s { log.public(\"a\") }"),
            "PW5006",
        ),
        (
            logs,
            decided("        match s == s {\n true => log.public(\"a\"),\n false => ()\n }"),
            "PW5006",
        ),
        (
            logs,
            decided(
                "        let mut a = \"a\"\n        if s == s { a = \"b\" }\n        log.public(a)",
            ),
            "PW5006",
        ),
        (
            reads,
            "        for i in [1, 2] { row(i) }\n        1".into(),
            "PW0405",
        ),
        (
            reads,
            "        let xs = List.map([1, 2], i => row(i))\n        1".into(),
            "PW0405",
        ),
        (
            reads,
            "        let g = i => row(i)\n        let xs = List.map([1, 2], g)\n        1".into(),
            "PW0405",
        ),
    ] {
        for each in each_with(&work, row) {
            let told_of: Vec<String> = found(&format!("{MODULE}{each}"))
                .into_iter()
                .map(|f| f.0)
                .collect();
            assert_eq!(told_of, [told], "{each}");
        }
    }
    let inner = "resource inner {\n scope component\n acquire { if n > 0 { return n }; 2 }\n \
                 release(j) { if n > 0 { return () }; () }\n }";
    // One given the key of a read reads as often as it is made: named, and where its
    // `release` reads by what its `acquire` answers.
    for clauses in [
        "acquire { row(n) }\n    release(h) { () }",
        "acquire { n }\n    release(h) { let r = row(h); () }",
        "acquire { let m = n; m }\n    release(h) { let r = row(h); () }",
        "acquire {\n if n > 0 { return n }\n 1\n }\n    release(h) { let r = row(h); () }",
        "acquire {\n INNER\n n\n }\n    release(h) { let r = row(h); () }",
    ] {
        for uses in [
            "List.map(xs, made)",
            "List.map(xs, i => made(i))",
            "for x in xs { let m = made(x); () }\n    xs",
        ] {
            let src = format!(
                "{MODULE}resource made(n: Int) -> Int {{\n    {clauses}\n}}\n\n\
                 fn uses(xs: List<Int>) -> List<Int> {{\n    {uses}\n}}\n"
            )
            .replace("INNER", inner);
            let codes: Vec<String> = found(&src).into_iter().map(|f| f.0).collect();
            assert_eq!(codes, ["PW0405"], "{src}");
            // A `return` in a resource that its `acquire` holds is that one's, not its own.
            let src = src.replace("\n n\n }", "\n 1\n }");
            let codes: Vec<String> = found(&src).into_iter().map(|f| f.0).collect();
            let still = if clauses.contains("INNER") {
                vec![]
            } else {
                vec!["PW0405"]
            };
            assert_eq!(codes, still, "{src}");
        }
    }
    // The controls: each made right is told nothing.
    for (row, work) in [
        ("", "        let a = tried(1)\n        2".to_string()),
        (
            " log<Public> ",
            "        if n == n { log.public(\"a\") }\n        1".into(),
        ),
        (reads, "        row(1)\n        1".into()),
        ("", "        let f = y => y + 1\n        f(1)".into()),
    ] {
        for each in each_with(&work, row) {
            assert_eq!(said(&found(&format!("{MODULE}{each}"))), [], "{each}");
        }
    }
}

/// **What a clause performs, its declaration does**, so who uses it does. A resource that
/// declares no row had its clause's effects told to no one who called it, unless a line
/// stood above the clause.
#[test]
fn what_a_clause_performs_reaches_who_uses_it() {
    let uses = "\nfn through(n: Int) {\n    made(n)\n    ()\n}\n\n\
         fn pure() -> () !{} {\n    through(1)\n    ()\n}\n";
    let each = |work: &str| -> Vec<String> {
        let all = each_with(work, "").into_iter();
        all.filter(|e| e.starts_with("resource"))
            .map(|e| format!("{MODULE}{}{uses}", e.replace(" !{}", "")))
            .collect()
    };
    for src in each("        log.public(\"a\")\n        1") {
        let told = found(&src);
        let codes: Vec<&str> = told.iter().map(|f| f.0.as_str()).collect();
        assert_eq!(codes, ["PW0400"], "{src}\n{told:?}");
        assert!(told[0].1.contains("log<Public>"), "{told:?}");
    }
    for src in each("        1") {
        assert_eq!(said(&found(&src)), [], "{src}");
    }
    // As a rule that asks a body alone is answered.
    for of in each_with("        says()\n        1", " log<Public> ") {
        let src = format!("{MODULE}{of}");
        let hir = lower_file(&src, &parse_tree(&src).green);
        let ws = Workspace::build(&[&hir]);
        let sigs = Signatures::build(&ws, &[&hir]);
        let mut inference = Inference::new(&sigs, &ws);
        inference.run(&[&hir]);
        let made = hir
            .all_decls()
            .find(|(_, d)| d.name == "made")
            .expect("made");
        let body = hir.body(made.1.body.expect("a body"));
        let sources = inference.infer_at(0, body).sources;
        let effects: Vec<&str> = sources.iter().map(|s| s.effect.as_str()).collect();
        assert_eq!(effects, ["log<Public>"], "{src}");
    }
}

/// **A resource an element mounts does its work in its own scope**, as a query a page binds
/// does: `<map-container resource={StoreMap} />` (A-007) is no call of the view that writes
/// it. Named anywhere else it may be called there, and is charged; and so is anything else
/// that is written there.
#[test]
fn one_an_element_mounts_is_charged_to_no_view() {
    let codes = |src: &str| -> Vec<String> { found(src).into_iter().map(|f| f.0).collect() };
    for resource in each_with("        log.public(\"a\")\n        1", " log<Public> ")
        .into_iter()
        .filter(|e| e.starts_with("resource"))
    {
        let view = |inside: &str| {
            format!("{MODULE}{resource}\nview V(n: Int) !{{}} {{\n    {inside}\n}}\n")
        };
        let mounts = view("<map-box resource={made} n={n} />");
        assert_eq!(codes(&mounts), [""; 0], "{mounts}");
        for charged in [
            "made(n)",
            "logs",
            "logs(n)",
            "if n == 1 { made } else { made }",
        ] {
            let src = format!(
                "{}\nfn logs(n: Int) -> Int !{{ log<Public> }} {{ log.public(\"a\"); 1 }}\n",
                view(&format!("<map-box resource={{{charged}}} n={{n}} />"))
            );
            assert!(codes(&src).contains(&"PW0400".to_string()), "{src}");
        }
        let holds = format!(
            "{MODULE}{resource}\nfn same(f: fn(Int) -> Int) -> String !{{}} {{ \"a\" }}\n\n\
             fn holds() -> String !{{}} {{ same(made) }}\n"
        );
        assert_eq!(codes(&holds), ["PW0400"], "{holds}");
    }
    // A type of its name is another thing, and does not stand for it.
    for (row, work, told) in [
        (" log<Public> ", "log.public(\"a\")", vec![]),
        (
            " secret<Payments> ",
            "let s = secrets.payments()",
            vec!["PW5005"],
        ),
    ] {
        let typed = format!(
            "{MODULE}resource Price(n: Int) -> Int !{{{row}}} {{\n    \
             acquire {{ {work}; 1 }}\n    release(h) {{ () }}\n}}\n\n\
             view V(n: Int) !{{}} {{\n    <map-box resource={{Price}} n={{n}} />\n}}\n"
        );
        assert_eq!(codes(&typed), told, "{typed}");
    }
    // A name of the view's own is what the view was given.
    let given = format!(
        "{MODULE}resource made(n: Int) -> Int !{{ secret<Payments> }} {{\n    \
         acquire {{ let s = secrets.payments(); 1 }}\n    release(h) {{ () }}\n}}\n\n\
         view V(made: Int) !{{}} {{\n    <map-box resource={{made}} />\n}}\n"
    );
    assert_eq!(codes(&given), [""; 0], "{given}");
}

/// Its scope is the browser's, as a handler's is (ADR-0113), so what it does is what the
/// browser may.
#[test]
fn one_an_element_mounts_does_what_the_browser_may() {
    let program = |of: &str, row: &str, work: &str| {
        format!(
            "{MODULE}resource made(n: Int) -> Int{row} {{\n{of}    \
             acquire {{\n        {work}\n        1\n    }}\n    release(h) {{ () }}\n}}\n\n\
             view V(n: Int) !{{}} {{\n    <map-box resource={{made}} n={{n}} />\n}}\n"
        )
    };
    let labelled = "let s = secrets.payments()";
    for (row, work, effect) in [
        (" !{ secret<Payments> }", labelled, "secret<Payments>"),
        ("", labelled, "secret.read"),
        (" !{ database }", "row(1)", "database.read<Price>"),
        (
            " !{ database.read<Price> }",
            "row(1)",
            "database.read<Price>",
        ),
    ] {
        let src = program("", row, work);
        let f = found(&src);
        let says = format!(
            "`V` mounts `made`, which performs `{effect}`, and the browser cannot grant it"
        );
        assert_eq!(said(&f), [("PW5005", says.as_str())], "{src}");
        assert_eq!(f[0].2, "made", "{src}");
        // One that says where it is placed is told there, and once.
        let placed = found(&program("    placement browser\n", row, work));
        assert_eq!(placed.len(), 1, "{placed:?}");
        assert!(!placed[0].1.contains("mounts"), "{placed:?}");
    }
    for row in ["", " !{ log<Public> }"] {
        assert_eq!(found(&program("", row, "log.public(\"a\")")), [], "{row}");
    }
}

/// **What a resource answers is its `acquire`'s and its lines'**, and whose each is goes with
/// it. It was its last statement's: a `release` below a line of the declaration's own said
/// whose the resource is, and an `acquire` never did.
#[test]
fn whose_a_resource_is_is_whose_its_acquire_made() {
    let row = " log<Public>, secret<Payments> ";
    let uses = format!(
        "\nfn logs() -> () !{{{row}}} {{\n    log.public(made(1))\n}}\n\n\
         fn holds() -> () !{{{row}}} {{\n    let m = made(1)\n    log.public(m)\n}}\n"
    );
    let codes = |acquire: &str, release: &str, line: &str| -> Vec<String> {
        let src = format!(
            "{MODULE}resource made(n: Int) !{{{row}}} {{\n{line}    acquire {{ {acquire} }}\n    \
             release(h) {{ {release} }}\n}}\n{uses}"
        );
        found(&src).into_iter().map(|f| f.0).collect()
    };
    let labelled = "secrets.payments()";
    for line in ["", "    let k = 1\n"] {
        for made in [
            labelled.to_string(),
            format!("let s = {labelled}\n        s"),
            format!("if n == 1 {{ return {labelled} }}\n        \"a\""),
            format!("let s = {labelled}\n        if s == s {{ \"a\" }} else {{ \"b\" }}"),
            "let n = fails()?\n        \"a\"".to_string(),
        ] {
            assert_eq!(
                codes(&made, "()", line),
                ["PW5006", "PW5006"],
                "{line}{made}"
            );
        }
        for ends in [
            labelled.to_string(),
            format!("if n == 1 {{ return {labelled} }}\n        ()"),
            "let n = fails()?\n        ()".to_string(),
        ] {
            assert_eq!(codes("\"a\"", &ends, line), [""; 0], "{line}{ends}");
        }
    }
    // A declaration's own line that answers nothing says nothing, and one that does does.
    let k = "    let k = secrets.payments()\n";
    assert_eq!(codes("\"a\"", "()", k), [""; 0]);
    for line in [
        format!("    if n == 1 {{ return {labelled} }}\n"),
        "    let k = fails()?\n".to_string(),
    ] {
        assert_eq!(codes("\"a\"", "()", &line), ["PW5006", "PW5006"], "{line}");
    }
    let last = format!(
        "{MODULE}resource made(n: Int) !{{{row}}} {{\n    acquire {{ \"a\" }}\n    \
         release(h) {{ () }}\n    {labelled}\n}}\n{uses}"
    );
    let told: Vec<String> = found(&last).into_iter().map(|f| f.0).collect();
    assert_eq!(told, ["PW5006", "PW5006"], "{last}");
}

/// A component's `resource` gives its `release` what its `acquire` made, in either order.
#[test]
fn a_components_release_is_given_it_in_either_order() {
    let program = |clauses: [&str; 2]| {
        format!(
            "{MODULE}component C(n: Int) {{\n    resource map {{\n        scope component\n        \
             {}\n        {}\n    }}\n    view {{ <p>a</p> }}\n}}\n",
            clauses[0], clauses[1]
        )
    };
    let (acquire, release) = ("acquire { \"a\" }", "release(h) { row(h) }");
    for clauses in [[acquire, release], [release, acquire]] {
        let src = program(clauses);
        let told = found(&src);
        let of = |code: &str| told.iter().filter(|f| f.0 == code).count();
        assert_eq!(of("PW0605"), 1, "{src}\n{told:?}");
        let right = found(&src.replace("\"a\" }", "1 }"));
        assert!(right.iter().all(|f| f.0 != "PW0605"), "{right:?}");
    }
}

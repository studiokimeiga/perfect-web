//! **A host binding is an operation a host provides** (ADR-0262): `host
//! "namespace:package/interface#name"`, each part a WIT identifier, held to
//! that where it is written (PW0335). Until ADR-0262 any string was taken,
//! and the uploads track's `host "feed:uploads#claim"`, with no interface,
//! broke WIT generation for every component, by an error naming no line.
//!
//! And an operation of `pw:` is the platform's to bind (ADR-0458): a
//! module that is not the platform's is refused (PW0373), and calls the
//! function the platform gives. Each test states one case, with its control.

use pw_core::check::check_sources;

fn platform() -> Vec<(String, String)> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut out = Vec::new();
    for dir in ["packages/pw-std", "packages/pw-platform-web"] {
        let mut paths: Vec<std::path::PathBuf> = std::fs::read_dir(root.join(dir))
            .unwrap_or_else(|e| panic!("{dir}: {e}"))
            .map(|e| e.expect("entry").path())
            .filter(|p| p.extension().is_some_and(|x| x == "pw"))
            .collect();
        paths.sort();
        for p in paths {
            let src = std::fs::read_to_string(&p).expect("read");
            out.push((p.display().to_string(), src));
        }
    }
    out
}

/// What `app.pw` reports with the platform: each diagnostic's code, its
/// message, and the text its primary span covers.
fn reported(src: &str) -> Vec<(String, String, String)> {
    let mut program = platform();
    program.push(("app.pw".to_string(), src.to_string()));
    check_sources(&program)
        .into_iter()
        .filter(|(n, _)| n == "app.pw")
        .flat_map(|(_, ds)| {
            ds.into_iter().map(|d| {
                let at = src[d.primary_span.start..d.primary_span.end].to_string();
                (d.code.to_string(), d.message, at)
            })
        })
        .collect()
}

/// A function the host provides, bound as `binding` is written.
fn bound(binding: &str) -> String {
    format!(
        "module app\n\ntype Cart = Cart {{ items: Int }}\n\n\
         fn cart() -> Cart !{{ database.read<Cart> }}\n    host {binding}\n"
    )
}

#[test]
fn the_uploads_tracks_binding_with_no_interface_is_refused_where_it_is_written() {
    let src = bound("\"feed:uploads#claim\"");
    let got = reported(&src);
    assert_eq!(got.len(), 1, "{got:?}");
    let (code, message, at) = &got[0];
    assert_eq!(code, "PW0335");
    assert!(message.contains("names no interface"), "{message}");
    assert!(at.contains("feed:uploads#claim"), "{at}");
    // The control: the same operation with its interface.
    assert!(reported(&bound("\"feed:uploads/leases#claim\"")).is_empty());
}

#[test]
fn each_part_of_a_binding_is_a_wit_identifier() {
    for (binding, why) in [
        ("feed:data/posts#timeline", "not quoted"),
        ("\"feed:data/posts\"", "no operation after `#`"),
        ("\"data/posts#timeline\"", "no namespace"),
        ("\"feed:data/posts#\"", "a part is empty"),
        ("\"feed:data/Posts#timeline\"", "mixes cases"),
        ("\"feed:data/posts#2nd\"", "begins with `2`"),
        ("\"feed:data/posts#time_line\"", "has `_`"),
        ("\"feed:data/posts#time--line\"", "an empty word"),
        ("\"feed::data/posts#timeline\"", "begins with `:`"),
    ] {
        let got = reported(&bound(binding));
        assert!(
            got.len() == 1 && got[0].0 == "PW0335" && got[0].1.contains(why),
            "{binding}: {got:?}"
        );
    }
    // The controls, as wit-parser takes them: an uppercase word, and a word
    // of digits after the first.
    for binding in ["\"feed:data/HTTP-posts#read-2\"", "\"a:b/c#d\""] {
        assert!(
            reported(&bound(binding)).is_empty(),
            "{binding}: {:?}",
            reported(&bound(binding))
        );
    }
}

#[test]
fn a_malformed_binding_stops_the_build_at_check_and_never_reaches_wit() {
    let units = |src: &str| -> Vec<pw_core::check::Unit> {
        let mut program = platform();
        program.push(("app.pw".to_string(), src.to_string()));
        program
            .into_iter()
            .map(|(path, src)| pw_core::check::Unit {
                hir: pw_core::lower::lower_file(&src, &pw_syntax::parse_tree(&src).green),
                path,
                src,
            })
            .collect()
    };
    let query = "\npublic query Carted() -> Cart\n    freshness 0.seconds\n    \
                 consistency strong\n    cache shared\n{\n    cart()\n}\n";
    let refused = match pw_core::build::build(&units(&(bound("\"feed:uploads#claim\"") + query))) {
        Ok(build) => build.refusals().join("\n"),
        Err(why) => why,
    };
    assert!(refused.contains("PW0335"), "{refused}");
    assert!(!refused.contains("WIT"), "{refused}");
    // The control builds.
    let built = pw_core::build::build(&units(&(bound("\"feed:uploads/leases#claim\"") + query)))
        .expect("builds");
    assert!(built.refusals().is_empty(), "{:?}", built.refusals());
}

/// Each function of the platform's sources that binds an operation of `pw:`:
/// the source's path and text, and the binding.
fn platforms_bindings() -> Vec<(String, String, String)> {
    let mut out = Vec::new();
    for (path, src) in platform() {
        let hir = pw_core::lower::lower_file(&src, &pw_syntax::parse_tree(&src).green);
        for (_, d) in hir.all_decls() {
            if let Some(host) = d.policy("host")
                && host.value.contains("\"pw:")
            {
                out.push((path.clone(), src.clone(), host.value.clone()));
            }
        }
    }
    out
}

#[test]
fn an_application_binds_no_operation_of_the_platforms() {
    // Each the platform binds, one no host provides, one that an `upload`
    // gives, and one of a package the platform does not have.
    let mut bindings: Vec<String> = platforms_bindings().into_iter().map(|b| b.2).collect();
    assert!(bindings.len() >= 13, "{bindings:?}");
    bindings.extend(
        [
            "\"pw:host/carts#add\"",
            "\"pw:uploads/post-image#claim\"",
            "\"pw:hosting/session#read\"",
        ]
        .map(String::from),
    );
    for binding in &bindings {
        let got = reported(&bound(binding));
        assert_eq!(got.len(), 1, "{binding}: {got:?}");
        let (code, message, at) = &got[0];
        assert_eq!(code, "PW0373", "{binding}");
        assert!(message.contains("`cart` binds"), "{message}");
        assert!(at.contains(binding.as_str()), "{at}");
    }
    // The controls: an operation of the application's own, in a package of
    // its own whatever its interface is called, and one whose namespace only
    // begins as the platform's does.
    for binding in ["\"app:host/session#read\"", "\"pws:host/session#read\""] {
        let got = reported(&bound(binding));
        assert!(got.is_empty(), "{binding}: {got:?}");
    }
    // One that is no operation is told that alone (PW0335).
    let got = reported(&bound("\"pw:host/Session#read\""));
    assert!(got.len() == 1 && got[0].0 == "PW0335", "{got:?}");
    // And a table's, bound by hand, is told by the table's rule (PW0362).
    let got = reported(&bound("\"pw:tables/carts#get\""));
    assert!(got.len() == 1 && got[0].0 == "PW0362", "{got:?}");
    // An event is an operation of the platform's outbox, and binds nothing.
    let got = reported("module app\n\nevent Added(items: Int)\n");
    assert!(got.is_empty(), "{got:?}");
    // What an `upload` gives, the compiler binds.
    let got = reported(
        "module PostImage\n\nupload PostImage\n    route      \"/uploads/post-image\"\n    \
         serves     \"/images\"\n    max_bytes  5_000_000\n    types      png, jpeg\n    \
         max_width  4096\n    max_height 4096\n",
    );
    assert!(got.is_empty(), "{got:?}");
}

#[test]
fn what_the_platform_gives_is_called() {
    let me = "module app\n\nimport capability.{ Session, SessionId }\n\
              import context.{ current_session }\n\n\
              fn me() -> Session<SessionId> !{ session.read }";
    // The function the message sends its reader to, where one binds the
    // operation; and where none does, a package of the application's own.
    let repairs = |src: &str| -> Vec<String> {
        let mut program = platform();
        program.push(("app.pw".to_string(), src.to_string()));
        check_sources(&program)
            .into_iter()
            .filter(|(n, _)| n == "app.pw")
            .flat_map(|(_, ds)| ds)
            .flat_map(|d| d.repairs)
            .map(|r| r.description)
            .collect()
    };
    let bound_by_hand = format!("{me}\n    host \"pw:host/session#read\"\n");
    let said = repairs(&bound_by_hand).join("\n");
    assert!(said.contains("context.current_session"), "{said}");
    for (binding, instead) in [
        ("\"pw:host/carts#add\"", "a package of your own"),
        ("\"pw:host/outbox#added\"", "declare an `event`"),
        ("\"pw:uploads/post-image#claim\"", "declare an `upload`"),
    ] {
        let said = repairs(&bound(binding)).join("\n");
        assert!(said.contains(instead), "{binding}: {said}");
    }
    // And the same where the program was not given the platform's sources.
    let alone = [("app.pw".to_string(), bound_by_hand.clone())];
    let said: Vec<String> = check_sources(&alone)
        .into_iter()
        .flat_map(|(_, ds)| ds)
        .filter(|d| d.code == "PW0373")
        .flat_map(|d| d.repairs)
        .map(|r| r.description)
        .collect();
    assert!(
        said.len() == 1 && said[0].contains("context.current_session"),
        "{said:?}"
    );
    // The control: the function called.
    let got = reported(&format!("{me} {{\n    current_session()\n}}\n"));
    assert!(got.is_empty(), "{got:?}");
}

#[test]
fn a_module_is_the_platforms_by_its_text_and_not_by_a_name_it_takes() {
    let theirs = platforms_bindings();
    let (path, src, _) = theirs
        .iter()
        .find(|(p, _, _)| p.ends_with("context.pw"))
        .expect("context.pw");
    // In the platform's place, at its path and under its module's name, with
    // one line of its own: each of its bindings is refused.
    let forged = format!("{src}\n// An application's.\n");
    let mut program = platform();
    for (p, s) in &mut program {
        if p == path {
            s.clone_from(&forged);
        }
    }
    let refused = |program: &[(String, String)]| -> usize {
        check_sources(program)
            .into_iter()
            .flat_map(|(_, ds)| ds)
            .filter(|d| d.code == "PW0373")
            .count()
    };
    let bound_there = theirs.iter().filter(|(p, _, _)| p == path).count();
    assert_eq!(refused(&program), bound_there);
    // The control: the platform as it is, which is every source of it that
    // binds one, wherever it was put.
    assert_eq!(refused(&platform()), 0);
    let moved: Vec<(String, String)> = platform()
        .into_iter()
        .enumerate()
        .map(|(i, (_, src))| (format!("elsewhere/{i}.pw"), src))
        .collect();
    assert_eq!(refused(&moved), 0);
    // And with its lines ended as a checkout on Windows ends them.
    let returned: Vec<(String, String)> = platform()
        .into_iter()
        .map(|(p, src)| (p, src.replace("\r\n", "\n").replace('\n', "\r\n")))
        .collect();
    assert_eq!(refused(&returned), 0);
}

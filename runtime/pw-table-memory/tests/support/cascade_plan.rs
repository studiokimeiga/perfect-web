// ADR-0441's empty two-hop case. The planner sees only the declarations and
// the component's imports. No rows exist when the host selects its lock.
use super::*;

const FILES: &[(&str, &str)] = &[
    (
        "Image.pw",
        r#"module Image
upload Image
    route "/uploads/image"
    serves "/images"
    max_bytes 5000000
    types png, jpeg
    max_width 4096
    max_height 4096
"#,
    ),
    (
        "Roots.pw",
        r#"module Roots
import capability.{ UserId }
type Root = Root { author: UserId, id: Int }
public table Roots
    row Root
    key author, id
    bounded 1
    owned by author
    dependents Replies
"#,
    ),
    (
        "Replies.pw",
        r#"module Replies
import capability.{ UserId }
type Reply = Reply { author: UserId, id: Int, parent: UserId, post: Int }
public table Replies
    row Reply
    key author, id
    index by_parent on parent, post
    bounded 1
    owned by author
    lifetime parent, post in Roots
    dependents Photos
"#,
    ),
    (
        "Photos.pw",
        r#"module Photos
import capability.{ UserId }
import Image
type Photo = Photo { author: UserId, id: Int, image: Option<Image.Ref> }
public table Photos
    row Photo
    key author, id
    bounded 1
    owned by author
    asset image from Image
    lifetime author, id in Replies
"#,
    ),
    (
        "FeedData.pw",
        r#"module FeedData
import Roots
import Replies
import Photos
import Image
source FeedData
    holds Roots, Replies, Photos, Image
    transactions serializable
    reads strong
    changes none
    sets one_call
"#,
    ),
    (
        "app.pw",
        r#"module owned.app
import Roots
import context.{ current_user }
import capability.{ id_of }

predicate SignedIn
    says "Sign in first."

predicate OwnsRoot(id: Int)
    says "Only its author can delete a post."
{
    match Roots.get(id_of(current_user()), id) {
        Some(_) => true,
        None => false,
    }
}

fn erase(id: Int) -> () {
    Roots.delete_subtree(current_user(), id)
}

command Remove(id: Int) -> Int
    requires SignedIn, OwnsRoot(id)
    transaction serializable
{
    let removed = erase(id)
    id
}
"#,
    ),
];

fn compile(from: &str, to: &str) -> Result<pw_core::build::Build, String> {
    assert!(FILES.iter().any(|(_, text)| text.contains(from)));
    pw_core::build::build(&units_of(
        FILES
            .iter()
            .map(|(name, text)| (name.to_string(), text.replace(from, to)))
            .collect(),
    ))
}

fn remove_command(build: &pw_core::build::Build) -> Component {
    let contracts = pw_host::ComponentContract::from_json(
        &serde_json::to_string(&build.contracts).expect("contracts"),
    )
    .assert_ok("read contracts");
    let contract = contracts
        .into_iter()
        .find(|c| c.component_id == "owned.app.Remove")
        .assert_ok("Remove component");
    let (_, Built::Component { compiled, .. }) = build
        .components
        .iter()
        .find(|(name, _)| *name == contract.component_id)
        .assert_ok("artifact")
    else {
        panic!("no component")
    };
    let bytes = compiled.component.bytes.clone();
    let imports = pw_host::engine::imports_of(&bytes).assert_ok("Remove component");
    Component {
        bytes,
        contract,
        imports,
    }
}

#[test]
fn compiled_cascade_without_indirect_asset_needs_only_tables() {
    let files = FILES
        .iter()
        .map(|(name, text)| {
            (
                name.to_string(),
                text.replace(", image: Option<Image.Ref>", "")
                    .replace("    asset image from Image\n", ""),
            )
        })
        .collect();
    let build = pw_core::build::build(&units_of(files)).assert_ok("non-asset fixture");
    assert!(build.refusals().is_empty());
    assert_eq!(build.uploads.len(), 1);
    let wire = build.tables_artifact().assert_ok("emit plan");
    let uploads = serde_json::to_string(&build.uploads).expect("serialize");
    let c = remove_command(&build);
    assert_eq!(
        pw_host::tables::cascade::preview_work(
            &wire,
            &wire,
            &uploads,
            &c.contract,
            &c.granted(),
            &c.imports
        ),
        Ok(Work::Tables)
    );
}

#[test]
fn compiled_cascade_schema_needs_review_when_bound_changes() {
    use pw_core::tables::Schema;
    let build = compile("Roots", "Roots").assert_ok("two-hop fixture");
    let lock = Schema::read(&build.schema.written()).assert_ok("read lifetime schema");
    assert_eq!(lock, build.schema);
    let mut downgraded = lock.clone();
    downgraded.schema = 1;
    refused(Schema::read(&downgraded.written()), "format");
    let changed = units_of(
        FILES
            .iter()
            .map(|(name, text)| (name.to_string(), text.replace("bounded 1", "bounded 2")))
            .collect(),
    );
    refused(
        pw_core::build::build_with(&changed, Some(&lock)),
        "changing lifetime table",
    );
}

#[test]
fn compiled_cascade_plan() {
    let build = compile("Roots", "Roots").assert_ok("two-hop fixture");
    assert!(build.refusals().is_empty(), "{:?}", build.refusals());
    assert_eq!(build.schema.schema, 2);
    assert_eq!(build.cascades.len(), 1);
    let plan = &build.cascades[0];
    assert_eq!(plan.root, "Roots");
    assert_eq!(plan.rows, 3);
    assert_eq!(plan.writes, ["Photos", "Replies", "Roots"]);
    let wire = build.tables_artifact().assert_ok("emit plan");
    let uploads = serde_json::to_string(&build.uploads).unwrap();
    for table in &build.tables.tables {
        assert!(table.functions.iter().all(|f| !f.primitive.writes() || f.primitive == pw_core::tables::Primitive::Insert));
    }
    assert!(pw_host::tables::Manifest::from_json(&wire).is_err());
    refused(
        MemoryTables::new_with_uploads(build.tables.clone(), &uploads),
        "lifetime",
    );
    let c = remove_command(&build);
    assert!(
        c.imports
            .iter()
            .any(|i| i == "pw:tables/roots#delete-subtree")
    );
    assert!(
        !c.imports
            .iter()
            .any(|i| i.contains("photos") || i.contains("replies"))
    );
    let grants = c.granted();
    assert!(grants.handle("database.write<Photos>").is_none());
    let work = |approved: &str,
                candidate: &str,
                contract: &pw_host::ComponentContract,
                actual: &[String]| {
        pw_host::tables::cascade::preview_work(
            approved, candidate, &uploads, contract, &grants, actual,
        )
    };
    assert_eq!(
        work(&wire, &wire, &c.contract, &c.imports),
        Ok(Work::Uploads)
    );
    refused(
        work(&wire, &wire, &c.contract, &[]),
        "incorrect cascade imports",
    );
    refused(
        pw_host::tables::cascade::preview_work(
            &wire,
            &wire,
            &uploads,
            &c.contract,
            &pw_host::Granted::default(),
            &c.imports,
        ),
        "incorrect cascade grants",
    );
    let mut altered = c.contract.clone();
    altered
        .required_capabilities
        .retain(|c| c.name() != "database.cascade<Roots>");
    refused(
        work(&wire, &wire, &altered, &c.imports),
        "incorrect cascade grants",
    );
    // The ABI label alone cannot vouch for a predicate binding.
    let mut wrong = c.contract.clone();
    let export = wrong.exports[0].component.as_mut().assert_ok("command");
    let check = export
        .authorization
        .iter_mut()
        .find(|a| a.component.is_some())
        .assert_ok("compiled predicate");
    check.arguments = vec![99];
    refused(
        work(&wire, &wire, &wrong, &c.imports),
        "wrong cascade command or authorization",
    );
    for (pointer, replacement, reason) in [
        (
            "/commands/0/writes",
            json!(["Replies", "Roots"]),
            "incorrect cascade write set",
        ),
        (
            "/commands/0/writes",
            json!(["Other", "Photos", "Replies", "Roots"]),
            "incorrect cascade write set",
        ),
        ("/commands/0/rows", json!(2), "incorrect cascade write set"),
        ("/commands/0/root", json!("Replies"), "invalid cascade root"),
        (
            "/manifest/tables/1/lifetime/dependents",
            json!([]),
            "endpoints disagree",
        ),
        (
            "/manifest/tables/1/lifetime/parent/fields",
            json!(["parent"]),
            "invalid indexed lifetime key",
        ),
        (
            "/manifest/tables/1/source",
            json!("Other"),
            "multiple sources",
        ),
        ("/format", json!(3), "unknown cascade format"),
    ] {
        let mut changed: serde_json::Value = serde_json::from_str(&wire).unwrap();
        *changed.pointer_mut(pointer).unwrap() = replacement;
        let changed = changed.to_string();
        refused(
            work(&wire, &changed, &c.contract, &c.imports),
            "unapproved cascade artifact",
        );
        refused(work(&changed, &changed, &c.contract, &c.imports), reason);
    }
}

#[test]
fn compiled_cascade_rejects_incomplete_or_unsafe_declarations() {
    for (from, to, why) in [
        (
            "lifetime parent, post",
            "lifetime parent",
            "full parent key",
        ),
        (
            "lifetime parent, post",
            "lifetime post, parent",
            "full parent key",
        ),
        ("index by_parent on parent, post", "", "reverse index"),
        ("dependents Replies", "", "not accepted by the parent"),
        (
            "lifetime author, id in Replies",
            "",
            "matching child declaration",
        ),
        (
            "transactions serializable",
            "transactions snapshot",
            "serializable source",
        ),
        (
            "public table Photos",
            "table Photos",
            "bounded public owned table",
        ),
        ("Roots.delete_subtree", "Roots.delete", "delete"),
        (
            "requires SignedIn, OwnsRoot(id)",
            "requires OwnsRoot(id)",
            "signed-in command",
        ),
    ] {
        refused(compile(from, to), why);
    }
}

#[test]
fn compiled_cascade_requires_broad_delivery_even_for_a_grandchild_read_in_a_helper() {
    let program = |listener: &str, emits: &str| {
        let app = r#"module owned.app
import Photos
import capability.{ UserId }
event Deleted(post: Int)
event Changed(photo: Int)

fn present(author: UserId, id: Int) -> Bool {
    match Photos.get(author, id) {
        Some(_) => true,
        None => false,
    }
}

query Visible(author: UserId, id: Int) -> Bool
    freshness 30.seconds
    consistency strong
    LISTENER
{
    present(author, id)
}

query Unrelated(id: Int) -> Int
    consistency strong
{
    id
}
"#;
        let files = FILES
            .iter()
            .map(|(name, text)| {
                let src = text
                    .replace("module owned.app", app)
                    .replace("LISTENER", listener)
                    .replace(
                        "transaction serializable",
                        &format!("transaction serializable\n    {emits}"),
                    );
                (name.to_string(), src)
            })
            .collect();
        pw_core::build::build(&units_of(files))
    };
    let emits = "emits Deleted(id)";
    let ok = program("invalidates_on Deleted(_)", emits).assert_ok("broad delivery");
    assert!(ok.refusals().is_empty(), "{:?}", ok.refusals());
    assert_eq!(ok.cascades[0].readers, ["owned.app.Visible"]);
    for (listener, emission) in [
        ("invalidates_on Deleted(id)", emits),
        ("invalidates_on Changed(_)", emits),
        ("", emits),
        ("invalidates_on Deleted(_)", ""),
    ] {
        refused(
            program(listener, emission),
            "broad invalidation for owned.app.Visible",
        );
    }
}

#[test]
fn compiled_cascade_counts_a_self_link_once_and_requires_two_optional_fields() {
    let compile_posts = |fields: &str, parent: &str| {
        let files = FILES
            .iter()
            .map(|(name, text)| {
                let text = text
                    .replace(
                        "type Root = Root { author: UserId, id: Int }",
                        &format!("type Root = Root {{ author: UserId, id: Int, {fields} }}"),
                    )
                    .replace(
                        "dependents Replies",
                        &format!("dependents Roots, Replies\n    lifetime {parent} in Roots"),
                    );
                (name.to_string(), text)
            })
            .collect();
        pw_core::build::build(&units_of(files))
    };
    let optional = "parent: Option<UserId>, post: Option<Int>";
    let build = compile_posts(optional, "parent, post").assert_ok("self-linked posts");
    assert_eq!(build.cascades[0].writes, ["Photos", "Replies", "Roots"]);
    assert_eq!(build.cascades[0].rows, 3);
    let wire = build.tables_artifact().assert_ok("plan");
    let component = remove_command(&build);
    let uploads = serde_json::to_string(&build.uploads).assert_ok("upload declarations");
    let work = |plan: &str| {
        pw_host::tables::cascade::preview_work(
            plan,
            plan,
            &uploads,
            &component.contract,
            &component.granted(),
            &component.imports,
        )
    };
    assert_eq!(work(&wire), Ok(Work::Uploads));
    let mut artifact: serde_json::Value = serde_json::from_str(&wire).assert_ok("artifact");
    let mut single = artifact.clone();
    let root = single["manifest"]["tables"]
        .as_array_mut()
        .assert_ok("tables")
        .iter_mut()
        .find(|t| t["name"] == "Roots")
        .assert_ok("root");
    let fields = root["fields"].as_array_mut().assert_ok("root fields");
    let string_type = fields
        .iter()
        .find(|f| f["name"] == "author")
        .assert_ok("author")["stored"]
        .clone();
    fields
        .iter_mut()
        .find(|f| f["name"] == "id")
        .assert_ok("post ID")["stored"] = string_type;
    refused(work(&single.to_string()), "owner and integer key");
    let tables = artifact["manifest"]["tables"]
        .as_array_mut()
        .assert_ok("tables");
    let root = tables
        .iter_mut()
        .find(|t| t["name"] == "Roots")
        .assert_ok("root");
    root["lifetime"]["parent"]["fields"] = json!(["author", "id"]);
    let changed = artifact.to_string();
    refused(work(&changed), "invalid indexed lifetime key");
    for (fields, link) in [
        ("parent: UserId, post: Int", "parent, post"),
        ("parent: Option<UserId>, post: Int", "parent, post"),
        ("parent: UserId, post: Option<Int>", "parent, post"),
        (optional, "post, parent"),
        (optional, "author, id"),
    ] {
        refused(compile_posts(fields, link), "full parent key");
    }
}

#[test]
fn compiled_cascade_rejects_a_self_link_without_an_integer_post_id() {
    for (key, parent, fields) in [
        ("author", "parent", "author: UserId, parent: Option<UserId>"),
        (
            "author, id",
            "parent, post",
            "author: UserId, id: String, parent: Option<UserId>, post: Option<String>",
        ),
    ] {
        let source = format!(
            r#"module Posts
import capability.{{ UserId }}
type Post = Post {{ {fields} }}
public table Posts
    row Post
    key {key}
    owned by author
    bounded 4
    lifetime {parent} in Posts
    dependents Posts
"#
        );
        let data = r#"module PostData
import Posts
source PostData
    holds Posts
    transactions serializable
    reads strong
    changes none
    sets one_call
"#;
        let units = units_of(vec![
            ("Posts.pw".into(), source),
            ("PostData.pw".into(), data.into()),
        ]);
        refused(pw_core::build::build(&units), "owner and integer key");
    }
}

#[test]
fn compiled_cascade_requires_integer_ids_even_without_a_self_link() {
    for change_root in [false, true] {
        let files = FILES
            .iter()
            .filter(|(name, _)| *name != "app.pw")
            .map(|(name, text)| {
                let source = if change_root {
                    match *name {
                        "Roots.pw" => text.replace("id: Int", "id: String"),
                        "Replies.pw" => text.replace("post: Int", "post: String"),
                        _ => text.to_string(),
                    }
                } else if matches!(*name, "Replies.pw" | "Photos.pw") {
                    text.replace("id: Int", "id: String")
                } else {
                    text.to_string()
                };
                (name.to_string(), source)
            })
            .collect();
        refused(
            pw_core::build::build(&units_of(files)),
            "owner and integer key",
        );
    }
}

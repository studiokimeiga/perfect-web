use pw_core::tables::{
    FieldSchema, FunctionJson, IndexSchema, ParamJson, Plan, Primitive, ReferenceSchema, Schema,
    Step, Stored, TableJson, TableSchema, TablesJson,
};
use pw_table_memory::{Error, MemoryTables};
use serde_json::{Value, json};
#[path = "support/assert_result.rs"]
mod assert_result;
use assert_result::*;

use std::sync::Arc;

fn field(name: &str, stored: Stored) -> FieldSchema {
    FieldSchema {
        name: name.into(),
        ty: name.into(),
        stored,
    }
}
fn string() -> Stored {
    Stored::String {
        min_length: None,
        max_length: None,
    }
}
fn integer() -> Stored {
    Stored::Int {
        at_least: None,
        at_most: None,
    }
}
fn function(name: &str, primitive: Primitive, by: &[&str], sort: &[&str]) -> FunctionJson {
    FunctionJson {
        relation: None,
        reader: None,
        name: name.into(),
        import: format!("pw:tables/likes#{}", name.replace('_', "-")),
        primitive,
        effect: if primitive.writes() {
            "write".into()
        } else {
            "read".into()
        },
        by: by.iter().map(|s| (*s).into()).collect(),
        sorted_by: sort.iter().map(|s| (*s).into()).collect(),
        params: Vec::<ParamJson>::new(),
        returns: String::new(),
    }
}

fn manifest() -> TablesJson {
    let schema = TableSchema {
        lifetime: None,
        assets: Vec::new(),
        name: "Likes".into(),
        source: None,
        fields: vec![
            field("from", string()),
            field("to", string()),
            field("rank", integer()),
            field("note", Stored::Option(Box::new(string()))),
        ],
        key: vec!["from".into(), "to".into()],
        order: Some("rank".into()),
        indexes: vec![
            IndexSchema {
                name: "by_to".into(),
                fields: vec!["to".into()],
                unique: false,
            },
            IndexSchema {
                name: "by_rank".into(),
                fields: vec!["rank".into()],
                unique: true,
            },
        ],
        references: vec![],
    };
    let hash = Schema::of(vec![schema.clone()]).hash;
    TablesJson {
        hash: hash.clone(),
        tables: vec![TableJson {
            windows: Vec::new(),
            owner: None,
            shares: Vec::new(),
            private: Vec::new(),
            public: false,
            shared_sequence: false,
            schema,
            module: "Likes".into(),
            interface: "pw:tables/likes".into(),
            row: "Like".into(),
            bounded: Some(50),
            functions: vec![
                function("get", Primitive::Get, &["from", "to"], &[]),
                function(
                    "get_many",
                    Primitive::GetMany,
                    &["from", "to"],
                    &["from", "to", "rank"],
                ),
                function(
                    "of_from",
                    Primitive::Prefix,
                    &["from"],
                    &["rank", "from", "to"],
                ),
                function(
                    "of_from_many",
                    Primitive::PrefixMany,
                    &["from"],
                    &["from", "rank", "to"],
                ),
                function("by_to", Primitive::Index, &["to"], &["rank", "from", "to"]),
                function(
                    "by_to_many",
                    Primitive::IndexMany,
                    &["to"],
                    &["to", "rank", "from"],
                ),
                function("by_rank", Primitive::Index, &["rank"], &[]),
                function("all", Primitive::All, &[], &["rank", "from", "to"]),
                function("insert", Primitive::Insert, &[], &[]),
                function("put", Primitive::Put, &[], &[]),
                function("delete", Primitive::Delete, &["from", "to"], &[]),
                function("delete_of_from", Primitive::DeletePrefix, &["from"], &[]),
            ],
        }],
        migration: Plan {
            from: None,
            to: hash,
            steps: vec![Step::CreateTable {
                table: "Likes".into(),
            }],
        },
    }
}
fn call(name: &str) -> String {
    format!("pw:tables/likes#{name}")
}
fn like(from: &str, to: &str, rank: i64) -> Value {
    json!({ "from": from, "to": to, "rank": rank, "note": null })
}

#[test]
fn compiler_manifest_drives_reads_without_app_specific_storage() {
    let db = MemoryTables::new(manifest()).assert_ok("valid domain result");
    db.transaction(|tx| {
        tx.write(&call("insert"), &[like("a", "c", 10)])?;
        tx.write(&call("insert"), &[like("a", "b", 2)])?;
        tx.write(&call("insert"), &[like("d", "c", 5)])?;
        Ok(())
    })
    .assert_ok("valid domain result");
    assert_eq!(
        db.read(&call("get"), &[json!("a"), json!("b")])
            .assert_ok("valid domain result"),
        like("a", "b", 2)
    );
    assert_eq!(
        db.read(&call("get"), &[json!("unknown"), json!("b")])
            .assert_ok("valid domain result"),
        Value::Null
    );
    assert_eq!(
        db.read(&call("of-from"), &[json!("a")])
            .assert_ok("valid domain result"),
        json!([like("a", "b", 2), like("a", "c", 10)])
    );
    assert_eq!(
        db.read(&call("by-to"), &[json!("c")])
            .assert_ok("valid domain result"),
        json!([like("d", "c", 5), like("a", "c", 10)])
    );
    assert_eq!(
        db.read(&call("by-rank"), &[json!(5)])
            .assert_ok("valid domain result"),
        like("d", "c", 5)
    );
    assert_eq!(
        db.read(&call("all"), &[]).assert_ok("valid domain result"),
        json!([like("a", "b", 2), like("d", "c", 5), like("a", "c", 10)])
    );
}

#[test]
fn set_queries_deduplicate_and_sort_not_by_input_order() {
    let db = MemoryTables::new(manifest()).assert_ok("valid domain result");
    db.transaction(|tx| {
        tx.write(&call("insert"), &[like("x", "d", 30)])?;
        tx.write(&call("insert"), &[like("z", "a", 3)])?;
        tx.write(&call("insert"), &[like("x", "b", 20)])?;
        Ok(())
    })
    .assert_ok("valid domain result");
    assert_eq!(
        db.read(
            &call("get-many"),
            &[json!([
                { "from": "x", "to": "d" }, { "from": "z", "to": "a" },
                { "from": "x", "to": "d" }, { "from": "missing", "to": "z" },
            ])]
        )
        .assert_ok("valid domain result"),
        json!([like("x", "d", 30), like("z", "a", 3)])
    );
    assert_eq!(
        db.read(&call("of-from-many"), &[json!(["z", "x", "x"])])
            .assert_ok("valid domain result"),
        json!([like("x", "b", 20), like("x", "d", 30), like("z", "a", 3)])
    );
    assert_eq!(
        db.read(&call("get-many"), &[json!([])])
            .assert_ok("valid domain result"),
        json!([])
    );
    assert_eq!(
        db.read(&call("by-to-many"), &[json!(["a", "d", "d"])])
            .assert_ok("valid domain result"),
        json!([like("z", "a", 3), like("x", "d", 30)])
    );
}

#[test]
fn rejected_and_abandoned_writes_do_not_publish() {
    let db = MemoryTables::new(manifest()).assert_ok("valid domain result");
    db.transaction(|tx| tx.write(&call("insert"), &[like("a", "b", 1)]))
        .assert_ok("valid domain result");
    assert!(matches!(
        db.transaction(|tx| {
            tx.write(&call("insert"), &[like("other", "c", 1)])?;
            Ok(())
        }),
        Err(Error::Conflict { .. })
    ));
    assert_eq!(
        db.read(&call("all"), &[]).assert_ok("valid domain result"),
        json!([like("a", "b", 1)])
    );

    let abandoned: Result<(), Error> = db.transaction(|tx| {
        tx.write(&call("insert"), &[like("other", "c", 2)])?;
        Err(Error::Input("business rule rejected".into()))
    });
    assert!(abandoned.is_err());
    assert_eq!(
        db.read(&call("all"), &[]).assert_ok("valid domain result"),
        json!([like("a", "b", 1)])
    );

    db.transaction(|tx| {
        tx.write(&call("put"), &[like("a", "b", 3)])?;
        tx.write(&call("insert"), &[like("new", "d", 4)])?;
        tx.write(&call("delete"), &[json!("new"), json!("d")])?;
        Ok(())
    })
    .assert_ok("valid domain result");
    assert_eq!(
        db.read(&call("all"), &[]).assert_ok("valid domain result"),
        json!([like("a", "b", 3)])
    );
}

#[test]
fn invalid_rows_and_schema_hash_fail_closed() {
    let db = MemoryTables::new(manifest()).assert_ok("valid domain result");
    for row in [
        json!({ "from": "a", "to": "b", "rank": "not-an-int", "note": null }),
        json!({ "from": "a", "to": "b", "rank": 1 }),
        json!({ "from": "a", "to": "b", "rank": 1, "note": null, "extra": 2 }),
        json!({ "from": "a", "to": "b", "rank": 1.25, "note": null }),
    ] {
        assert!(matches!(
            db.transaction(|tx| tx.write(&call("insert"), &[row])),
            Err(Error::Input(_))
        ));
    }
    let mut bad = manifest();
    bad.hash = "incorrect".into();
    assert!(matches!(MemoryTables::new(bad), Err(Error::Schema(_))));
    assert_eq!(
        db.read(&call("all"), &[]).assert_ok("valid domain result"),
        json!([])
    );
}

#[test]
fn transactions_serialize_concurrent_writers() {
    let db = Arc::new(MemoryTables::new(manifest()).assert_ok("valid domain result"));
    let mut threads = Vec::new();
    for n in 0..12 {
        let db = Arc::clone(&db);
        threads.push(std::thread::spawn(move || {
            db.transaction(|tx| {
                tx.write(&call("insert"), &[like("a", &format!("user-{n}"), n)])?;
                Ok(())
            })
        }));
    }
    let results = threads
        .into_iter()
        .map(|handle| handle.join().expect("transaction worker did not panic"))
        .collect::<Vec<_>>();
    assert!(
        results.iter().all(Result::is_ok),
        "every transaction commits"
    );
    assert_eq!(
        db.read(&call("all"), &[])
            .assert_ok("valid domain result")
            .as_array()
            .assert_ok("valid domain result")
            .len(),
        12
    );
}

#[test]
fn foreign_keys_are_validated_at_commit() {
    let mut m = manifest();
    let users = TableSchema {
        lifetime: None,
        assets: Vec::new(),
        name: "Users".into(),
        source: None,
        fields: vec![field("id", string())],
        key: vec!["id".into()],
        order: None,
        indexes: vec![],
        references: vec![],
    };
    m.tables.push(TableJson {
        windows: Vec::new(),
        owner: None,
        shares: Vec::new(),
        private: Vec::new(),
        public: false,
        shared_sequence: false,
        schema: users,
        module: "Users".into(),
        interface: "pw:tables/users".into(),
        row: "User".into(),
        bounded: None,
        functions: vec![FunctionJson {
            relation: None,
            reader: None,
            name: "insert".into(),
            import: "pw:tables/users#insert".into(),
            primitive: Primitive::Insert,
            effect: "write".into(),
            by: vec![],
            sorted_by: vec![],
            params: vec![],
            returns: String::new(),
        }],
    });
    m.tables[0].schema.references.push(ReferenceSchema {
        field: "to".into(),
        table: "Users".into(),
    });
    m.hash = Schema::of(m.tables.iter().map(|t| t.schema.clone()).collect()).hash;
    m.migration.to = m.hash.clone();
    let db = MemoryTables::new(m).assert_ok("valid domain result");
    assert!(matches!(
        db.transaction(|tx| tx.write(&call("insert"), &[like("a", "missing", 1)])),
        Err(Error::Input(_))
    ));
    db.transaction(|tx| {
        tx.write("pw:tables/users#insert", &[json!({ "id": "b" })])?;
        tx.write(&call("insert"), &[like("a", "b", 1)])?;
        Ok(())
    })
    .assert_ok("a valid transaction after a refused one commits");
    assert_eq!(
        db.read(&call("get"), &[json!("a"), json!("b")])
            .assert_ok("valid domain result"),
        like("a", "b", 1)
    );
}

#[test]
fn unused_imports_and_wrong_selectors_are_rejected() {
    let db = MemoryTables::new(manifest()).assert_ok("valid domain result");
    assert!(matches!(
        db.read("pw:tables/other#get", &[]),
        Err(Error::Input(_))
    ));
    assert!(matches!(
        db.read(&call("get"), &[json!("a")]),
        Err(Error::Input(_))
    ));
    assert!(matches!(
        db.read(&call("get-many"), &[json!({"from":"a", "to":"b"})]),
        Err(Error::Input(_))
    ));
    assert!(matches!(
        db.read(&call("insert"), &[]),
        Err(Error::Input(_))
    ));
}

fn admitted_table_reader(imports: &[&str]) -> (pw_host::ComponentContract, pw_host::Granted) {
    let declared: Vec<Value> = imports
        .iter()
        .map(|key| {
            let (interface, name) = key.split_once('#').assert_ok("interface#function");
            json!({
                "interface": interface,
                "name": name,
                "capability": "database.read<Likes>",
                "kind": "host_capability"
            })
        })
        .collect();
    let contract: pw_host::ComponentContract = serde_json::from_value(json!({
        "component_id": "likes.reader",
        "capability_mapping": pw_host::CAPABILITY_MAPPING,
        "abi_schema": "test",
        "required_capabilities": [{"family": "database", "operation": "read", "argument": "Likes"}],
        "allowed_placements": ["origin"],
        "imports": declared,
        "exports": []
    }))
    .assert_ok("valid domain result");
    let topology = pw_host::Topology::from_json(
        r#"{"nodes":[{"name":"origin","world":"origin","grants":["database.read<Likes>"]}]}"#,
    )
    .assert_ok("valid domain result");
    let actual: Vec<String> = imports.iter().map(|key| (*key).into()).collect();
    let admitted = pw_host::admit(&contract, &topology, "origin", &actual);
    assert!(admitted.is_admitted(), "{admitted:?}");
    let granted =
        pw_host::Granted::from(&admitted, &Default::default()).assert_ok("valid domain result");
    (contract, granted)
}

#[test]
fn admitted_component_selects_only_manifest_declared_get_and_get_many() {
    let db = MemoryTables::new(manifest()).assert_ok("valid domain result");
    let (contract, granted) =
        admitted_table_reader(&["pw:tables/likes#get-many", "pw:tables/likes#get"]);
    assert_eq!(
        db.read_host_imports(&contract, &granted)
            .assert_ok("valid domain result"),
        ["pw:tables/likes#get", "pw:tables/likes#get-many"]
    );

    // The manifest has get-many, but a contract that only imports get must
    // never receive the neighboring operation.
    let (contract, granted) = admitted_table_reader(&["pw:tables/likes#get"]);
    assert_eq!(
        db.read_host_imports(&contract, &granted)
            .assert_ok("valid domain result"),
        ["pw:tables/likes#get"]
    );
}

#[test]
fn table_host_refuses_unknown_writes_and_wildcard_imports() {
    let db = MemoryTables::new(manifest()).assert_ok("valid domain result");
    for denied in [
        // A write, into what the gate admits for a query.
        "pw:tables/likes#put",
        "pw:tables/other#get",
        "pw:tables/*#get",
        // The tables' namespace however it is spelt: versioned, or bare.
        "pw:tables@0.1.0/likes#get",
        "pw:tables#get",
    ] {
        let (contract, granted) = admitted_table_reader(&["pw:tables/likes#get", denied]);
        assert!(
            matches!(
                db.read_host_imports(&contract, &granted),
                Err(Error::Input(reason)) if reason.contains(denied)
            ),
            "{denied} must be refused, not silently omitted"
        );
    }
}

#[test]
fn table_host_refuses_ungranted_or_misclassified_read_and_manifest_mismatch() {
    let db = MemoryTables::new(manifest()).assert_ok("valid domain result");
    let (mut contract, granted) = admitted_table_reader(&["pw:tables/likes#get"]);
    contract.imports[0].kind = pw_host::ImportKind::Component;
    assert!(matches!(
        db.read_host_imports(&contract, &granted),
        Err(Error::Input(_))
    ));

    let (mut contract, _) = admitted_table_reader(&["pw:tables/likes#get"]);
    contract.required_capabilities.clear();
    let topology = pw_host::Topology::from_json(
        r#"{"nodes":[{"name":"origin","world":"origin","grants":[]}]}"#,
    )
    .assert_ok("valid domain result");
    let admission = pw_host::admit(
        &contract,
        &topology,
        "origin",
        &["pw:tables/likes#get".into()],
    );
    assert!(admission.is_admitted());
    let no_grants =
        pw_host::Granted::from(&admission, &Default::default()).assert_ok("valid domain result");
    assert!(matches!(
        db.read_host_imports(&contract, &no_grants),
        Err(Error::Input(_))
    ));

    let mut changed = manifest();
    changed.tables[0]
        .functions
        .iter_mut()
        .find(|f| f.primitive == Primitive::Get)
        .assert_ok("valid domain result")
        .effect = "write".into();
    // Refused where the manifest is read (the D2 integration): a get whose
    // effect says write is no manifest, so no gate ever binds from it.
    assert!(matches!(
        MemoryTables::new(changed),
        Err(Error::Schema(reason)) if reason.contains("pw:tables/likes#get")
    ));
}

#[test]
fn table_host_refuses_wrong_table_capability_even_when_admitted() {
    let db = MemoryTables::new(manifest()).assert_ok("valid domain result");
    let (mut contract, _) = admitted_table_reader(&["pw:tables/likes#get"]);
    // A forged contract and topology may agree on a grant for another table.
    // That does not authorize the compiler manifest's Likes table import.
    contract.imports[0].capability = "database.read<Other>".into();
    contract.required_capabilities[0].argument = Some("Other".into());
    let topology = pw_host::Topology::from_json(
        r#"{"nodes":[{"name":"origin","world":"origin","grants":["database.read<Other>"]}]}"#,
    )
    .assert_ok("valid domain result");
    let admission = pw_host::admit(
        &contract,
        &topology,
        "origin",
        &["pw:tables/likes#get".into()],
    );
    assert!(admission.is_admitted(), "{admission:?}");
    let granted =
        pw_host::Granted::from(&admission, &Default::default()).assert_ok("valid domain result");
    assert!(pw_host::linkable(&contract, &granted).contains(&"pw:tables/likes#get".into()));
    assert!(matches!(
        db.read_host_imports(&contract, &granted),
        Err(Error::Input(_))
    ));
}

#[test]
fn counts_include_zero_for_each_distinct_selector_and_follow_staging_and_snapshots() {
    let mut declared = manifest();
    for (name, primitive, by, sort) in [
        ("count_by_from", Primitive::Count, vec!["from"], vec![]),
        (
            "count_by_from_many",
            Primitive::CountMany,
            vec!["from"],
            vec!["from"],
        ),
        (
            "count_by_from_to_many",
            Primitive::CountMany,
            vec!["from", "to"],
            vec!["from", "to"],
        ),
        ("count_by_to", Primitive::Count, vec!["to"], vec![]),
        ("count_by_rank", Primitive::Count, vec!["rank"], vec![]),
    ] {
        declared.tables[0]
            .functions
            .push(function(name, primitive, &by, &sort));
    }
    let db = MemoryTables::new(declared).assert_ok("count manifest");
    db.transaction(|tx| {
        tx.write(&call("insert"), &[like("a", "b", 1)])?;
        tx.write(&call("insert"), &[like("a", "c", 2)])?;
        tx.write(&call("insert"), &[like("d", "c", 3)])?;
        Ok(())
    })
    .assert_ok("seeded");
    let count = |from: &str| {
        db.read(&call("count-by-from"), &[json!(from)])
            .assert_ok("prefix count")
    };
    assert_eq!(count("a"), json!(2));
    assert_eq!(count("missing"), json!(0));
    assert_eq!(
        db.read(&call("count-by-to"), &[json!("c")])
            .assert_ok("index count"),
        json!(2)
    );
    assert_eq!(
        db.read(&call("count-by-rank"), &[json!(3)])
            .assert_ok("unique count"),
        json!(1)
    );
    let calls = db.statements();
    assert_eq!(
        db.read(
            &call("count-by-from-many"),
            &[json!(["missing", "a", "a", "d"])]
        )
        .assert_ok("set count"),
        json!([
            {"key":"a", "count":2}, {"key":"d", "count":1}, {"key":"missing", "count":0}
        ])
    );
    assert_eq!(db.statements() - calls, 1);
    assert_eq!(
        db.read(
            &call("count-by-from-to-many"),
            &[json!([{"from":"a", "to":"c"}, {"from":"a", "to":"b"}, {"from":"a", "to":"z"}])]
        )
        .assert_ok("tuple counts"),
        json!([
            {"key":{"from":"a", "to":"b"}, "count":1}, {"key":{"from":"a", "to":"c"}, "count":1}, {"key":{"from":"a", "to":"z"}, "count":0}
        ])
    );
    assert_eq!(
        db.read(&call("count-by-from-many"), &[json!([])])
            .assert_ok("empty set"),
        json!([])
    );
    let snapshot = db.snapshot().assert_ok("snapshot");
    let mut command = db.begin().assert_ok("command");
    command
        .write(&call("insert"), &[like("a", "z", 4)])
        .assert_ok("staged");
    assert_eq!(
        command
            .read(&call("count-by-from"), &[json!("a")])
            .assert_ok("staged count"),
        json!(3)
    );
    assert_eq!(count("a"), json!(2));
    command.commit().assert_ok("commit");
    assert_eq!(count("a"), json!(3));
    assert_eq!(
        snapshot
            .read(&call("count-by-from"), &[json!("a")])
            .assert_ok("snapshot count"),
        json!(2)
    );
}

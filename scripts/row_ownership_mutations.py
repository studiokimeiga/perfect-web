#!/usr/bin/env python3
"""Mutation controls for track `row-ownership` (ADR-0384's H1 and H2):
whose a table's rows are, read and written by their reader alone, and a
predicate the program gives a body, asked by the host.

Each mutant undoes one guarantee and must be killed by a test:
1. the compiler: an owned read takes the reader's handle, never a plain id;
   a sharer is answered the seen row; an owned table gives no `all`; tables.json
   names each function's reader; PW0370, PW0368 and PW0369 each refuse, an
   owned table's bound among PW0368's; a reference stays within one owner's
   rows (PW6924, each of its three shapes); `private` is a declaration's
   visibility where a declaration's word follows;
2. the host: a handle is its caller's, and a call no one makes reads no
   owned row; an owned row is written by its owner alone, read by its owner
   field wherever that is in the row, and a row not exactly the table's is
   refused; a set form's handle is given back to each key; a sharer is
   answered the seen row; the manifest is held whole for its owners, its bound
   and its references among it; an owned import is typed as owned;
3. predicates (H2): a body answers a Bool and only reads (PW6905); a query
   may require one, keyed by its reader, never cached shared or keyed by its
   arguments alone, and no materialization depends on it (PW6907); a query
   that requires is read by a page's binding alone, never called, named or
   bound elsewhere (PW6926); a predicate with a body is required where it is
   seen and asked by no page (PW6925), whose ask is told PW6925 alone, the
   body's reads no effect of the page's; a requirement names the component
   that answers it, and the ABI names it too; the engine asks the program's
   predicate itself, before the export runs, from the program's compiled
   predicates, each one `predicate` export requiring nothing, under the
   export's limits and one budget, and the deployment never, on any path;
   its reads are its command's transaction's, which no other command enters
   between the predicate and the body;
4. L2 (ADR-0395): a table a reader's command writes, itself or through a
   command the clock runs on its behalf, says who may write its rows,
   `owned by` or `written by anyone`, never both (PW6920), and the grammar
   reads `written` as a clause only where a name follows; a `public` owned
   table is read by anyone with no handle, by any index, whole where
   bounded, and written by its owner alone, its key still the owner's, and
   it shares with no one, keeps nothing private and refers as a table no
   one owns; `public` is the one word a table takes; the host holds a
   public table's manifest whole by the same rules; and a table written by
   anyone whose rows name a user, wherever a row holds them, says who may
   read it (ADR-0462, PW6927), told alone where PW6920, PW6901, PW0369 or
   PW0370 asks the same;
5. L7's G10 (ADR-0440 amended 2026-11-17): what a command works on, by its
   artifact's imports (a claim, a publication or a discard, or a write of a
   table keeping an asset, works on the uploads; an attached read, an asset
   table's read and any other table's write do not; a program bound to no
   upload works on its tables alone), and memory refusing a command begun
   for its tables alone an asset's write and a publication;
6. L7's G4 (ADR-0440 amended 2026-11-17): an asset's table is one every
   reader reads, no one's or an owned `public table`, never one read by its
   reader alone, at the compiler (PW0371) and the host; a `public` or
   unowned table keeping a field private or sharing its rows is told by its
   own rule alone; and an owned table's write keeping an asset is upload
   work.

The review of the track (2026-11-02) found three of these unheld: an
owner check reading a row's first field, and a predicate asked after the
body, each survived every test; its findings' regressions hold them now.
Its second review found two more ways past a query's predicate, the ABI
blind to who answers one, and `Predicate::new` unheld by any test.

Run from the repository root: `just e14-row-ownership` records part 1 of
`PARTS`, `just e14-row-ownership-2` part 2 and `just e14-row-ownership-3`
part 3, each `--part i/3` (`mutation_parts.py`); with no part, every mutant
runs. Every source is restored in finally; the unmutated baseline must pass
before any mutant means anything, and each part runs it. Words given as
arguments run only the mutants whose description holds one of them, for a
quick look while working; the record is a whole part.
"""
import pathlib
import subprocess
import sys

import cargo_assertion_results
import mutation_parts
import mutation_source
import producer_process

ROOT = pathlib.Path(__file__).resolve().parent.parent
TABLES = ROOT / "compiler/pw-core/src/tables.rs"
BOUNDED = ROOT / "compiler/pw-core/src/bounded.rs"
GRAMMAR = ROOT / "compiler/pw-syntax/src/grammar.rs"
VALUES = ROOT / "compiler/pw-core/src/values.rs"
PREDICATES = ROOT / "compiler/pw-core/src/predicates.rs"
CHECK = ROOT / "compiler/pw-core/src/check.rs"
CONTRACT = ROOT / "compiler/pw-core/src/contract.rs"
OWNERS = ROOT / "runtime/pw-host/src/engine/table_owners.rs"
LINK = ROOT / "runtime/pw-host/src/engine/table_link.rs"
SELECTORS = ROOT / "runtime/pw-host/src/engine/table_selectors.rs"
HOST_TABLES = ROOT / "runtime/pw-host/src/tables.rs"
HOST = ROOT / "runtime/pw-host/src/lib.rs"
PROGRAM_PREDICATES = ROOT / "runtime/pw-host/src/engine/program_predicates.rs"
EFFECTS = ROOT / "compiler/pw-core/src/effects.rs"
MEMORY = ROOT / "runtime/pw-table-memory/src/lib.rs"
SERVER = ROOT / "spikes/own-renderer/server/src/main.rs"
IDENTITY = SERVER.with_name("identity.rs")

HOST_RELATIONS = ROOT / "runtime/pw-host/src/tables/relations.rs"
CORE_RELATIONS = ROOT / "compiler/pw-core/src/tables/relations.rs"

MUTANTS = [
    ('upload storage reads unbounded bytes after metadata validation', ROOT / 'spikes/own-renderer/server/src/blob/assets.rs',
     '    reader.take(cap).read_to_end(&mut bytes)?;', '    reader.take(cap.saturating_add(1_048_576)).read_to_end(&mut bytes)?;'),
    ('upload storage ignores namespace markers', ROOT / 'spikes/own-renderer/server/src/blob/assets.rs',
     '        exact_marker(&dir.join(".namespace"), &Self::namespace_marker(namespace))?;', '        let _ = Self::namespace_marker(namespace);'),
    ('upload storage reuses incomplete generation reservations', ROOT / 'spikes/own-renderer/server/src/blob/assets.rs',
     '        std::fs::create_dir(&dir)?;\n        let marker = serde_json::to_vec(descriptor)', '        std::fs::create_dir_all(&dir)?;\n        let marker = serde_json::to_vec(descriptor)'),
    ('upload storage forgets generation reservations after local collection', ROOT / 'spikes/own-renderer/server/src/blob/assets.rs',
     '        sync_dir(&dir)\n    }\n}\n#[cfg(test)]', '        std::fs::remove_dir_all(&dir)\n    }\n}\n#[cfg(test)]'),
    ('upload storage keeps collected local payloads', ROOT / 'spikes/own-renderer/server/src/blob/assets.rs',
     '        match std::fs::remove_file(dir.join(&descriptor.reference.key)) {', '        match File::open(dir.join(&descriptor.reference.key)).map(drop) {'),
    ('upload storage ignores canonical hashes', ROOT / 'spikes/own-renderer/server/src/blob/assets.rs',
     '        || BlobKey::of(bytes).hex() != descriptor.reference.key', '        || false && BlobKey::of(bytes).hex() != descriptor.reference.key'),
    ('upload storage ignores canonical byte counts', ROOT / 'spikes/own-renderer/server/src/blob/assets.rs',
     '    if bytes.len() as u64 != descriptor.bytes', '    if false && bytes.len() as u64 != descriptor.bytes'),
    ('upload storage ignores immutable descriptor markers', ROOT / 'spikes/own-renderer/server/src/blob/assets.rs',
     '        exact_marker(&dir.join(".descriptor"), &marker)?;', '        let _ = marker;'),
    ('upload storage forgets memory reservations after collection', ROOT / 'spikes/own-renderer/server/src/blob/assets.rs',
     '        generation.payload = None;', '        generation.payload = None;\n        state.spaces.get_mut(namespace).unwrap().remove(&descriptor.reference.generation);'),
    ('upload storage accepts unsafe reference path components', ROOT / 'spikes/own-renderer/server/src/blob/assets.rs',
     '    descriptor.reference.validate().map_err(invalid)?;', '    let _ = &descriptor.reference;'),
    ('upload storage shares a memory namespace with unrelated storage', ROOT / 'spikes/own-renderer/server/src/blob/assets.rs',
     '        let space = state\n            .spaces\n            .get_mut(namespace)\n            .ok_or_else(missing_namespace)?;', '        let _ = namespace;\n        let space = state.spaces.values_mut().next().ok_or_else(missing_namespace)?;'),
    ('upload rows prefix deletion omits removed references', ROOT / 'runtime/pw-table-memory/src/lib.rs',
     '            for key in keys {\n                if let Set::Done(prior) = data.set(table, &key, None)? {\n                    first(&key, prior);\n                }\n            }',
     '            for key in keys {\n                if let Set::Done(prior) = data.set(table, &key, None)? {\n                    let _ = prior;\n                }\n            }'),
    ('upload rows does not count proposal selection', ROOT / 'runtime/pw-table-memory/src/assets.rs',
     '        self.inner.asset_operations.fetch_add(1, Ordering::SeqCst);\n        registry', '        registry'),
    ('upload rows does not count prepared generations', ROOT / 'runtime/pw-table-memory/src/lib.rs',
     '                    .fetch_add(patch.plans().len() as u64, Ordering::SeqCst);', '                    .fetch_add(0, Ordering::SeqCst);'),
    ('upload rows does not count applied generations', ROOT / 'runtime/pw-table-memory/src/lib.rs',
     '                self.asset_operations\n                    .fetch_add(operations, Ordering::SeqCst);', '                self.asset_operations\n                    .fetch_add(operations.saturating_sub(operations), Ordering::SeqCst);'),
    ('upload rows enumerates cleanup jobs beyond its bound', ROOT / 'runtime/pw-table-memory/src/assets.rs',
     '            .take(limit)', '            .take(limit.saturating_add(1))'),
    ('upload rows omits original touched field uses', ROOT / 'runtime/pw-table-memory/src/assets.rs',
     '(before.as_ref(), 1, 0)', '(before.as_ref(), 0, 0)'),
    ('upload rows omits final touched field uses', ROOT / 'runtime/pw-table-memory/src/assets.rs',
     '(tables[*at].rows.get(key), 0, 1)', '(tables[*at].rows.get(key), 0, 0)'),
    ('upload rows skips prepared registry checks', ROOT / 'runtime/pw-table-memory/src/lib.rs',
     '            if let Some(manifest) = self.inner.host.uploads() {', '            if let Some(manifest) = self.inner.host.uploads().filter(|_| false) {'),
    ('upload rows publishes rows without their registry patch', ROOT / 'runtime/pw-table-memory/src/lib.rs',
     '                registry.apply(patch).map_err(|_| self.fail_locked())?;', '                let _ = (registry, patch);'),
    ('upload rows applies the registry when prepared rows roll back', ROOT / 'runtime/pw-table-memory/src/lib.rs',
     '        } else {\n            let rows: Vec<(usize, Key, Option<Row>)> = ended', '        } else {\n            if let Some(patch) = ended.asset_patch.take() { registry.apply(patch).map_err(|_| self.fail_locked())?; }\n            let rows: Vec<(usize, Key, Option<Row>)> = ended'),
    ('upload rows forgets first old reference on repeated writes', ROOT / 'runtime/pw-table-memory/src/lib.rs',
     '        touched.entry((at, key.clone())).or_insert(prior);', '        touched.insert((at, key.clone()), prior);'),
    ('upload registry accepts another registry instance', ROOT / 'runtime/pw-host/src/assets/memory.rs',
     '        if !Arc::ptr_eq(identity, &self.identity) {', '        if false && !Arc::ptr_eq(identity, &self.identity) {'),
    ('upload registry adopts another declarations live bytes', ROOT / 'runtime/pw-host/src/assets/registry.rs',
     'old.get(&usage.declaration).is_some_and(|n| *n > 0)', '!old.is_empty()'),
    ('upload registry serves another declarations live bytes', ROOT / 'runtime/pw-host/src/assets/registry.rs',
     'self.references.get(declaration).is_some_and(|n| *n > 0)', '{ let _ = declaration; !self.references.is_empty() }'),
    ('upload registry republishes a retired generation identity', ROOT / 'runtime/pw-host/src/assets/registry.rs',
     '        if retired {', '        if false && retired {'),
    ('upload registry leaves ignored zero reference generations live', ROOT / 'runtime/pw-host/src/assets/registry.rs',
     '    let live = !references.is_empty();', '    let live = !references.is_empty() || existing.is_none();'),
    ('upload registry settles untouched rows as publication use', ROOT / 'runtime/pw-host/src/assets/registry.rs',
     '    let used_publications = fresh.intersection(&final_uses).cloned().collect();', '    let used_publications = fresh.intersection(&references.keys().cloned().collect()).cloned().collect();'),
    ('upload registry skips unchanged row descriptor validation', ROOT / 'runtime/pw-host/src/assets/registry.rs',
     '        if usage.reference != descriptor.reference {', '        if usage.before != usage.after && usage.reference != descriptor.reference {'),
    ('upload registry accepts changed immutable byte counts', ROOT / 'runtime/pw-host/src/assets/registry.rs',
     '        if publication.descriptor != descriptor {', '        if publication.descriptor.reference != descriptor.reference {'),
    ('upload registry retires a net move at its transient zero', ROOT / 'runtime/pw-host/src/assets/registry.rs',
     '    let live = !references.is_empty();', '    let live = !references.is_empty() && !uses.iter().any(|u| u.before > 0 && u.after == 0);'),
    ('upload registry omits keeping fresh referenced bytes', ROOT / 'runtime/pw-host/src/assets/registry.rs',
     '        keep_new: existing.is_none() && live,', '        keep_new: false,'),
    ('upload registry omits last reference collection', ROOT / 'runtime/pw-host/src/assets/registry.rs',
     '        collect: existing.is_some_and(|g| g.state == GenerationState::Live) && !live,', '        collect: false,'),
    ('upload registry saturates contradictory original counts', ROOT / 'runtime/pw-host/src/assets/registry.rs',
     '            .checked_sub(before)', '            .checked_sub(before.min(committed))'),
    ('upload registry ignores declaration dimension policy', ROOT / 'runtime/pw-host/src/assets/registry.rs',
     '        declaration.validate_reference(&descriptor.reference)?;', '        let _ = &descriptor.reference;'),
    ('upload registry allows shared bytes across data sources', ROOT / 'runtime/pw-host/src/assets/registry.rs',
     '    if sources.len() > 1 {', '    if false && sources.len() > 1 {'),
    ('upload registry accepts a duplicate lease publication', ROOT / 'runtime/pw-host/src/assets/registry.rs',
     '        if !fresh.insert(publication.declaration.clone()) {', '        if !fresh.insert(publication.declaration.clone()) && false {'),
    ('upload registry accepts a stale registry patch', ROOT / 'runtime/pw-host/src/assets/memory.rs',
     '        if revision != self.revision {', '        if false && revision != self.revision {'),
    ('upload registry reuses a pending generation for different bytes', ROOT / 'runtime/pw-host/src/assets/memory.rs',
     '                || draft\n                    .candidates\n                    .values()\n                    .any(|d| &d.reference.generation == generation)', ''),
    ('upload registry forgets retired generation identities after collection', ROOT / 'runtime/pw-host/src/assets/memory.rs',
     '        self.collections.remove(generation);', '        self.collections.remove(generation);\n        self.generations.remove(generation);'),
    ('upload registry clears the new hash pointer when old collection finishes', ROOT / 'runtime/pw-host/src/assets/memory.rs',
     '        self.collections.remove(generation);', '        self.current.remove(&entry.descriptor.reference.key);\n        self.collections.remove(generation);'),
    ('upload registry accepts changed canonical descriptor on adoption', ROOT / 'runtime/pw-host/src/assets/memory.rs',
     '            if &same != selected {', '            if false && &same != selected {'),
    ('upload binding versioned namespaces evade admission', ROOT / 'runtime/pw-host/src/assets.rs',
     '        || interface.starts_with("pw:uploads@")', '        || false'),
    ('upload binding ordinary table roots ignore contract capabilities', ROOT / 'runtime/pw-host/src/tables.rs',
     '            if target.is_none()\n                && !contract', '            if false && target.is_none()\n                && !contract'),
    ('upload binding ordinary table roots ignore missing actual handles', ROOT / 'runtime/pw-host/src/tables.rs',
     '    let Some(first) = contract\n        .imports\n        .iter()\n        .find(|import| is_table_interface(&import.interface))\n        .map(|import| import.key())\n    else {\n        return Ok(BTreeMap::new());\n    };', '    let supplied = crate::linkable(contract, granted);\n    let Some(first) = supplied.iter().find(|key| is_table_import(key)) else {\n        return Ok(BTreeMap::new());\n    };'),
    # Re-anchored and renamed by L7's G4 (2026-11-17), which admits an owned
    # `public table`'s asset: it was "associates owned rows with public assets".
    ('upload binding associates a table read by its reader alone with an asset', ROOT / 'runtime/pw-host/src/tables.rs',
     '                if (table.owner.is_some() && !table.public)\n', '                if (table.owner.is_some() && false)\n'),
    ('upload binding skips whole argument checks', ROOT / 'runtime/pw-host/src/lib.rs',
     '                            upload_link::check_arguments(upload, &args)\n                                .map_err(wasmtime::Error::msg)?;', '                            let _ = (upload, &args);'),
    ('upload binding is bypassed for cached roots with no predicate', ROOT / 'spikes/own-renderer/server/src/main.rs',
     '        if export.authorization.is_empty() {\n            return prepared.admit_with_tables_as(\n                contract,\n                &granted,\n                manifest,\n                &caller,\n                &[&export.interface, &export.function],\n                args,\n            );\n        }', '        if export.authorization.is_empty() { return Ok(()); }'),
    ('upload binding skips authorization-only actual ABI', ROOT / 'runtime/pw-host/src/lib.rs',
     '                upload_link::check_import(&access, &ty)?;', '                let _ = (access, ty);'),
    ('upload binding is bypassed during authorization-only reuse', ROOT / 'runtime/pw-host/src/lib.rs',
     '            self.admit_with_tables_as(contract, granted, tables.manifest(), caller, export, args)?;', '            let _ = (granted, tables.manifest());'),
    ('upload binding is bypassed during stub instantiation', ROOT / 'runtime/pw-host/src/lib.rs',
     '        crate::assets::gate_links(contract, granted, None, false)?;\n', ''),
    ('upload binding accepts uppercase wire paths', ROOT / 'runtime/pw-host/src/assets.rs',
     'c.is_ascii_lowercase()', 'c.is_ascii_alphabetic()'),
    ('upload binding raises the whole body ceiling', ROOT / 'runtime/pw-host/src/assets.rs',
     '            || self.max_bytes > MOST_BYTES\n', ''),
    ('upload binding is bypassed at the engine', ROOT / 'runtime/pw-host/src/lib.rs',
     '        let upload_functions = crate::assets::gate_links(\n            contract,\n            granted,\n            tables.and_then(crate::tables::Manifest::uploads),\n            command,\n        )?;', '        let upload_functions = std::collections::BTreeMap::<String, crate::assets::Access>::new();'),
    ('upload binding ignores resource authority', ROOT / 'runtime/pw-host/src/assets.rs',
     '        for capability in required {', '        for capability in required.into_iter().take(1) {'),
    ('upload binding ignores actual grants', ROOT / 'runtime/pw-host/src/assets.rs',
     '                || granted.handle(&capability).is_none()', '                || false && granted.handle(&capability).is_none()'),
    ('upload binding ignores contract grants', ROOT / 'runtime/pw-host/src/assets.rs',
     '            if !contract\n                .required_capabilities', '            if false && !contract\n                .required_capabilities'),
    ('upload binding ignores invocation kind', ROOT / 'runtime/pw-host/src/assets.rs',
     '        if access.operation != Operation::Attached && !command {', '        if false && access.operation != Operation::Attached && !command {'),
    ('upload binding ignores emitted operation identity', ROOT / 'runtime/pw-host/src/assets.rs',
     '        if !required.contains(&import.capability) {', '        if false && !required.contains(&import.capability) {'),
    ('upload binding skips actual ABI', ROOT / 'runtime/pw-host/src/lib.rs',
     '                    upload_link::check_import(upload, &ty)?;', '                    let _ = (upload, ty);'),
    ('upload binding skips callback answer checks', ROOT / 'runtime/pw-host/src/lib.rs',
     '                            upload_link::check_answer(upload, &out)\n                                .map_err(wasmtime::Error::msg)?;', '                            let _ = (upload, &out);'),
    ('upload binding accepts wrong stored reference shape', ROOT / 'runtime/pw-host/src/tables.rs',
     '                if !crate::assets::reference_shape(&field.stored, declaration) {', '                if false && !crate::assets::reference_shape(&field.stored, declaration) {'),
    ('upload binding ignores host database source', ROOT / 'runtime/pw-host/src/tables.rs',
     '            sources.insert(table.source.clone());', '            if let Some(source) = &table.source { sources.insert(Some(source.clone())); }'),
    ('closed cases ignore actual WIT variant payloads', LINK,
     '                    .any(|(case, tag)| case.name != tag || case.ty.is_some())', '                    .any(|(case, tag)| case.name != tag)'),
    ('closed cases accept empty or punctuation-only names', ROOT / 'runtime/pw-host/src/tables.rs',
     '        if payloads != 0 || !name.chars().any(|c| c.is_ascii_alphanumeric()) {', '        if payloads != 0 {'),
    ('upload resource capability omitted', ROOT / 'compiler/pw-core/src/uploads/declared.rs',
     '        if let Some(resource) = resource {', '        if let Some(resource) = resource.filter(|_| false) {'),
    ('upload private visibility lost', ROOT / 'compiler/pw-core/src/uploads/declared.rs',
     '        decl.visibility = visibility.clone();', '        decl.visibility = visibility.clone().filter(|_| false);'),
    ('upload generated identity collision silent', ROOT / 'compiler/pw-core/src/uploads/declared.rs',
     '            !hir.generated_uploads.contains_key(&other) && crate::wit::ident(&decl.name) == identity', '            false && !hir.generated_uploads.contains_key(&other) && crate::wit::ident(&decl.name) == identity'),
    ('upload interface alias silent', ROOT / 'compiler/pw-core/src/uploads/declared.rs',
     '                && other.name != d.name', '                && false && other.name != d.name'),
    # L5a's review, finding L7: each refusal told by its own rule, where
    # PW5601's (an upload's clauses and limits) told them.
    ('upload interface collision told as a malformed upload', ROOT / 'compiler/pw-core/src/uploads/declared.rs',
     '                codes::UPLOAD_IDENTITY_TAKEN,\n                "upload_interface_collision",', '                codes::UPLOAD_MALFORMED,\n                "upload_interface_collision",'),
    ('upload generated identity collision told as a malformed upload', ROOT / 'compiler/pw-core/src/uploads/declared.rs',
     'diagnostic(codes::UPLOAD_IDENTITY_TAKEN,"upload_generated_collision",', 'diagnostic(codes::UPLOAD_MALFORMED,"upload_generated_collision",'),
    ('a table asset refusal told as a malformed table', ROOT / 'compiler/pw-core/src/tables.rs',
     '        codes::TABLE_ASSET_MALFORMED,\n        "table_asset_malformed",', '        codes::TABLE_MALFORMED,\n        "table_asset_malformed",'),
    ('upload claim without idempotency told as a malformed upload', ROOT / 'compiler/pw-core/src/uploads/declared.rs',
     '                codes::UPLOAD_CLAIM_NOT_IDEMPOTENT,\n                "upload_without_idempotency",', '                codes::UPLOAD_MALFORMED,\n                "upload_without_idempotency",'),
    # Charter §16.3's boundary of each refusal (the L5 corpus, 2026-11-17:
    # these named none): its note dropped.
    ('upload interface collision names no other upload', ROOT / 'compiler/pw-core/src/uploads/declared.rs',
     '                        && read(o).is_some()\n                    {', '                        && read(o).is_some()\n                        && false\n                    {'),
    ('upload generated identity collision names no declaration of the program', ROOT / 'compiler/pw-core/src/uploads/declared.rs',
     '                format!("`{}` is declared here, and emits `{identity}`", decl.name),\n            )];', '                format!("`{}` is declared here, and emits `{identity}`", decl.name),\n            )][..0].to_vec();'),
    ('upload claim without idempotency names no upload', ROOT / 'compiler/pw-core/src/uploads/declared.rs',
     '                format!("`{upload}` is the upload whose claim `{}` takes", d.name),\n            )];', '                format!("`{upload}` is the upload whose claim `{}` takes", d.name),\n            )][..0].to_vec();'),
    ('upload claim consuming command lacks receipt', ROOT / 'compiler/pw-core/src/uploads/declared.rs',
     'd.kind == DeclKind::Command && d.policy("idempotent_by").is_none()', 'd.kind == DeclKind::Command && false && d.policy("idempotent_by").is_none()'),
    ('asset source mismatch silent', ROOT / 'compiler/pw-core/src/tables/assets.rs',
     '        if source.is_none() || source != target_source {', '        if false && (source.is_none() || source != target_source) {'),
    # Re-anchored and renamed by L7's G4 (2026-11-17): it was "asset owned
    # table accepted", and an owned `public table` keeps one now.
    ('asset table read by its reader alone accepted', ROOT / 'compiler/pw-core/src/tables/assets.rs',
     '    if t.read_by_its_reader()\n        && let Some((first, others)) = t.assets.split_first()\n',
     '    if false\n        && let Some((first, others)) = t.assets.split_first()\n'),
    ('asset nominal declaration ignored', ROOT / 'compiler/pw-core/src/tables/assets.rs',
     '        if field.def_id() != reference || !field.args().is_empty() {', '        if false && (field.def_id() != reference || !field.args().is_empty()) {'),
    ('asset mandatory binding omitted', ROOT / 'compiler/pw-core/src/tables/assets.rs',
     '            if !t.assets.iter().any(|asset| asset.value.field == *field) {', '            if false && !t.assets.iter().any(|asset| asset.value.field == *field) {'),
    ('asset claim escape accepted', ROOT / 'compiler/pw-core/src/tables/assets.rs',
     '            contains_kind(hirs, sigs, ty, &mut BTreeSet::new(), GeneratedKind::Claim)', '            false && contains_kind(hirs, sigs, ty, &mut BTreeSet::new(), GeneratedKind::Claim)'),
    ('upload pure URI key and kind swapped', ROOT / 'compiler/pw-core/src/uploads/declared.rs',
     '            parts: vec![key, suffix],', '            parts: vec![suffix, key],'),
    ('upload imports owned by application', ROOT / 'compiler/pw-core/src/backend/mod.rs',
     '    let binding = match [PLATFORM_PACKAGE, TABLES_PACKAGE, UPLOADS_PACKAGE]', '    let binding = match [PLATFORM_PACKAGE, TABLES_PACKAGE]'),
    ('closed cases accept payloads', ROOT / 'runtime/pw-host/src/tables.rs',
     '        if payloads != 0 || !name.chars().any(|c| c.is_ascii_alphanumeric()) {', '        if false && payloads != 0 || !name.chars().any(|c| c.is_ascii_alphanumeric()) {'),
    ('closed cases accept normalized aliases', ROOT / 'runtime/pw-host/src/tables.rs',
     '        if !seen.insert(tag.clone()) {', '        if false && !seen.insert(tag.clone()) {'),
    ('closed cases accept an empty domain', ROOT / 'runtime/pw-host/src/tables.rs',
     '    (!tags.is_empty()).then_some(tags)', '    Some(tags)'),
    ('closed cases skip nested metadata', ROOT / 'runtime/pw-host/src/tables.rs',
     '        Stored::Record(fields) => fields.iter().all(|f| case_shapes(&f.stored)),', '        Stored::Record(_fields) => true,'),
    ('closed cases ignore actual variant ABI order', ROOT / 'runtime/pw-host/src/engine/table_link.rs',
     '                return Err("variant cases or payloads differ from tables.json".into());', '                return Ok(());'),
    ('closed cases accept unknown component tags', ROOT / 'runtime/pw-host/src/engine/table_link.rs',
     '            if crate::tables::case_tags(cases).is_some_and(|tags| tags.contains(tag)) =>', '            if crate::tables::case_tags(cases).is_some() =>'),
    ('closed cases compare no variant atoms', ROOT / 'runtime/pw-host/src/engine/table_link.rs',
     '        Val::Variant(tag, None) => Ok(Atom::Str(tag.clone())),\n', ''),
    ('closed cases decode no scalar variant selectors', ROOT / 'runtime/pw-host/src/engine/table_selectors.rs',
     '        Val::Variant(tag, None) => Ok(Value::from(tag.clone())),\n', ''),
    ('closed cases answer a string instead of a variant', ROOT / 'runtime/pw-host/src/engine/table_results.rs',
     '            Val::Variant(tag.clone(), None)', '            Val::String(tag.clone())'),
    ('closed cases store source spelling instead of wire tags', ROOT / 'runtime/pw-host/src/tables.rs',
     '        let tag = wit_name(name);', '        let tag = name.to_string();'),
    ('closed cases memory accepts unknown stored tags', ROOT / 'runtime/pw-table-memory/src/lib.rs',
     '            .is_some_and(|tag| case_tags(cases).is_some_and(|tags| tags.iter().any(|t| t == tag))),', '            .is_some_and(|_tag| case_tags(cases).is_some()),'),
    ('closed cases memory serves assets without a binding', ROOT / 'runtime/pw-table-memory/src/lib.rs',
     '        .any(|table| !table.schema.assets.is_empty())', '        .any(|table| false && !table.schema.assets.is_empty())'),
    ('relations contract dual grant requirement is omitted', HOST_TABLES,
     '                    if !contract\n                        .required_capabilities',
     '                    if false && !contract\n                        .required_capabilities'),
    ('relations actual secondary grant requirement is omitted', HOST_TABLES,
     '                        || granted.handle(&required).is_none()',
     '                        || false && granted.handle(&required).is_none()'),
    # An owned `public table` is read by anyone, by any key or index (L2),
    # its relations too (the L4 review of 2026-11-16).
    ("a public table's relation is refused through an index its owner does not lead", HOST_RELATIONS,
     "                    || source.public\n",
     ""),
    ('relations protected targets are admitted', HOST_RELATIONS,
     '        if (target.owner.is_some() && !target.public)\n            || !target.private.is_empty()\n            || !target.shares.is_empty()\n        {',
     '        if false\n        {'),
    # L7's G5 (2026-11-17): a window's target is one every reader reads, an
    # owned `public table` among them, never one read by its reader alone.
    ("a window's owned target read by its reader alone is admitted", HOST_RELATIONS,
     '        if (target.owner.is_some() && !target.public)\n',
     '        if (target.owner.is_some() && false)\n'),
    ("a window's owned public target is refused", HOST_RELATIONS,
     '        if (target.owner.is_some() && !target.public)\n',
     '        if target.owner.is_some()\n'),
    ("a window's owned target read by its reader alone compiles", CORE_RELATIONS,
     '        if target.read_by_its_reader() {\n',
     '        if false {\n'),
    ("a window's owned public target is refused at the compiler", CORE_RELATIONS,
     '        if target.read_by_its_reader() {\n',
     '        if target.owner.is_some() {\n'),
    # G5's review: a public target that keeps a field private, or shares its
    # rows, is refused by its own rule (PW0369, PW0370), never again as the
    # window's (ADR-0112's one defect, one diagnostic).
    ("a window's public target keeping a field private is refused twice", CORE_RELATIONS,
     '        if target.read_by_its_reader() {\n',
     '        if target.read_by_its_reader() || !target.private_fields().is_empty() {\n'),
    ("a window's public target sharing its rows is refused twice", CORE_RELATIONS,
     '        if target.read_by_its_reader() {\n',
     '        if target.read_by_its_reader() || !target.sharers().is_empty() {\n'),
    ('relations different sources are admitted as colocated', HOST_RELATIONS,
     'if source.source.as_ref().is_none_or(|s| s.trim().is_empty())\n            || source.source != target.source',
     'if false && (source.source.as_ref().is_none_or(|s| s.trim().is_empty())\n            || source.source != target.source)'),
    ('relations target order declaration is not required', HOST_RELATIONS,
     'if target.order.is_none() {',
     'if false && target.order.is_none() {'),
    ('relations match stored kinds and refinements need not agree', HOST_RELATIONS,
     'if from.stored != to.stored || !scalar(&from.stored) {',
     'if false && from.stored != to.stored || !scalar(&from.stored) {'),
    ('relations target nominal row annotation is ignored', CORE_RELATIONS,
     '.is_some_and(|(a, b)| a.same_as(b))',
     '.is_some_and(|(a, b)| { let _ = (a,b); true })'),
    ('relations target row visibility is ignored', CORE_RELATIONS,
     'if private_row {',
     'if false && private_row {'),
    ('relations identity transition uses the public target key as owner authority', OWNERS,
     'read.source_key.as_ref().unwrap_or(&read.key).first()',
     'read.key.first()'),
    ('relations missing empty groups are accepted', LINK,
     '    if seen != asked {\n        return Err("a relation set omits a requested group (empty groups are required)".into());',
     '    if false && seen != asked {\n        return Err("a relation set omits a requested group (empty groups are required)".into());'),
    ('relations reversed source groups are accepted', LINK,
     '        if last.as_ref().is_some_and(|last| *last >= selected) {\n            return Err("relation groups are in canonical source selector order".into());',
     '        if false && last.as_ref().is_some_and(|last| *last >= selected) {\n            return Err("relation groups are in canonical source selector order".into());'),
    ('ranges reader-only sets are refused', HOST_TABLES,
     'if (function.primitive == Primitive::CountMany\n',
     'if (matches!(function.primitive, Primitive::CountMany | Primitive::CountAfterMany)\n'),
    ('ranges result identities omit their mark', HOST_TABLES,
     '            columns.push(self.mark_column()?);',
     '            let _ = self.mark_column()?;'),
    ('ranges unused scalar import bypasses its order ABI', LINK,
     '        stored(&read.mark_column()?.stored, mark)?;',
     '        let _ = (read.mark_column()?, mark);'),
    ('ranges heterogeneous requests use another readers identity', OWNERS,
     'let mut fields = vec![(first.wit.clone(), Val::String(user.clone()))];',
     'let mut fields = vec![(first.wit.clone(), Val::String("u-carol".into()))];'),
    ('ranges reader and list formal names alias', TABLES,
     'let list_name = if crate::wit::ident(&by[0]) == "values" {',
     'let list_name = if false && crate::wit::ident(&by[0]) == "values" {'),
    ('ranges mark field aliases a stored field', TABLES,
     'while fields.contains(&crate::wit::ident(&name)) {',
     'while false && fields.contains(&crate::wit::ident(&name)) {'),
    ('ranges malformed set members silently disappear', SELECTORS,
     '.map(|value| key(&columns, value))\n                .collect::<Result<Vec<_>, _>>()?;',
     '.filter_map(|value| key(&columns, value).ok())\n                .collect::<Vec<_>>();'),
    ('ranges marks lose their actual order type and refinement', HOST_TABLES,
     'Ok(Column::new(&name, column.stored.clone()))',
     'Ok(Column::new(&name, Stored::Int { at_least: None, at_most: None }))'),
    ('ranges missing declared order is admitted', HOST_TABLES,
     'if self.order.is_none() {\n                    return Err(format!("range counts of {name} require a declared order"));',
     'if false && self.order.is_none() {\n                    return Err(format!("range counts of {name} require a declared order"));'),
    ('counts repair omits the zero entries', BOUNDED,
     '        let (entries, missing) = if primitive.counts() {',
     '        let (entries, missing) = if false && primitive.counts() {'),
    ('windows repair puts the reader in every selector key', BOUNDED,
     '        let held = by.get(list_at..)?;',
     '        let held = by.as_slice();'),
    ('windows varying bound offers the shared bound set as replacement', BOUNDED,
     'if primitive.window() && reached.param + 1 == self.decl_of(read).params.len() {',
     'if false && primitive.window() && reached.param + 1 == self.decl_of(read).params.len() {'),
    ('windows answer more rows than a selector allows', LINK,
     '            if *n > limit.max(0) as u64 {',
     '            if false && *n > limit.max(0) as u64 {'),
    ('windows last answers are checked as ascending', LINK,
     '            if read.primitive.descending() {',
     '            if false && read.primitive.descending() {'),
    ('windows set group order is reversed with rows', LINK,
     '                if read.many() && last_group.as_ref() != Some(&found) {',
     '                if false && read.many() && last_group.as_ref() != Some(&found) {'),
    ('windows ignore malformed selectors at zero', SELECTORS,
     '    let mut decoded = decode_selectors(read, selectors)?;',
     '    let mut decoded = decode_selectors(read, selectors).or_else(|error| if limit.is_some_and(|n| n <= 0) { Ok(vec![Value::Null]) } else { Err(error) })?;'),
    ('windows reader and list parameter names alias', TABLES,
     'if crate::wit::ident(&by[0]) == crate::wit::ident(list_name) {',
     'if false && crate::wit::ident(&by[0]) == crate::wit::ident(list_name) {'),
    ('windows owner and written row parameter names alias', TABLES,
     'if crate::wit::ident(o) == "row" {',
     'if false && crate::wit::ident(o) == "row" {'),
    ('windows bound parameter aliases a selector', TABLES,
     '.any(|(field, _)| crate::wit::ident(field) == crate::wit::ident(&name))',
     '.any(|(field, _)| false && crate::wit::ident(field) == crate::wit::ident(&name))'),
    ('counts scalar and set function names silently alias', TABLES,
     'o.name == p.name && o.primitive == p.primitive && o.by == p.by',
     'o.name == p.name'),
    ('counts manifest admits a set with no selector after its reader', HOST_TABLES,
     '&& function.by.len() <= 1',
     '&& false && function.by.len() <= 1'),
    ('counts generated record aliases are accepted', TABLES,
     '*first != &generated.what',
     'false && *first != &generated.what'),
    ('counts negative scalar answers are accepted', LINK,
     'Val::S64(n) if *n >= 0 => Ok(())',
     'Val::S64(n) if *n >= 0 || true => Ok(())'),
    ('counts missing result keys are accepted', LINK,
     '    if seen != asked {\n        return Err("a set count omits a requested selector (zero counts are required)".into());',
     '    if false && seen != asked {\n        return Err("a set count omits a requested selector (zero counts are required)".into());'),
    ('counts reversed selector order is accepted', LINK,
     '        if last.as_ref().is_some_and(|last| *last >= selected) {\n            return Err("set counts are in canonical selector order".into());',
     '        if false && last.as_ref().is_some_and(|last| *last >= selected) {\n            return Err("set counts are in canonical selector order".into());'),
    ('counts selector results are projected as stored shared rows', OWNERS,
     '    if read.primitive.counts() {\n        return Ok(out);\n    }',
     '    if false && read.primitive.counts() {\n        return Ok(out);\n    }'),
    ("identity transition authority escapes its lifecycle root", HOST,
     '        if identity != transition {\n',
     '        if identity != transition && false {\n'),
    ("identity transition may put the previous guests rows", OWNERS,
     '        let user = if previous && old_owner_access {\n',
     '        let user = if previous && (old_owner_access || true) {\n'),
    ("identity transition source uses its public presentation field", IDENTITY,
     '                previous_guest: self.previous_guest,\n',
     '                previous_guest: guest_user(self.guest),\n'),
    ("identity transition target uses its public presentation field", IDENTITY,
     '                session: self.target_session.clone(),\n',
     '                session: self.session.into(),\n'),
    ("identity transition scope is never retired", IDENTITY,
     '                IDENTITY_TRANSITIONS.with(|held| {\n                    held.borrow_mut().pop();\n                });\n',
     '                IDENTITY_TRANSITIONS.with(|held| {\n                    let _ = held.borrow().len();\n                });\n'),
    ("identity lifecycle skips its real target actor fence", SERVER,
     '            || (self.invoked_by_platform(component_id) && !lifecycle)\n',
     '            || self.invoked_by_platform(component_id)\n'),
    ("identity lifecycle receipt replay skips target authority", SERVER,
     '            let answer = self.command_answer(component, session, &[], Some("identity-joined"));\n',
     '            let answer = self.command_answer_bound(component, session, &[], Some("identity-joined"));\n'),
    ("identity lifecycle treats an authenticated admission as a guest", IDENTITY,
     '            && matches!(admitted, ReaderIdentity::Guest | ReaderIdentity::Anonymous);\n',
     '            && (matches!(admitted, ReaderIdentity::Guest | ReaderIdentity::Anonymous) || true);\n'),
    ("a local guest command ignores changed authority", IDENTITY,
     '        if self.is_local() && self.principals.cached_reader(&self.session) == self.reader {\n',
     '        if self.is_local() {\n'),
    ("anonymous guest rows lose their admitted caller", IDENTITY,
     '        .then(|| guest_user(session))\n',
     '        .then(|| None::<String>).flatten()\n'),
    ("anonymous row authority borrows the mutable cache", IDENTITY,
     '        matches!(\n            self.invocation_reader(session),\n            Some(ReaderIdentity::Anonymous)\n        )\n',
     '        matches!(self.bound_reader(session), ReaderIdentity::Anonymous)\n'),
    # 1. the compiler
    ("an owned read takes a plain id", TABLES,
     '    let handle = |f: &str| DeclaredType::new("capability.User", vec![ty(f).unwrap_or_else(unit)]);\n',
     "    let handle = |f: &str| ty(f).unwrap_or_else(unit);\n"),
    ("a sharer is answered the whole row", TABLES,
     "        (Reading::Sharer, Some(s)) => DeclaredType::new(s.name.clone(), Vec::new()),\n",
     "        (Reading::Sharer, Some(_)) => row_ty.clone(),\n"),
    ("an owned table gives all", TABLES,
     "    if let Some(b) = &t.bounded\n        && !t.read_by_its_reader()\n",
     "    if let Some(b) = &t.bounded\n        && (!t.read_by_its_reader() || true)\n"),
    ("tables.json names no reader", TABLES,
     "        Primitive::Insert | Primitive::Put => Some(owner.to_string()),\n        // A `public` table's reads are anyone's (ADR-0395's ruling 4).\n        _ if t.public && !primitive.writes() => None,\n        _ => by.first().cloned(),\n",
     "        Primitive::Insert | Primitive::Put => None.filter(|_: &String| owner.is_empty()),\n        // A `public` table's reads are anyone's (ADR-0395's ruling 4).\n        _ if t.public && !primitive.writes() => None,\n        _ => None.filter(|_: &String| by.is_empty()),\n"),
    ("PW0370 an owner may be no principal's id", TABLES,
     "            Some((_, Some(ty))) if !principal_id(sigs, ty) => Err(format!(\n",
     "            Some((_, Some(ty))) if false && !principal_id(sigs, ty) => Err(format!(\n"),
    ("PW0368 an owned key may lead with another", TABLES,
     "        && k.value.first().is_some_and(|f| f != owner)\n",
     "        && k.value.first().is_some_and(|f| f != owner && false)\n"),
    ("PW0368 an owned index may lead with no reader", TABLES,
     "        if index.fields.first().is_some_and(|f| !is_reader(f)) {\n",
     "        if index.fields.first().is_some_and(|f| !is_reader(f) && false) {\n"),
    ("PW0368 a unique index may hold no owner", TABLES,
     "        if index.unique && !index.fields.iter().any(|f| f == owner) {\n",
     "        if false && index.unique && !index.fields.iter().any(|f| f == owner) {\n"),
    ("PW0368 all of an owned table is not refused", TABLES,
     '    if member == "all"\n        && let Some(owner) = t.owner_field()\n',
     '    if member == "all"\n        && let Some(owner) = t.owner_field().filter(|_| false)\n'),
    ("PW0369 a private field may be the order of a shared table", TABLES,
     "        } else if !sharers.is_empty() && t.order.as_ref().is_some_and(|o| o.value == *name) {\n",
     "        } else if false && !sharers.is_empty() && t.order.as_ref().is_some_and(|o| o.value == *name) {\n"),
    ("PW0369 a private field may be the owner", TABLES,
     "        } else if name == owner {\n",
     "        } else if false && name == owner {\n"),
    ("private before a declaration's word heads a clause", GRAMMAR,
     "        if self.begins_a_declaration(1) || UI_NOUNS.contains(&next) {\n",
     "        if false && (self.begins_a_declaration(1) || UI_NOUNS.contains(&next)) {\n"),
    # The review's findings 1 and 2 (probes A and B).
    ("PW0368 an owned table may state a bound", TABLES,
     "    if let Some(b) = &t.bounded\n        && !t.public\n    {\n        out.push(read_refusal(\n",
     "    if let Some(b) = t.bounded.as_ref().filter(|_| false)\n        && !t.public\n    {\n        out.push(read_refusal(\n"),
    ("PW6924 an owned table refers to another's rows by any field", TABLES,
     "        (Some(owner), Some(_)) if field == owner => return None,\n",
     "        (Some(_), Some(_)) => return None,\n"),
    ("PW6924 a table no one owns refers into an owned one", TABLES,
     "        (None, None) => return None,\n        (Some(owner), Some(_)) if field == owner => return None,\n",
     "        (None, _) => return None,\n        (Some(owner), Some(_)) if field == owner => return None,\n"),
    ("PW6924 an owned table refers to one no one owns", TABLES,
     "        (None, None) => return None,\n        (Some(owner), Some(_)) if field == owner => return None,\n        (Some(owner), Some(by)) => (\n",
     "        (_, None) => return None,\n        (Some(owner), Some(_)) if field == owner => return None,\n        (Some(owner), Some(by)) => (\n"),
    # 2. the host
    ("a forged handle is believed", OWNERS,
     "        Some(Val::String(given)) if given == user => {}\n",
     "        Some(Val::String(given)) if given == user || true => {}\n"),
    ("a call no one makes reads owned rows", OWNERS,
     "    let Caller::User(user) = caller else {\n",
     "    let nobody = String::new();\n    let user = match caller { Caller::User(user) => user, _ => &nobody };\n    if false {\n"),
    ("an owned row may be written for another", OWNERS,
     "                Some((_, Val::String(owner))) if owner == user => Ok(vec![row.clone()]),\n",
     "                Some((_, Val::String(owner))) if owner == user || true => Ok(vec![row.clone()]),\n"),
    # The review's finding 6: every fixture put its owner first.
    ("the owner check reads a row's first field", OWNERS,
     "            let wit = crate::tables::wit_name(&handle.field);\n",
     "            let wit = fields.first().map(|(name, _)| name.clone()).unwrap_or_default();\n"),
    # The review's note 7a.
    ("a row not exactly its table's is passed", OWNERS,
     "            let fields = table_link::exact_row(&write.row, row).map_err(|why| {\n                format!(\"`{import}` was given a row that is not exactly its table's: {why}\")\n            })?;\n",
     "            let Ok(fields) = table_link::exact_row(&write.row, row) else {\n                return Ok(vec![row.clone()]);\n            };\n"),
    ("a set form's handle is not given back to its keys", OWNERS,
     '            let mut normalized = vec![Val::List(keys)];',
     '            let mut normalized = { let _ = keys; vec![args[1].clone()] };'),
    ("a sharer is answered the private fields", OWNERS,
     "    let Some(seen) = read.handle.as_ref().and_then(|h| h.seen.as_ref()) else {\n",
     "    let Some(seen) = read.handle.as_ref().and_then(|h| h.seen.as_ref()).filter(|_| false) else {\n"),
    ("the manifest holds no owners", HOST_TABLES,
     "            table.owned_whole()?;\n",
     "            let _ = table.owned_whole();\n"),
    ("the manifest holds no bound of an owned table", HOST_TABLES,
     "        if let Some(bound) = self.bounded {\n",
     "        if let Some(bound) = self.bounded.filter(|_| false) {\n"),
    ("the manifest lets an owned table refer by any field", HOST_TABLES,
     "                    (Some(owner), Some(_)) => field == owner,\n",
     "                    (Some(_), Some(_)) => true,\n"),
    ("the manifest lets a reference cross into or out of an owned table", HOST_TABLES,
     "                    (Some(owner), Some(_)) => field == owner,\n                    _ => false,\n",
     "                    (Some(owner), Some(_)) => field == owner,\n                    _ => true,\n"),
    ("an owned import is typed as an unowned one", LINK,
     "    if access.handle().is_some() {\n",
     "    if access.handle().is_some() && false {\n"),
    ("the engine admits no handle", HOST,
     "                            Some(function) => table_owners::admit(function, &caller, args)\n",
     "                            Some(function) => Ok::<Vec<Val>, String>({ let _ = (function, &caller); args })\n"),
    # 3. predicates
    ("a predicate's body is not held to its Bool", VALUES,
     "        || (decl.kind == DeclKind::Predicate && decl.body.is_some())\n",
     "        || (decl.kind == DeclKind::Predicate && decl.body.is_some() && false)\n"),
    ("PW6905 a predicate's body may write", PREDICATES,
     '                !matches!(family, "database.read" | "session.read")\n',
     '                !matches!(family, "database.read" | "session.read") && false\n'),
    ("a query may not require a predicate", CHECK,
     "    matches!(kind, DeclKind::Command | DeclKind::Query)\n}\n\n/// `release` alone",
     "    matches!(kind, DeclKind::Command)\n}\n\n/// `release` alone"),
    ("a requirement names no component", CONTRACT,
     "                requirement.component = asked_by(hirs, ws, unit, &requirement.predicate);\n",
     "                requirement.component = asked_by(hirs, ws, unit, &requirement.predicate).filter(|_| false);\n"),
    # The review's findings 4 and 7b (probes G and H), and a page's ask.
    ("PW6925 a requires that sees no body is the deployment's", PREDICATES,
     "                let Some((at, given, declared)) = bodied(hirs, ws, &predicate.name) else {\n",
     "                let Some((at, given, declared)) = bodied(hirs, ws, &predicate.name).filter(|_| false) else {\n"),
    ("PW6925 a page asks a predicate with a body", PREDICATES,
     "            if declared.body.is_none() {\n",
     "            if declared.body.is_none() || true {\n"),
    # ADR-0395's "Not claimed", repaired 2026-11-16: a page's `{#if P}` asks
    # the deployment, so P's body's reads are no effect of the page's.
    ("a page asking a predicate is charged its body's reads", EFFECTS,
     "                && self.asks_a_predicate(unit, &path)\n",
     "                && self.asks_a_predicate(unit, &path) && false\n"),
    ("a predicate with parameters is passed over as a page's ask", EFFECTS,
     "            .is_none_or(|sig| sig.params.is_empty());\n",
     "            .is_none_or(|_| true);\n"),
    ("PW6907 a query that requires a predicate is cached shared", PREDICATES,
     '                    Some(("shared", c)) => (\n',
     '                    Some(("shared", c)) if false => (\n'),
    # The second review's findings 1 to 4.
    ("PW6907 a query that requires a predicate is keyed without its reader", PREDICATES,
     "                    Some(_) => continue,\n                    None => (\n",
     "                    Some(_) | None => continue,\n                    #[allow(unreachable_patterns)]\n                    None => (\n"),
    ("PW6907 a materialization depends on a query that requires", PREDICATES,
     "                    let Some((def, query)) = guarded_query(hirs, ws, unit, &key.name) else {\n",
     "                    let Some((def, query)) = guarded_query(hirs, ws, unit, &key.name).filter(|_| false) else {\n"),
    ("PW6926 a query that requires is called or named anywhere", PREDICATES,
     "                (_, Expr::Name(_) | Expr::Field { .. }) => match body.declared_path(e) {\n",
     "                (_, Expr::Name(_) | Expr::Field { .. }) => match body.declared_path(e).filter(|_| false) {\n"),
    ("PW6926 a name a body binds is taken for the query", PREDICATES,
     "                (_, Expr::Name(_) | Expr::Field { .. }) => match body.declared_path(e) {\n",
     "                (_, Expr::Name(_) | Expr::Field { .. }) => match Some(crate::infer::path_of(body, e)) {\n"),
    ("PW6926 a query that requires is bound outside a page", PREDICATES,
     '                ) if keyword == "query" && !binds => match modifiers.first() {\n',
     '                ) if keyword == "query" && !binds && false => match modifiers.first() {\n'),
    ("PW6926 a page's binding is refused too", PREDICATES,
     "        let binds = matches!(\n            decl.kind,\n",
     "        let binds = false && matches!(\n            decl.kind,\n"),
    ("the ABI names no requirement's answerer", CONTRACT,
     "                if let Some(component) = &requirement.component {\n                    text.push('@');\n",
     "                if let Some(component) = requirement.component.as_ref().filter(|_| false) {\n                    text.push('@');\n"),
    # The engine asks the program's predicate (the review's findings 3, 5
    # and 6; probes E and L).
    ("the deployment is asked the program's predicate", PROGRAM_PREDICATES,
     "            Some(component) => match predicates.by_component.get(component) {\n",
     "            Some(_) => deployment(&requirement.predicate, &selected),\n            Some(component) => match predicates.by_component.get(component) {\n"),
    ("a program predicate missing from the call is the deployment's", PROGRAM_PREDICATES,
     "                None => Err(format!(\n                    \"its body, component `{component}`, is not among the program's predicates \\\n                     this call was given\"\n                )),\n",
     "                None => deployment(&requirement.predicate, &selected).or(Err(format!(\n                    \"its body, component `{component}`, is not among the program's predicates \\\n                     this call was given\"\n                ))),\n"),
    ("the deployment's path answers the program's predicate", HOST,
     "            let answer = match &requirement.component {\n                Some(component) => Err(format!(\n",
     "            let answer = match &requirement.component {\n                Some(_) => evaluate(&requirement.predicate, &selected),\n                Some(component) => Err(format!(\n"),
    ("a program predicate runs unbounded", PROGRAM_PREDICATES,
     "        budget,\n        &host,\n        Some(tables.manifest()),\n",
     "        &Limits::unbounded(),\n        &host,\n        Some(tables.manifest()),\n"),
    ("a predicate's fuel is not the export's", PROGRAM_PREDICATES,
     "    if budget.fuel.is_some() {\n        budget.fuel = Some(left);\n    }\n",
     "    let _ = left;\n"),
    ('a predicate is asked after the export runs', HOST,
     '            let left = self.authorize_with_tables_as(\n                contract, granted, limits, platform, tables, predicates, caller, export, args,\n                deployment,\n            )?;\n            let mut host = platform.clone();\n            host.extend(tables.functions(contract, granted)?);\n            run(\n                &self.engine,\n                &self.component,\n                contract,\n                granted,\n                &left,\n                &host,\n                Some(tables.manifest()),\n                caller,\n                export,\n                args,\n            )\n            .map_err(InvocationError::from)\n', '            let mut host = platform.clone();\n            host.extend(tables.functions(contract, granted)?);\n            let ran = run(\n                &self.engine,\n                &self.component,\n                contract,\n                granted,\n                limits,\n                &host,\n                Some(tables.manifest()),\n                caller,\n                export,\n                args,\n            )\n            .map_err(InvocationError::from);\n            let left = self.authorize_with_tables_as(\n                contract, granted, limits, platform, tables, predicates, caller, export, args,\n                deployment,\n            )?;\n            ran\n'),
    ("a table's function among the platform's is linked", HOST,
     "                .find(|key| crate::tables::is_table_import(key))\n            {\n                return Err(format!(\n",
     "                .find(|key| crate::tables::is_table_import(key) && false)\n            {\n                return Err(format!(\n"),
    ("a predicate's reads leave its command's transaction", MEMORY,
     "                    .command_read(id, &bound, args)\n                    .map_err(|error| format!(\"`{bound}`: {error:?}\"))\n            });\n            out.insert(import, table_read_host::host_fn(read, data));\n",
     "                    .read_published(&bound, args)\n                    .map_err(|error| format!(\"`{bound}`: {error:?}\"))\n            });\n            let _ = id;\n            out.insert(import, table_read_host::host_fn(read, data));\n"),
    ("a predicate's reads are given to a command", MEMORY,
     '        [only] if only.kind == "predicate" => Ok(()),\n',
     '        [only] if only.kind == "predicate" || true => Ok(()),\n'),
    # `Predicate::new`, the engine's hold on a program predicate's contract
    # (the second review's note 4).
    ("a program predicate's contract may hold several exports", PROGRAM_PREDICATES,
     "        let [export] = contract.exports.as_slice() else {\n",
     "        let Some(export) = contract.exports.first() else {\n"),
    ("a program predicate's contract may be another export's", PROGRAM_PREDICATES,
     '        if export.kind != "predicate" {\n',
     '        if false && export.kind != "predicate" {\n'),
    ("a program predicate may require one itself", PROGRAM_PREDICATES,
     "        if !place.authorization.is_empty() {\n",
     "        if false && !place.authorization.is_empty() {\n"),
    # ADR-0384's "a concurrent change between predicate and body": what the
    # memory adapter proves is its one open command.
    ("a second command begins while one is open", MEMORY,
     "        while working.open.is_some() {\n            working = working.wait()?;\n        }\n",
     "        let _ = working.open.is_some();\n"),
    ("a query snapshot's body reads the published state", MEMORY,
     "        .read_host_fns_at(self, contract, granted)\n",
     "        .read_host_fns(contract, granted)\n"),
    ("a query snapshot's predicate reads the published state", MEMORY,
     "        one_predicate(contract).map_err(|error| format!(\"{error:?}\"))?;\n        self.functions(contract, granted)\n",
     "        one_predicate(contract).map_err(|error| format!(\"{error:?}\"))?;\n        MemoryTables { inner: Arc::clone(&self.inner) }.read_host_fns(contract, granted).map_err(|error| format!(\"{error:?}\"))\n"),
    ('a denied compiled predicate loses its typed refusal', PROGRAM_PREDICATES,
     '                refused: denied.then(|| name.to_string()),\n',
     '                refused: None.filter(|_| denied),\n'),
    ('an evaluation error becomes an explicit refusal', PROGRAM_PREDICATES,
     '        let denied = answer == Ok(false);\n',
     '        let denied = true;\n'),
    ('the server runs a reader as nobody', SERVER,
     '            Some(principal) => pw_host::tables::Caller::User(principal.user),\n',
     '            Some(principal) => { let _ = principal; pw_host::tables::Caller::Nobody },\n'),
    ('the server loses a compiled predicate refusal', SERVER,
     '        if let Some(predicate) = error.refused() {\n',
     '        if let Some(predicate) = None::<&str> {\n'),
    ('the server gives a predicate its command write callbacks', SERVER,
     '        self.0.table_predicate_reads(contract, granted)\n',
     '        self.0.table_ops(contract, granted)\n'),
    ('a standalone table query is given no snapshot', SERVER,
     '        let standalone = if render.is_none() && self.data.tables().is_some() {\n',
     '        let standalone = if false && render.is_none() && self.data.tables().is_some() {\n'),
    ('a qualified compiled predicate loses its declared name', PROGRAM_PREDICATES,
     '                .map(|predicate| predicate.contract.exports[0].name.as_str())\n',
     '                .map(|_| requirement.predicate.as_str())\n'),
    ('a reused guarded value bypasses its current predicate', SERVER,
     '                    if reused {\n',
     '                    if false && reused {\n'),
    ('a joined guarded flight bypasses its current predicate', SERVER,
     '            let reused = !matches!(&fetched, pw_resource::Fetched::Fresh(_));\n',
     '            let reused = matches!(&fetched, pw_resource::Fetched::FromCache(_));\n'),
    ('a query denial contaminates its refreshing command', SERVER,
     '                    |predicate, bound| self.identity.holds(predicate, bound, session, host),\n                )\n                .map(|_| ())\n',
     '                    |predicate, bound| self.identity.holds(predicate, bound, session, host),\n                )\n                .map(|_| ())\n                .map_err(|error| { if let Some(predicate) = error.refused() { identity::record_refusal(predicate); } error })\n'),
    ('a typed query denial is flattened before its page', SERVER,
     '            Some(predicate) => Self::Refused(predicate.to_string()),\n',
     '            Some(_) => Self::Failed(error.to_string()),\n'),
    ('a refused query loses its authored words', SERVER,
     '                    let says = server\n                        .words\n                        .get(&predicate)\n                        .map(String::as_str)\n                        ',
     '                    let says = None::<&str>\n                        '),
    ('a failed joined query loses its typed denial', SERVER,
     "                    // Ask this invocation's requirements for its own typed refusal.\n                    self.authorize_reused_answer(resource, session, args)?;\n",
     ''),
    # 4. L2 (ADR-0395): who may write a table (ruling 5, PW6920), and the
    # public form of an owned table (ruling 4).
    ("PW6920 a reader's command writes no table", TABLES,
     "            if decl.kind != DeclKind::Command {\n                continue;\n            }\n"
     "            let signs_in =",
     "            if decl.kind != DeclKind::Command || true {\n                continue;\n            }\n"
     "            let signs_in ="),
    ("PW6920 a write a reader's schedule makes is no reader's", TABLES,
     "    let mut out: Vec<(DefId, Span, OnBehalf)> = scheduled_by(hirs, ws, unit, decl)\n        .into_iter()\n",
     "    let mut out: Vec<(DefId, Span, OnBehalf)> = scheduled_by(hirs, ws, unit, decl)\n        .into_iter()\n        .filter(|_| false)\n"),
    ("PW6920 a table a reader writes may say nothing", TABLES,
     "        let Some(writers) = writes.get(&t.name).filter(|w| !w.is_empty()) else {\n",
     "        let Some(writers) = writes.get(&t.name).filter(|w| w.is_empty()) else {\n"),
    ("PW6920 an owned table may be written by anyone too", TABLES,
     "        if let (Some(owned), Some(written)) = (&t.owner, &t.written) {\n",
     "        if let (Some(owned), Some(written)) = (&t.owner, t.written.as_ref().filter(|_| false)) {\n"),
    ("PW6920 is never asked", CHECK,
     "            out.extend(crate::tables::who_may_write(hirs, i, &reader_writes));\n",
     "            let _ = &reader_writes;\n"),
    # ADR-0462: a table any reader writes whose rows name a user says who may
    # read it (PW6927).
    ("PW6927 is never asked", TABLES,
     "        if out.is_empty() {\n            out.extend(who_may_read(sigs, t, fields));\n",
     "        if out.is_empty() && false {\n            out.extend(who_may_read(sigs, t, fields));\n"),
    ("PW6927 is told beside the owner's other refusals", TABLES,
     "        if out.is_empty() {\n            out.extend(who_may_read(sigs, t, fields));\n",
     "        if out.is_empty() || true {\n            out.extend(who_may_read(sigs, t, fields));\n"),
    ("PW6927 a public table is asked too", TABLES,
     "    let written = t.written.as_ref().filter(|_| !t.public)?;\n",
     "    let written = t.written.as_ref()?;\n"),
    ("PW6927 is told beside PW6901 of the same handle", TABLES,
     "            (handle.is_none() && names_a_user(sigs, ty, &mut BTreeSet::new()))\n",
     "            ((handle.is_none() || true) && names_a_user(sigs, ty, &mut BTreeSet::new()))\n"),
    ("PW6927 is told of the first field that names a user, not the owner's", TABLES,
     "        .find(|(_, one_user)| *one_user)\n",
     "        .find(|_| true)\n"),
    ("PW6927 leaves a bound in the owned table it says to write", TABLES,
     '        Some(_) => " and its `bounded` left out",\n',
     '        Some(_) => "",\n'),
    ("PW6927 does not say that either of two users may be the owner", TABLES,
     "    let other = named.iter().find(|(f, one_user)| *one_user && *f != field);\n",
     "    let other = named.iter().find(|(f, one_user)| *one_user && *f != field && false);\n"),
    ("PW6927 does not say how several users read one thing", TABLES,
     "    let several = match named.iter().any(|(_, one_user)| !one_user) {\n",
     "    let several = match named.iter().any(|(_, one_user)| !one_user && false) {\n"),
    ("PW6927 sends a row that is two users' to a public table", TABLES,
     "`public table {}`, if its rows are not private to the users they name: a \\\n",
     "`public table {}`, if no row is one user's alone: a \\\n"),
    ("PW6927 says that every reader is shown every row", TABLES,
     "             show any of its rows to any reader\",\n",
     "             shows every row to every reader\",\n"),
    ("PW6927 reads a row's own fields alone", TABLES,
     "                .any(|part| names_a_user(sigs, part, seen))\n",
     "                .any(|part| false && names_a_user(sigs, part, seen))\n"),
    ("PW6927 reads no type's arguments", TABLES,
     "    if principal_id(sigs, ty) || ty.args().iter().any(|a| names_a_user(sigs, a, seen)) {\n",
     "    if principal_id(sigs, ty) || ty.args().iter().any(|a| false && names_a_user(sigs, a, seen)) {\n"),
    ("PW6927 asks where no user is named", TABLES,
     "    if principal_id(sigs, ty) || ty.args().iter().any(|a| names_a_user(sigs, a, seen)) {\n",
     "    if true || principal_id(sigs, ty) || ty.args().iter().any(|a| names_a_user(sigs, a, seen)) {\n"),
    ("PW6927 asks a table that says nothing of its writers", TABLES,
     "    let written = t.written.as_ref().filter(|_| !t.public)?;\n",
     "    let said = Clause { value: (), span: t.span.clone() };\n    let written = Some(t.written.as_ref().unwrap_or(&said)).filter(|_| !t.public)?;\n"),
    ("written by reads any word", TABLES,
     '        Some("anyone") => Ok(()),\n',
     "        Some(_) => Ok(()),\n"),
    ("written is no clause of a table", GRAMMAR,
     '    "written",\n    // Track `device-store` (ADR-0366): the version of a value the device\n',
     "    // Track `device-store` (ADR-0366): the version of a value the device\n"),
    ("written heads a clause only where a name follows", GRAMMAR,
     '                "private" => self.private_heads_a_clause(),\n                "layout"',
     '                "private" => self.private_heads_a_clause(),\n'
     '                "written" => self.nth_is(1, Kind::Ident),\n                "layout"'),
    ("a public table's reads take a handle", TABLES,
     "    if t.public {\n        return Reading::Plain;\n    }\n",
     "    if t.public && false {\n        return Reading::Plain;\n    }\n"),
    ("a public table gives no all", TABLES,
     "    if let Some(b) = &t.bounded\n        && !t.read_by_its_reader()\n",
     "    if let Some(b) = &t.bounded\n        && t.owner.is_none()\n"),
    ("an owned table's deletes take a plain id", TABLES,
     "        Some(owner) if by.first().is_some_and(|f| f == owner) => Reading::Owner,\n",
     "        Some(owner) if by.first().is_some_and(|f| f == owner) => Reading::Plain,\n"),
    ("tables.json gives a public table's read a handle", TABLES,
     "        _ if t.public && !primitive.writes() => None,\n",
     "        _ if t.public && !primitive.writes() && false => None,\n"),
    ("a public table's index is held to a reader", TABLES,
     "    for i in t.indexes.iter().filter(|_| !t.public) {\n",
     "    for i in t.indexes.iter() {\n"),
    ("a public table's bound is refused", TABLES,
     "    if let Some(b) = &t.bounded\n        && !t.public\n    {\n",
     "    if let Some(b) = &t.bounded\n        && (!t.public || true)\n    {\n"),
    ("a public table may share its rows", TABLES,
     "    if t.public {\n        if let Some(s) = &t.shares {\n",
     "    if t.public {\n        if let Some(s) = t.shares.as_ref().filter(|_| false) {\n"),
    ("a public table may keep a field private", TABLES,
     "        if let Some(p) = &t.private {\n            out.push(unseen(\n                format!(\n                    \"`public table {}` keeps",
     "        if let Some(p) = t.private.as_ref().filter(|_| false) {\n            out.push(unseen(\n                format!(\n                    \"`public table {}` keeps"),
    ("a private table is read as a table", TABLES,
     "    if let Some(word) = &t.word {\n",
     "    if let Some(word) = t.word.as_ref().filter(|_| false) {\n"),
    ("PW6924 a public table refers as an owned one", TABLES,
     "        t.owner_field().filter(|_| !t.public)\n",
     "        t.owner_field()\n"),
    ("the host gives a public table's read a handle", HOST_TABLES,
     "                false => function.reader.is_some(),\n",
     "                false => false,\n"),
    ("the host lets a public table's write go without its owner's handle", HOST_TABLES,
     "                true => given.is_none() || function.reader.as_ref() != given,\n",
     "                true => false,\n"),
    ("the host reads a public table as one read by its reader", HOST_TABLES,
     "        if self.public {\n            return self.public_whole(owner);\n        }\n",
     "        if self.public && false {\n            return self.public_whole(owner);\n        }\n"),
    ("the host lets a public table share its rows", HOST_TABLES,
     "        if !self.shares.is_empty() || !self.private.is_empty() {\n            return refused(\n                \"is public,",
     "        if false {\n            return refused(\n                \"is public,"),
    ("the host's references read a public table as an owned one", HOST_TABLES,
     "                    t.owner.as_ref().filter(|_| !t.public)\n",
     "                    t.owner.as_ref()\n"),
    # L7's G10 (ADR-0440 amended 2026-11-17): what a command works on, by its
    # artifact's imports, and memory's refusals of a command begun for its
    # tables alone, alike PostgreSQL's (d3's uploads' part holds those).
    ("a claim is not upload work", HOST_TABLES,
     '                return !key.ends_with("#attached");',
     '                return false;'),
    ("an attached read is upload work", HOST_TABLES,
     '                return !key.ends_with("#attached");',
     '                return true;'),
    ("a write of a table keeping an asset is not upload work", HOST_TABLES,
     '                .any(|function| function.import == key && function.primitive.writes())',
     '                .any(|function| function.import == key && false)'),
    ("an asset table's read is upload work", HOST_TABLES,
     '                .any(|function| function.import == key && function.primitive.writes())',
     '                .any(|function| function.import == key)'),
    ("a write of any table is upload work", HOST_TABLES,
     '                .filter(|table| !table.assets.is_empty())\n                .flat_map(|table| &table.functions)',
     '                .flat_map(|table| &table.functions)'),
    ("a program bound to no upload works on uploads", HOST_TABLES,
     '        if self.uploads.is_none() {\n            return Work::Tables;\n        }\n        let uploads = imports',
     '        let uploads = imports'),
    ("memory writes a table keeping an asset from a command begun for its tables alone", MEMORY,
     '        if open.work == Work::Tables\n            && let Ok((at, _)) = self.shape.function(import)',
     '        if false\n            && open.work == Work::Tables\n            && let Ok((at, _)) = self.shape.function(import)'),
    ("memory publishes from a command begun for its tables alone", ROOT / "runtime/pw-table-memory/src/assets.rs",
     '        if open.work == crate::Work::Tables {',
     '        if false && open.work == crate::Work::Tables {'),
    # L7's G4 (ADR-0440 amended 2026-11-17): an asset's table is one every
    # reader reads, an owned `public table` among them, never one read by
    # its reader alone; a `public` or unowned table's own defect (a private
    # field, a sharer) is refused by its own rule alone (PW0369, PW0370);
    # and an owned table's write keeping an asset is upload work, as any.
    # The two that admit a table read by its reader alone are the old ones,
    # re-anchored, above.
    ("an asset's owned public table is refused at the compiler", ROOT / 'compiler/pw-core/src/tables/assets.rs',
     '    if t.read_by_its_reader()\n        && let Some((first, others)) = t.assets.split_first()\n',
     '    if t.owner.is_some()\n        && let Some((first, others)) = t.assets.split_first()\n'),
    ("an asset's public table keeping a field private is refused twice", ROOT / 'compiler/pw-core/src/tables/assets.rs',
     '    if t.read_by_its_reader()\n        && let Some((first, others)) = t.assets.split_first()\n',
     '    if (t.read_by_its_reader() || !t.private_fields().is_empty())\n        && let Some((first, others)) = t.assets.split_first()\n'),
    ("an asset's public table sharing its rows is refused twice", ROOT / 'compiler/pw-core/src/tables/assets.rs',
     '    if t.read_by_its_reader()\n        && let Some((first, others)) = t.assets.split_first()\n',
     '    if (t.read_by_its_reader() || !t.sharers().is_empty())\n        && let Some((first, others)) = t.assets.split_first()\n'),
    # G4's review, L2 (2026-11-17): the table's defect is told once, at its
    # first asset, each other asset related to it.
    ("a table read by its reader alone relates none of its other assets", ROOT / 'compiler/pw-core/src/tables/assets.rs',
     '        let kept_too = others\n            .iter()\n',
     '        let kept_too = others\n            .iter()\n            .take(0)\n'),
    ("an asset's owned public table is refused at the host", HOST_TABLES,
     '                if (table.owner.is_some() && !table.public)\n',
     '                if table.owner.is_some()\n'),
    ("a write of an owned table keeping an asset is not upload work", HOST_TABLES,
     '                .filter(|table| !table.assets.is_empty())\n                .flat_map(|table| &table.functions)',
     '                .filter(|table| !table.assets.is_empty() && table.owner.is_none())\n                .flat_map(|table| &table.functions)'),
]

# Each Cargo test binary separately: names can repeat between binaries, and
# the shared native assertion validator expects one complete inventory.
# **Three recipes, each a part** (ADR-0359, amended 2026-11-17): whole, the
# script took 11,009 s in L5's repairs' verify (43978661391), a shard by
# itself and the longest recipe of every full verify, about 45 s a mutant over
# the 27 commands below. Three even ranges of `MUTANTS`, half open, each run
# after a baseline of its own; `evidence_counts.py` holds the three to every
# mutant once. A run with no part runs every mutant.
PARTS = mutation_parts.even(len(MUTANTS), 3)

TESTS = [
    # The grammar's own tests, its `should panic` test left out by the
    # filter: the strict producer reads each test's line as `test NAME ...
    # ok`, which a `should panic` test's is not (`cargo_assertion_results`).
    ["cargo", "test", "--quiet", "--locked", "-p", "pw-syntax", "--lib", "grammar::tests::"],
    ["cargo", "test", "--quiet", "--locked", "-p", "pw-dev-server", "--bin", "pw-dev-server", "blob::"],
    ["cargo", "test", "--quiet", "--locked", "-p", "pw-host", "--test", "asset_registry"],
    ["cargo", "test", "--quiet", "--locked", "-p", "pw-table-memory", "--test", "asset_rows"],
    ["cargo", "test", "--quiet", "--locked", "-p", "pw-host", "--test", "assets"],
    ["cargo", "test", "--quiet", "--locked", "-p", "pw-table-memory", "--test", "compiled_cases"],
    ["cargo", "test", "--quiet", "--locked", "-p", "pw-core", "--test", "table_assets"],
    ["cargo", "test", "--quiet", "--locked", "-p", "pw-table-memory", "--test", "compiled_assets"],
    ["cargo", "test", "--quiet", "--locked", "-p", "pw-core", "--test", "table_relations"],
    ["cargo", "test", "--quiet", "--locked", "-p", "pw-table-memory", "--test", "compiled_relations"],
    ["cargo", "test", "--quiet", "--locked", "-p", "pw-core", "--test", "table_ranges"],
    ["cargo", "test", "--quiet", "--locked", "-p", "pw-table-memory", "--test", "compiled_ranges"],
    ["cargo", "test", "--quiet", "--locked", "-p", "pw-core", "--test", "table_windows"],
    ["cargo", "test", "--quiet", "--locked", "-p", "pw-table-memory", "--test", "compiled_windows"],
    ["cargo", "test", "--quiet", "--locked", "-p", "pw-core", "--test", "tables"],
    ["cargo", "test", "--quiet", "--locked", "-p", "pw-core", "--test", "table_counts"],
    ["cargo", "test", "--quiet", "--locked", "-p", "pw-table-memory", "--test", "compiled_counts"],
    ["cargo", "test", "--quiet", "--locked", "-p", "pw-dev-server", "--bin", "pw-dev-server", "identity::transition_tests::"],
    ["cargo", "test", "--quiet", "--locked", "-p", "pw-core", "--test", "invoked_by"],
    ["cargo", "test", "--quiet", "--locked", "-p", "pw-dev-server", "--bin", "pw-dev-server", "tests::protected_migration::"],
    # The owned Clock's witness, kept in `tests::owned_clock` alone since its
    # copy in `tests::protected_migration` went (NEXT after L3, item 4).
    ["cargo", "test", "--quiet", "--locked", "-p", "pw-dev-server", "--bin", "pw-dev-server", "tests::owned_clock::"],
    ["cargo", "test", "--quiet", "--locked", "-p", "pw-dev-server", "--bin", "pw-dev-server", "required_queries"],
    ["cargo", "test", "--quiet", "--locked", "-p", "pw-core", "--test", "table_owners"],
    ["cargo", "test", "--quiet", "--locked", "-p", "pw-core", "--test", "predicate_bodies"],
    ["cargo", "test", "--quiet", "--locked", "-p", "pw-host", "--features", "engine", "--lib"],
    ["cargo", "test", "--quiet", "--locked", "-p", "pw-table-memory", "--test", "compiled_owners"],
    ["cargo", "test", "--quiet", "--locked", "-p", "pw-table-memory", "--test", "compiled_predicates"],
]

SOURCES = [
    ROOT / "spikes/own-renderer/server/src/blob/assets.rs",
    ROOT / "spikes/own-renderer/server/src/blob.rs",
    ROOT / "runtime/pw-host/tests/asset_registry.rs",
    ROOT / "runtime/pw-table-memory/tests/asset_rows.rs",
    ROOT / "runtime/pw-host/tests/assets.rs",
    ROOT / "runtime/pw-table-memory/tests/compiled_cases.rs",
    ROOT / "runtime/pw-table-memory/tests/support/cases.rs",
    ROOT / "compiler/pw-core/tests/table_assets.rs",
    ROOT / "runtime/pw-table-memory/tests/compiled_assets.rs",
    ROOT / "runtime/pw-table-memory/tests/support/assets.rs",
    ROOT / "compiler/pw-core/tests/table_relations.rs",
    ROOT / "runtime/pw-table-memory/tests/compiled_relations.rs",
    ROOT / "runtime/pw-table-memory/tests/support/relations.rs",
    ROOT / "compiler/pw-core/tests/table_ranges.rs",
    ROOT / "runtime/pw-table-memory/tests/compiled_ranges.rs",
    ROOT / "runtime/pw-table-memory/tests/support/ranges.rs",
    ROOT / "compiler/pw-core/tests/table_windows.rs",
    ROOT / "runtime/pw-table-memory/tests/compiled_windows.rs",
    ROOT / "runtime/pw-table-memory/tests/support/windows.rs",
    ROOT / "compiler/pw-core/tests/tables.rs",
    ROOT / "compiler/pw-core/tests/table_counts.rs",
    ROOT / "runtime/pw-table-memory/tests/compiled_counts.rs",
    ROOT / "runtime/pw-table-memory/tests/support/counts.rs",
    SERVER,
    IDENTITY,
    ROOT / "compiler/pw-core/tests/invoked_by.rs",
    ROOT / "spikes/own-renderer/server/src/tests/protected_migration.rs",
    ROOT / "spikes/own-renderer/server/src/tests/owned_clock.rs",
    ROOT / "spikes/own-renderer/server/src/tests/required_queries.rs",
    ROOT / "spikes/own-renderer/server/src/tests/tables.rs",
    ROOT / "compiler/pw-core/tests/table_owners.rs",
    ROOT / "compiler/pw-core/tests/predicate_bodies.rs",
    *sorted((ROOT / "compiler/pw-syntax/src").glob("*.rs")),
    *sorted((ROOT / "runtime/pw-host/src").rglob("*.rs")),
    ROOT / "runtime/pw-table-memory/tests/compiled_owners.rs",
    ROOT / "runtime/pw-table-memory/tests/compiled_predicates.rs",
    ROOT / "runtime/pw-table-memory/tests/support/owned.rs",
    ROOT / "runtime/pw-table-memory/tests/support/assert_result.rs",
]
INVENTORY = {}


def run_tests():
    passed, failed = 0, 0
    for cmd in TESTS:
        full = [*cmd, "--", "--format=pretty"]
        try:
            child = producer_process.run(full, cwd=ROOT, timeout=900)
        except subprocess.TimeoutExpired:
            return False, passed, failed
        key = tuple(cmd)
        result = cargo_assertion_results.validate(child.returncode, child.stdout,
            root=ROOT, sources=SOURCES, expected=INVENTORY.get(key))
        if not result.valid:
            print(child.stdout[-4000:], flush=True)
            return False, passed, failed
        INVENTORY.setdefault(key, cargo_assertion_results.names(child.stdout))
        passed += result.passed
        failed += result.failed
    return True, passed, failed


def main():
    import mutation_baseline  # keeps every command and reports a red baseline
    chosen, which = mutation_parts.chosen(sys.argv[1:], MUTANTS, PARTS, "row_ownership_mutations.py")
    if which:
        print(which, flush=True)
    built, passed, failed = run_tests()
    print(f"baseline: {passed} passed, {failed} failed", flush=True)
    if not built or failed or not passed:
        print("FAIL: the unmutated baseline is not green; no mutant can mean anything")
        mutation_baseline.explain()
        return 1
    survivors = 0
    for what, path, anchor, replacement in chosen:
        original = path.read_text()
        if original.count(anchor) != 1:
            print(f"{what}: ANCHOR NOT FOUND EXACTLY ONCE in {path.name}", flush=True)
            survivors += 1
            continue
        with mutation_source.changed(path, original, original.replace(anchor, replacement, 1)):
            built, passed, failed = run_tests()
        if not built:
            verdict = "INVALID (build, infrastructure or native assertion producer)"
            survivors += 1
        elif failed:
            verdict = f"KILLED ({failed} of {passed + failed} tests fail)"
        else:
            verdict = "SURVIVED"
            survivors += 1
        print(f"{what}: {verdict}", flush=True)
    print(f"{len(chosen) - survivors} of {len(chosen)} mutants killed")
    return 1 if survivors else 0


if __name__ == "__main__":
    sys.exit(main())

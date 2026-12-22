use super::{Unit, Validation};
use crate::tables::Schema;

/// Reuse file-local lowering across revisions in one process.
///
/// Supply the complete ordered workspace on every call. The session owns
/// the most recent sources and their HIR until replaced or dropped. It
/// retains no diagnostics, schema, semantic facts or executable artifacts.
#[derive(Default)]
pub struct CheckSession {
    units: Vec<Unit>,
}

impl CheckSession {
    /// Equivalent to [`super::validate_sources_with`] for the current inputs.
    /// The full program is checked again, including the current release.
    pub fn validate(
        &mut self,
        files: &[(String, String)],
        released: Option<&Schema>,
    ) -> Validation {
        if self.refresh(files).is_none() {
            return super::syntax_refusal(files, released);
        }
        super::validate_with(&self.units, released)
    }

    /// Number of files lowered this revision, or None on syntax failure.
    fn refresh(&mut self, files: &[(String, String)]) -> Option<usize> {
        self.units.truncate(files.len());
        let mut lowered = 0;
        for (index, (path, src)) in files.iter().enumerate() {
            // A path need not be unique. Keep every occurrence in its slot.
            if let Some(unit) = self.units.get(index)
                && unit.path == *path
                && unit.src == *src
            {
                continue;
            }
            let parsed = pw_syntax::parse_tree(src);
            if !parsed.ok() {
                self.units.clear();
                return None;
            }
            let unit = super::lower_source(path, src, parsed);
            lowered += 1;
            if let Some(slot) = self.units.get_mut(index) {
                *slot = unit;
            } else {
                self.units.push(unit);
            }
        }
        Some(lowered)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::program::validate_sources_with;

    fn file(path: &str, src: &str) -> (String, String) {
        (path.into(), src.into())
    }

    // Compare findings in input order, including spans, reasons and repairs.
    // Also compare the independently held plan, even after a prior refusal.
    #[track_caller]
    fn compare(
        session: &mut CheckSession,
        files: &[(String, String)],
        released: Option<&Schema>,
        expected_error: Option<&str>,
    ) {
        let warm = session.validate(files, released);
        let cold = validate_sources_with(files, released);
        assert_eq!(warm.diagnostics, cold.diagnostics);
        match (warm.into_build(), cold.into_build(), expected_error) {
            (Ok(a), Ok(b), None) => {
                assert_eq!(a.components, b.components);
                assert_eq!(a.modules, b.modules);
                assert_eq!(a.wit, b.wit);
                assert_eq!(a.schema, b.schema);
                assert_eq!(
                    serde_json::to_value(a.contracts).unwrap(),
                    serde_json::to_value(b.contracts).unwrap()
                );
            }
            (Err(a), Err(b), Some(code)) => {
                assert_eq!(a, b);
                assert!(a.contains(code), "{a}");
            }
            (a, b, expected) => panic!(
                "expected {expected:?}, session {:?}, cold {:?}",
                a.err(),
                b.err()
            ),
        }
    }

    #[test]
    fn reuse_requires_the_same_slot_path_and_bytes() {
        let mut session = CheckSession::default();
        let mut files = vec![
            file("a/app.pw", "module a\nquery N() -> Int { 1 }\n"),
            file("b/app.pw", "module b\nquery N() -> Int { 2 }\n"),
        ];
        assert_eq!(session.refresh(&files), Some(2));
        assert_eq!(session.refresh(&files), Some(0));
        files[0].1 = files[0].1.replace('1', "3");
        assert_eq!(session.refresh(&files), Some(1));
        files[0].0 = "b/app.pw".into();
        assert_eq!(session.refresh(&files), Some(1));
        files.swap(0, 1);
        assert_eq!(session.refresh(&files), Some(2));
        compare(&mut session, &files, None, None);
        files.pop();
        compare(&mut session, &files, None, None);
        assert_eq!(session.units.len(), 1);
        files.push(file("a/app.pw", "module a\nquery N() -> Int { 4 }\n"));
        compare(&mut session, &files, None, None);
    }

    #[test]
    fn an_unchanged_caller_observes_its_imports_current_privacy() {
        let mut session = CheckSession::default();
        let mut files = vec![
            file("left.pw", "module left\nquery Peek() -> Int { 1 }\n"),
            file(
                "client.pw",
                "module client\nimport left\nquery Joined() -> Int { left.Peek() }\n\
                 page Shared() {\n route \"/\"\n cache shared\n let n = query Joined()\n \
                 view { <title>Shared</title><p>{n}</p> }\n}\n",
            ),
        ];
        compare(&mut session, &files, None, None);
        files[0].1 = files[0].1.replace("query", "session query");
        compare(&mut session, &files, None, Some("PW5001"));
        files[0].1 = files[0].1.replace("session ", "");
        compare(&mut session, &files, None, None);
    }

    #[test]
    fn syntax_failure_preserves_sibling_findings_and_repair_reaches_the_backend() {
        let mut session = CheckSession::default();
        let mut files = vec![
            file("a/app.pw", "module a\nquery N() -> Int { 1 }\n"),
            file("b/app.pw", "module b\nquery M() -> Int { 2 }\n"),
        ];
        compare(&mut session, &files, None, None);
        files[0].1 = files[0].1.replace('1', "+");
        files[1].1 = files[1].1.replace('2', "\"wrong\"");
        compare(&mut session, &files, None, Some("PW0606"));
        assert!(session.units.is_empty());
        files[0].1 = files[0].1.replace('+', "1");
        files[1].1 = "module b\nquery Foo() -> Int { 1 }\nquery foo() -> Int { 2 }\n".into();
        compare(&mut session, &files, None, Some("PW6601"));
        files[1].1 = files[1].1.replace("foo", "Bar");
        compare(&mut session, &files, None, None);
        files[1].1 = files[1].1.replace('2', "3");
        compare(&mut session, &files, None, None);
    }

    #[test]
    fn a_different_release_is_checked_even_when_no_source_changed() {
        let mut session = CheckSession::default();
        let before = [file(
            "notes.pw",
            "module Notes\nopaque type NoteId = String\n\
             type Note = Note { id: NoteId, title: String, body: String }\n\
             table Notes\n    row Note\n    key id\n",
        )];
        let lock = session.validate(&before, None).into_build().unwrap().schema;
        let after = [file("notes.pw", &before[0].1.replace(", body: String", ""))];
        compare(&mut session, &after, None, None);
        compare(&mut session, &after, Some(&lock), Some("PW0366"));
        compare(&mut session, &after, None, None);
    }
}

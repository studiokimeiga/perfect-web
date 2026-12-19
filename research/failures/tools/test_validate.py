"""Mutation tests for inventory structure, not for Pleris application semantics."""
import unittest
from collections import Counter
from validate import (
    FIELDS, ROOT, STATUSES, audit_links, load_census, parse_census, validate, validate_obligations,
)


class CensusValidationTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.text = load_census()
        cls.obligations = (ROOT / "OBLIGATIONS.md").read_text()
        cls.data = parse_census(cls.text)
        cls.ids = {row["id"] for row in cls.data["failures"]}

    def test_repository_inventory_is_consistent(self):
        self.assertGreater(len(validate()["data"]["failures"]), 0)

    def test_all_chapters_and_total_match_the_reviewed_inventory(self):
        # Derive each subtotal from the linked chapter to catch stale summaries.
        index = (ROOT / "CENSUS.md").read_text()
        totals = Counter()
        chapters = 0
        for line in index.splitlines():
            if not line.startswith("| [") or "](taxonomy/" not in line:
                continue
            label, *numbers = (part.strip() for part in line.strip("|").split("|"))
            chapter = ROOT / label.split("](", 1)[1].removesuffix(")")
            counts = Counter(row["status"] for row in parse_census(
                index + "\n" + chapter.read_text()
            )["failures"])
            self.assertEqual([int(n) for n in numbers],
                             [counts[s] for s in STATUSES] + [sum(counts.values())], label)
            totals.update(counts)
            chapters += 1
        self.assertEqual(chapters, 6)
        self.assertEqual((len(self.data["groups"]), len(self.ids)), (24, 224))
        self.assertEqual(totals, Counter(row["status"] for row in self.data["failures"]))
        summary = " | ".join(str(totals[s]) for s in STATUSES)
        self.assertIn(f"| **Total** | {summary} | {sum(totals.values())} |", index.splitlines())

    def test_stable_ids_including_rows_without_obligations(self):
        sizes = (10, 8, 10, 10, 10, 12, 10, 10, 9, 10, 10, 9, 10, 10, 9, 9, 9, 9, 10, 9, 10, 8, 5, 8)
        expected = {
            f"{group}{n:02d}"
            for group, size in zip("ABCDEFGHIJKLMNOPQRSTUVWX", sizes)
            for n in range(1, size + 1)
        }
        self.assertEqual(self.ids, expected)

    def test_review_needs_pinned_links_and_a_finding(self):
        sha = self.data["audited_revision"]
        base = "https://github.com/studiokimeiga/perfect-web/blob/"
        source = f"[source]({base}{sha}/runtime/host.rs#L10-L20)"
        record = f"[run]({base}{sha}/docs/evidence/E14/test.txt#L10)"
        audit_links(f"Scoped claim. {source} {record}", "covered", sha, 1)
        for bad in (record.replace(sha, "master"), record.replace(sha, sha + "/../master"),
                    record.replace("#L10", "#L10-L9")):
            with self.subTest(bad=bad), self.assertRaisesRegex(ValueError, "audit link"):
                audit_links(f"Claim. {source} {bad}", "covered", sha, 1)
        with self.assertRaisesRegex(ValueError, "missing audit finding"):
            audit_links(f"{source} · {record}", "covered", sha, 1)
        for link in (source, record, record.replace("test.txt", "test.rs")):
            with self.subTest(link=link), self.assertRaisesRegex(ValueError, "covered needs"):
                audit_links(f"Claim. {link}", "covered", sha, 1)

    def test_a_finding_needs_evidence_at_the_audited_revision(self):
        line = next(line for line in self.text.splitlines() if line.startswith("| A01 |"))
        cells = line.split("|")
        cells[FIELDS.index("review") + 1] = " A claim with no supporting link. "
        with self.assertRaisesRegex(ValueError, "audit link"):
            parse_census(self.text.replace(line, "|".join(cells)))

    def test_duplicate_leaf_is_rejected(self):
        row = next(line for line in self.text.splitlines() if line.startswith("| A01 |"))
        with self.assertRaisesRegex(ValueError, "duplicate ID"):
            parse_census(self.text.replace(row, row + "\n" + row, 1))

    def test_missing_audited_revision_is_rejected(self):
        with self.assertRaisesRegex(ValueError, "missing audited"):
            parse_census(self.text.replace(self.data["audited_revision"], "unknown"))

    def test_malformed_id_cannot_disappear_from_inventory(self):
        with self.assertRaisesRegex(ValueError, "outside its group"):
            parse_census(self.text.replace("| A01 |", "| A1 |", 1))

    def test_unknown_status_is_rejected(self):
        with self.assertRaisesRegex(ValueError, "unknown coverage"):
            parse_census(self.text.replace("| partially covered |", "| perfect |", 1))

    def test_invalid_enforcement_layer_is_rejected(self):
        with self.assertRaisesRegex(ValueError, "invalid enforcement"):
            parse_census(self.text.replace("| B |", "| Z |", 1))

    def test_missing_evidence_reference_is_rejected(self):
        with self.assertRaisesRegex(ValueError, "unresolved evidence"):
            parse_census(self.text.replace("[R2] [R3] [S58]", "[S9999]", 1))

    def test_missing_cell_is_rejected(self):
        with self.assertRaisesRegex(ValueError, "expected 11 cells"):
            parse_census(self.text.replace("| A01 |", "| A01 | extra |", 1))

    def test_leaf_outside_group_is_rejected(self):
        with self.assertRaisesRegex(ValueError, "outside its group"):
            parse_census(self.text.replace("| A01 |", "| Z01 |", 1))

    def test_obligation_unknown_leaf_is_rejected(self):
        with self.assertRaisesRegex(ValueError, "unresolved census leaf"):
            validate_obligations(self.obligations.replace("| A01 |", "| Z99 |", 1), self.ids)

    def test_duplicate_obligation_is_rejected(self):
        row = next(line for line in self.obligations.splitlines() if line.startswith("| CF01 |"))
        with self.assertRaisesRegex(ValueError, "duplicate CF01"):
            validate_obligations(self.obligations + "\n" + row, self.ids)

    def test_source_and_plan_lanes_are_explicit(self):
        with self.assertRaisesRegex(ValueError, "source/plan lane"):
            validate_obligations(self.obligations.replace("| CF01 | S |", "| CF01 | magic |"), self.ids)

    def test_empty_corpus_is_not_a_pass(self):
        with self.assertRaisesRegex(ValueError, "empty failure"):
            parse_census("**Audited repository revision:** `" + self.data["audited_revision"] + "`")


if __name__ == "__main__":
    unittest.main()

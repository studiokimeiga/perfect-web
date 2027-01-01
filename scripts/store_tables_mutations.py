#!/usr/bin/env python3
"""ADR-0457: the store over tables it declares.

Each control undoes one rule: an order empties its reader's cart, is held to where its
stores deliver, and is one at a time; it is settled by the payment it awaits and no
other, and one that is paid and that none awaits is kept, or said in the host's log;
taken back, it gives back its lines and its code; one for a time is sent when that is
due, by a step that names it; the desk moves the order it names, and forward alone; a
price is not below nothing; a code is used once; a store is rated by who was
brought its order, once; a search puts a name before what is said, and its words are
apart by any white space; and the desk changes what it names and no other store's. A
text is put in another case several letters at a time, by what was found last, and is
looked through sixteen places at a time: both cost little, and find
what a letter at a time does. A payment that is paid and settles nothing is named in the
log. What a helper that leaves early uses is
built. A test that sets the clock on
ends no read that is under way.

The tests of two hosts are not asked: whether two commands meet is not held, so a
control may survive them.

Strict, as the other controls of this kind: the shared native assertion
validator (each failing test fails at one `assert` in the named sources), the
exact test inventory on the baseline and every control, every source restored
and checked by digest. A build, timeout or other panic is an invalid run, never
a kill; the first invalid or surviving control stops it. Run from the
repository root, whole.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys

import cargo_assertion_results
import mutation_source
import producer_process

ROOT = Path(__file__).resolve().parent.parent
SERVER = ROOT / "spikes/own-renderer/server"
TABLES = ROOT / "examples/store-tables"
RATE = ROOT / "examples/store/rate.pw"
QUERIES = ROOT / "runtime/pw-resource/src/lib.rs"
LOWER = ROOT / "compiler/pw-core/src/backend/lower.rs"
APP = ROOT / "examples/store/app.pw"
HAND = ROOT / "examples/lib/UserOrders.pw"
WASM = ROOT / "compiler/pw-core/src/backend/wasm.rs"

HOST = [
    "tests::store_tables::what_is_said_of_a_dish_is_kept_in_lower_case",
    "tests::store_tables::a_stray_payment_that_is_not_kept_is_logged",
    "tests::store_tables::the_worst_search_of_a_full_menu_is_answered",
    "tests::store_tables::a_full_menu_in_another_script_is_searched",
    "tests::store_tables::a_guests_cart_joins_their_accounts",
    "tests::store_tables::a_press_is_answered_with_the_cart_that_holds_it",
    "tests::store_tables::a_code_is_used_once",
    "tests::store_tables::a_delivered_order_is_rated_once",
    "tests::store_tables::a_search_finds_the_nearest_name_first",
    "tests::store_tables::a_store_delivers_as_far_as_it_says",
    "tests::store_tables::an_order_for_a_time_is_sent_when_it_is_due",
    "tests::store_tables::an_order_is_settled_by_the_payment_it_awaits",
    "tests::store_tables::an_order_no_one_pays_is_taken_back",
    "tests::store_tables::an_order_taken_back_gives_back_its_cart_and_its_code",
    "tests::store_tables::an_order_takes_its_readers_cart",
    "tests::store_tables::the_desk_keeps_the_menu_and_the_hours",
    "tests::store_tables::the_desk_moves_the_order_it_names",
    "tests::store_tables::the_most_the_store_holds_is_shown",
    "tests::store_tables::the_places_are_as_far_as_they_were",
    "tests::store_tables::what_is_asked_at_once_is_counted_once",
]
STRAY = [
    "tests::store_payments::another_payment_paid_for_an_order_leaves_it_awaiting_and_is_logged",
    "tests::store_payments::the_payment_that_placed_an_order_heard_again_is_not_called_refused",
]
CASE = [
    "a_text_is_mapped_to_the_end_of_memory",
    "ascii_text_is_mapped_at_every_place",
    "every_letter_is_mapped_whatever_is_before_it",
    "letters_at_the_edges_of_a_range_are_mapped",
    "what_is_remembered_of_upper_case_is_not_of_lower",
]
TEXT = [
    "a_place_is_not_taken_for_one_that_has_the_part",
    "a_text_is_found_as_rust_finds_it",
    "a_text_is_found_at_every_place",
    "a_text_is_found_in_another",
    "a_text_is_looked_through_to_the_end_of_memory",
]
COST = [
    "a_letter_of_a_text_that_nearly_has_a_word_costs_little",
    "a_letter_of_any_script_costs_little",
    "a_menu_of_short_texts_costs_as_little",
    "a_short_text_costs_no_more_than_it_did",
]


def of_conformance(test, names):
    return {
        "command": ["cargo", "test", "--quiet", "--locked", "-p", "pw-conformance", "--test",
                    test, "--", *names, "--exact", "--format=pretty"],
        "names": names,
        "sources": [ROOT / f"compiler/pw-conformance/tests/{test}.rs"],
    }


SUITES = {
    "host": {
        "command": ["cargo", "test", "--quiet", "--locked", "-p", "pw-dev-server", "--bin",
                    "pw-dev-server", "--", *HOST, "--exact", "--test-threads=4",
                    "--format=pretty"],
        "names": HOST,
        "sources": [SERVER / "src/tests/store_tables.rs", SERVER / "src/tests/operators.rs",
                    SERVER / "src/tests/tables.rs"],
    },
    "hand": {
        "command": ["cargo", "test", "--quiet", "--locked", "-p", "pw-dev-server", "--bin",
                    "pw-dev-server", "--", *STRAY, "--exact", "--format=pretty"],
        "names": STRAY,
        "sources": [SERVER / "src/tests/store_payments.rs"],
    },
    "case": of_conformance("case_mapping", CASE),
    "text": of_conformance("stdlib", TEXT),
    "cost": of_conformance("text_cost", COST),
    "early": {
        "command": ["cargo", "test", "--quiet", "--locked", "-p", "pw-core", "--test",
                    "what_a_component_does", "--",
                    "a_helper_that_leaves_early_is_built_with_what_it_uses", "--exact",
                    "--format=pretty"],
        "names": ["a_helper_that_leaves_early_is_built_with_what_it_uses"],
        "sources": [ROOT / "compiler/pw-core/tests/what_a_component_does.rs"],
    },
    "clock": {
        "command": ["cargo", "test", "--quiet", "--locked", "-p", "pw-resource", "--test",
                    "concurrency_regressions", "--",
                    "a_leap_of_the_clock_ages_what_is_kept_and_ends_no_read", "--exact",
                    "--format=pretty"],
        "names": ["a_leap_of_the_clock_ages_what_is_kept_and_ends_no_read"],
        "sources": [ROOT / "runtime/pw-resource/tests/concurrency_regressions.rs"],
    },
}

MUTANTS = [
    ("an order leaves its cart", "host", TABLES / "UserOrders.pw",
     "            CartLines.delete_of_owner(reader)\n            forget(reader)\n",
     "            forget(reader)\n"),
    ("an order goes where its stores do not", "host", TABLES / "UserOrders.pw",
     "} else if !all_reach(List.map(rows, row => row.store), reader) {",
     "} else if !all_reach(List.map(rows, row => row.store), reader) & false {"),
    ("a used code is used again", "host", TABLES / "Checkouts.pw",
     "Some(_) => true, None => false }", "Some(_) => false, None => false }"),
    ("what was chosen stays after its order", "host", TABLES / "Checkouts.pw",
     "    Choices.put(reader, nothing_chosen(reader))\n", "    ()\n"),
    ("an order is rated before it is delivered", "host", RATE,
     "    order.delivered & List.any(", "    (order.delivered | true) & List.any("),
    ("a rating is counted for no one else", "host", TABLES / "Ratings.pw",
     "                        count_in(store, stars.value, comment.value)\n", ""),
    ("the desk moves what no store has", "host", TABLES / "desk.pw",
     "        Some(d) => if !same_store(d.store, store) { Err(DeskError.NoSuchDish) } else {\n            Dishes.put(as_listed(d, d.at, d.name, available))",
     "        Some(d) => if false { Err(DeskError.NoSuchDish) } else {\n            Dishes.put(as_listed(d, d.at, d.name, available))"),
    ("the desk renames what no store has", "host", TABLES / "desk.pw",
     "        Some(d) => if !same_store(d.store, store) { Err(DeskError.NoSuchDish) } else {\n            Dishes.put(as_listed(d, d.at, name, d.available))",
     "        Some(d) => if false { Err(DeskError.NoSuchDish) } else {\n            Dishes.put(as_listed(d, d.at, name, d.available))"),
    ("the desk unlists what no store has", "host", TABLES / "desk.pw",
     "        Some(d) => if !same_store(d.store, store) { Err(DeskError.NoSuchDish) } else {\n            Dishes.delete(item)",
     "        Some(d) => if false { Err(DeskError.NoSuchDish) } else {\n            Dishes.delete(item)"),
    ("a dish is listed where another is", "host", TABLES / "desk.pw",
     "if below.at > d.at {", "if below.at < 0 {"),
    ("a store opens at no minute of a day", "host", TABLES / "desk.pw",
     " | closes > 1440 {", " | closes > 14400 {"),
    ("what is said comes before what is named", "host", TABLES / "Searches.pw",
     "        rank_a - rank_b\n", "        rank_b - rank_a\n"),
    ("a store is found by its own words alone", "host", TABLES / "Searches.pw",
     "else { 3 + its } }", "else { 6 + its } }"),
    ("a thin space is a letter", "host", TABLES / "Searches.pw",
     "(c >= 8192 & c <= 8202)", "(c >= 8192 & c <= 8200)"),
    ("a text of any length is searched for", "host", TABLES / "Searches.pw",
     "String.length(text) > 100", "String.length(text) > 1000"),
    ("every word is searched for", "host", TABLES / "Searches.pw",
     "words_apart(terms_of(text)), 6)", "words_apart(terms_of(text)), 60)"),
    ("a word is searched for that another has", "host", TABLES / "Searches.pw",
     "if List.any(kept, k => String.contains(k, word)) {", "if false {"),
    ("two orders await their payment", "host", TABLES / "UserOrders.pw",
     "        Awaiting => Some(OrderError.AwaitingPayment),\n        Scheduled => Some(",
     "        Awaiting => None,\n        Scheduled => Some("),
    ("any payment settles the order it was begun for", "host", APP,
     "a.order == settled.order & a.payment == settled.payment",
     "a.order == settled.order & (a.payment == settled.payment | true)"),
    ("a paid payment that no order awaits is forgotten", "host", TABLES / "UserOrders.pw",
     "    if paid_for_it { () }", "    if paid_for_it | true { () }"),
    ("what paid for an order is kept as a stray", "host", TABLES / "UserOrders.pw",
     "Canceled => false, _ => o.payment == payment }",
     "Canceled => false, _ => o.payment == payment & false }"),
    ("a store that keeps no strays says it does", "hand", HAND,
     "payment: String) -> Bool !{} {\n    false\n", "payment: String) -> Bool !{} {\n    true\n"),
    ("an order taken back keeps its lines", "host", TABLES / "UserOrders.pw",
     "List.map(OrderItems.of_owner_order(reader, order.number), i => CartRow",
     "List.map(List.take(OrderItems.of_owner_order(reader, order.number), 0), i => CartRow"),
    ("an order taken back keeps its code", "host", TABLES / "UserOrders.pw",
     "        Some(code) => PromoUses.delete(reader, code),\n",
     "        Some(code) => PromoUses.delete(reader, \"not {code}\"),\n"),
    ("a step sends whichever order is scheduled", "host", TABLES / "UserOrders.pw",
     "Scheduled => if o.reference == order {", "Scheduled => if o.reference == order | true {"),
    ("an order for a time is never sent", "host", TABLES / "UserOrders.pw",
     "o.reference == order { moved(reader, standing(o, Stands.Placed,",
     "o.reference == order { moved(reader, standing(o, Stands.Scheduled,"),
    ("a step takes back whichever order awaits", "host", APP,
     "Some(awaited) => if awaited.order == order {",
     "Some(awaited) => if awaited.order == order | true {"),
    ("the desk moves the latest order", "host", TABLES / "UserOrders.pw",
     "    List.get(PlacedOrders.by_owner_reference(reader, reference), 0)\n",
     "    match List.get(PlacedOrders.by_owner_reference(reader, reference), 0) { Some(_) => latest(reader), None => None }\n"),
    ("an order goes back", "host", TABLES / "UserOrders.pw",
     "if how_far(to) > how_far(o.stands) {", "if how_far(to) != how_far(o.stands) {"),
    ("an order is moved to where it is", "host", TABLES / "UserOrders.pw",
     "if how_far(to) > how_far(o.stands) {", "if how_far(to) >= how_far(o.stands) {"),
    ("an order is made before it is paid", "host", TABLES / "UserOrders.pw",
     "            Awaiting => Err(MoveError.AwaitsItsPayment),\n", ""),
    ("an order for a time is made before it is sent", "host", TABLES / "UserOrders.pw",
     "            Scheduled => Err(MoveError.AwaitsItsTime),\n", ""),
    ("a dish is listed below nothing", "host", TABLES / "desk.pw",
     "    if price < 0 {", "    if price < 0 - 1 {"),
    ("a dish is listed for nothing", "host", TABLES / "desk.pw",
     "    if price < 0 {", "    if price < 1 {"),
    ("a store is rated twice by one order", "host", RATE,
     "    match given { Some(_) => false, None => true }", "    match given { Some(_) => true, None => true }"),
    ("a guest's cart stays the guest's too", "host", TABLES / "desk.pw",
     "            CartLines.delete_of_owner(guest)\n", "            ()\n"),
    ("a helper that leaves early imports nothing", "early", LOWER,
     "    let mut wanted: BTreeSet<ImportId> = BTreeSet::new();\n    for f in p.functions.iter().flat_map(Function::compiled) {",
     "    let mut wanted: BTreeSet<ImportId> = BTreeSet::new();\n    for f in p.functions.iter() {"),
    ("a helper that leaves early has no types", "early", LOWER,
     "    let mut wanted: Vec<(DefId, Vec<Type>)> = Vec::new();\n    for f in p.functions.iter().flat_map(Function::compiled) {",
     "    let mut wanted: Vec<(DefId, Vec<Type>)> = Vec::new();\n    for f in p.functions.iter() {"),
    ("the empty text is in no other", "text", WASM,
     "                I::LocalGet(3),\n                I::I32Eqz,\n                I::If(Empty),\n                I::I32Const(1),",
     "                I::LocalGet(3),\n                I::I32Eqz,\n                I::If(Empty),\n                I::I32Const(0),"),
    ("eight letters keep their case", "case", WASM,
     "                I::I64Const(2),\n                I::I64ShrU,\n                I::I64Xor,\n                I::I64Store(eight),",
     "                I::I64Const(3),\n                I::I64ShrU,\n                I::I64Xor,\n                I::I64Store(eight),"),
    ("a cart in tables is told as the host's own", "host", SERVER / "src/main.rs",
     "        if !self.session_entry() {\n            return None;\n        }\n        self.speculations.get(page)",
     "        self.speculations.get(page)"),
    ("a leap of the clock ends what is being read", "clock", QUERIES,
     "    pub fn leap(&self, ms: Millis) {\n", "    pub fn leap(&self, ms: Millis) {\n        add(&self.0.passed, ms);\n"),
    ("a leap of the clock ages nothing", "clock", QUERIES,
     "    pub fn leap(&self, ms: Millis) {\n        add(&self.0.now, ms);\n",
     "    pub fn leap(&self, _ms: Millis) {\n"),
    ("a text is found by its first byte and its third", "text", WASM,
     "            ops.extend(whole(4, 1));\n",
     "            ops.extend(whole(4, 2));\n"),
    ("a place that nearly has it hides the next", "text", WASM,
     "                I::I64Const(1),\n                I::I64Sub,\n                I::I64And,\n                I::LocalTee(13),\n",
     "                I::Drop,\n                I::I64Const(0),\n                I::I64And,\n                I::LocalTee(13),\n"),
    ("the last eight places are not looked at", "text", WASM,
     "                I::I32Const(8),\n                I::I32LtU,\n                I::If(Empty),\n                I::LocalGet(6),\n",
     "                I::I32Const(0),\n                I::I32LtU,\n                I::If(Empty),\n                I::LocalGet(6),\n"),
    ("sixteen are looked at where fewer are left", "text", WASM,
     "                I::LocalTee(4),\n                I::I32Const(16),\n",
     "                I::LocalTee(4),\n                I::I32Const(0),\n"),
    ("a byte past a text is read", "text", WASM,
     "                I::I32Const(7),\n                I::I32Sub,\n                I::LocalSet(6),\n",
     "                I::I32Const(6),\n                I::I32Sub,\n                I::LocalSet(6),\n"),
    ("an ASCII letter keeps its case", "case", WASM,
     "                I::I32Const(5),\n                I::I32Shl,\n                I::I32Xor,\n",
     "                I::I32Const(6),\n                I::I32Shl,\n                I::I32Xor,\n"),
    ("a gap goes on past a letter that maps to more than one", "case", WASM,
     "                I::LocalTee(18),\n                I::LocalGet(10),\n",
     "                I::LocalGet(10),\n"),
    ("four letters are copied when one is past the gap", "case", WASM,
     "                I::LocalGet(28),\n                I::LocalGet(30),\n                I::I64Add,\n",
     "                I::I64Const(0),\n"),
    ("four letters are copied when one is before the gap", "case", WASM,
     "                I::LocalGet(28),\n                I::LocalGet(30),\n                I::I64Add,\n                I::I64Xor,\n                I::I64Const(PAIR.wrapping_mul(0x8000)),\n                I::I64And,\n                I::I64Const(PAIR.wrapping_mul(0x8000)),\n",
     "                I::LocalGet(28),\n                I::LocalGet(30),\n                I::I64Add,\n                I::I64Xor,\n                I::Drop,\n                I::LocalGet(28),\n                I::LocalGet(30),\n                I::I64Add,\n                I::I64Const(-1),\n                I::I64Xor,\n                I::I64Const(PAIR.wrapping_mul(0x8000)),\n                I::I64And,\n                I::I64Const(PAIR.wrapping_mul(0x8000)),\n"),
    ("a first byte is copied that the gap has some letters of", "case", WASM,
     "                I::I32Const(0xFFF),\n                I::I32Add,\n",
     ""),
    ("each letter is mapped by itself", "cost", WASM,
     "                I::LocalGet(12),\n                I::I32LeS,\n",
     "                I::I32Const(-1),\n                I::I32LeS,\n"),
    ("four letters of the gap are mapped one by one", "cost", WASM,
     "                I::I64Const(PAIR.wrapping_mul(0x80C0)),\n                I::I64Eq,\n",
     "                I::Drop,\n                I::I32Const(0),\n"),
    ("Han and kana are read one by one", "cost", WASM,
     "                I::I32And,\n                I::BrIf(0),\n",
     "                I::I32And,\n                I::Drop,\n"),
    ("a text is looked through eight places at a time", "cost", WASM,
     "                I::I32Const(40),\n",
     "                I::I32Const(1 << 30),\n"),
    ("a letter is what was remembered of another", "case", WASM,
     "                word(0),\n                I::LocalGet(10),\n                I::I32Eq,\n                I::If(Empty),\n                I::LocalGet(8),\n",
     "                word(0),\n                I::I32Const(0),\n                I::I32Ne,\n                I::If(Empty),\n                I::LocalGet(8),\n"),
    ("a letter that is remembered is as long as it was", "case", WASM,
     "                word(8),\n                I::I32Add,\n                I::LocalSet(8),\n",
     "                I::Drop,\n                I::LocalGet(11),\n                I::I32Add,\n                I::LocalSet(8),\n"),
    ("a gap of one letter puts out one of many", "cost", WASM,
     "                I::I32Const(16),\n                I::I32LtU,\n                I::BrIf(0),\n",
     "                I::I32Const(0),\n                I::I32LtU,\n                I::BrIf(0),\n"),
    ("nothing is remembered", "cost", WASM,
     "                I::LocalGet(10),\n                I::I32Store(at(0)),\n",
     "                I::I32Const(0),\n                I::I32Store(at(0)),\n"),
    ("a letter of a gap is remembered", "cost", WASM,
     "                // would find no gap.\n                I::Br(1),\n",
     "                // would find no gap.\n                I::Br(0),\n"),
    ("a text is found by its two last bytes alone", "text", WASM,
     "            ops.extend(whole_at_once());\n",
     "            ops.extend([I::I32Const(1), I::Return]);\n"),
    ("a text is found by its last eight bytes", "text", WASM,
     "                        I::LocalGet(5),\n                        I::I32Eqz,\n                        I::If(Empty),\n                        I::I32Const(1),",
     "                        I::I32Const(1),\n                        I::If(Empty),\n                        I::I32Const(1),"),
    ("one byte is found where another is", "text", WASM,
     "v.extend(same(byte_at(0)));",
     "v.push(I::Block(Empty));"),
    ("three bytes are found by two", "text", WASM,
     "v.extend(same(byte_at(2)));",
     "v.push(I::Block(Empty));"),
    ("two bytes are found by their last", "text", WASM,
     "v.extend(same(two));",
     "v.push(I::Block(Empty));"),
    ("what told the last place is not asked first", "cost", WASM,
     "                        I::LocalGet(5),\n                        I::LocalSet(8),",
     "                        I::LocalGet(8),\n                        I::LocalSet(8),"),
    ("a text is looked through for its first letter alone", "cost", WASM,
     "                I::LocalGet(3),\n                I::I32Const(1),\n                I::I32Sub,\n                I::LocalSet(9),\n",
     "                I::LocalGet(8),\n                I::LocalSet(9),\n"),
    ("upper case is remembered where lower is", "case", WASM,
     "table[2] = end + out.remembered;",
     "table[2] = end;"),
    ("a mapping has room for all but its last byte", "case", WASM,
     "vec![I::LocalGet(1), I::I32Const(case::GROWTH as i32), I::I32Mul],",
     "vec![I::LocalGet(1), I::I32Const(case::GROWTH as i32), I::I32Mul, I::I32Const(1), I::I32Sub],"),
    ("a dish is searched by what is said as it is written", "host", TABLES / "Searches.pw",
     "dish.category_name, dish.said)",
     "dish.category_name, dish.description)"),
    ("a stray payment is refused and the log says nothing", "hand", SERVER / "src/main.rs",
     "_ if settled.status != \"succeeded\" => None,",
     "_ if settled.status != \"\" => None,"),
    ("one that is not paid is said to be", "host", SERVER / "src/main.rs",
     "_ if settled.status != \"succeeded\" => None,",
     "_ if settled.status == \"\" => None,"),
    ("a payment that is not kept is not logged", "host", SERVER / "src/main.rs",
     "            Err(_) => Some(\"nothing is known to be kept of it: its provider is to say so again\"),\n",
     "            Err(_) => None,\n"),
]


# How long one run of the tests may take. Past it the run is invalid.
TIMEOUT = 1200


def run_tests(name):
    suite = SUITES[name]
    try:
        child = producer_process.run(suite["command"], cwd=ROOT, timeout=TIMEOUT)
    except (OSError, subprocess.TimeoutExpired) as error:
        print(f"INVALID test producer: {type(error).__name__}", flush=True)
        return None
    print(child.stdout, flush=True)
    return cargo_assertion_results.validate(child.returncode, child.stdout, root=ROOT,
                                            sources=suite["sources"], expected=suite["names"])


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main():
    import mutation_baseline  # keeps what each command says, for a red baseline
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--report", type=Path)
    args = parser.parse_args()
    if not os.environ.get("PW_TABLES_DATABASE_URL"):
        print("REFUSED: PW_TABLES_DATABASE_URL names no database, and the tests ask it")
        return 1
    files = sorted({path for _, _, path, _, _ in MUTANTS}
                   | {path for suite in SUITES.values() for path in suite["sources"]})
    before = {str(path.relative_to(ROOT)): digest(path) for path in files}
    report = {"scope": "the store over tables it declares (ADR-0457)",
              "commands": {name: suite["command"] for name, suite in SUITES.items()},
              "producer_sha256": digest(Path(__file__)),
              "sources": before, "baseline": {}, "controls": [], "restored": False,
              "valid": False}
    try:
        for name, suite in SUITES.items():
            baseline = run_tests(name)
            report["baseline"][name] = baseline._asdict() if baseline else None
            if (not baseline or not baseline.valid or baseline.failed
                    or baseline.passed != len(suite["names"])):
                print(f"the {name} suite's baseline:")
                print("FAIL: the unmutated baseline is not green; no control can mean anything")
                mutation_baseline.explain()
                return 1
        for name, suite, path, anchor, replacement in MUTANTS:
            original = path.read_text()
            if original.count(anchor) != 1 or anchor == replacement:
                print(f"INVALID anchor: {name}")
                report["error"] = f"anchor: {name}"
                return 1
            with mutation_source.changed(path, original, original.replace(anchor, replacement, 1)):
                result = run_tests(suite)
            restored = digest(path) == before[str(path.relative_to(ROOT))]
            killed = bool(restored and result and result.valid and result.failed > 0)
            report["controls"].append({"name": name, "killed": killed, "restored": restored,
                                       "native": result._asdict() if result else None})
            print(f"{name}: {'KILLED' if killed else 'INVALID OR SURVIVED'}"
                  + (f" ({result.failed} of {result.passed + result.failed} tests fail)"
                     if killed else ""), flush=True)
            if not killed:
                return 1
        report["valid"] = True
    finally:
        report["restored"] = all(digest(path) == before[str(path.relative_to(ROOT))]
                                 for path in files)
        report["valid"] = report["valid"] and report["restored"]
        if args.report:
            args.report.write_text(json.dumps(report, indent=2) + "\n")
        killed = sum(control["killed"] for control in report["controls"])
        print(f"{killed} of {len(MUTANTS)} mutants killed; valid={report['valid']}, "
              f"restored={report['restored']}", flush=True)
    return 0 if report["valid"] else 1


if __name__ == "__main__":
    sys.exit(main())

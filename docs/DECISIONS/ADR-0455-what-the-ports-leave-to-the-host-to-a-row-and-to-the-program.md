# ADR-0455: what the feed's and the store's ports leave to the host, to a row and to the program

Status: accepted, 2026-12-26, for L7's G9, G11 and G12 (`docs/NEXT.md`, item 7). Builds
on ADR-0174 (a test's faults), ADR-0396 (what a production host serves), ADR-0319 (the
places a delivery may go) and ADR-0440 (bounded reads).

## Context

The feed and the store are to be programs over tables they declare, with no Rust of
their own. A survey of 2026-11-17 found three things that their hand-written layers do
and that a table does not: they fail and wait when a test says so (G9), one measures how
far a store is from an address (G11), and one searches the menu (G12).

## Decision

1. **A test's faults are the host's, and no adapter's (G9).** `POST /bench/fault`
   names one operation by its key, as `pw:tables/carts#get`, and says what the asking
   session's next call of it meets: `how=fail`, `how=delay=MS` or `how=hold`, once, or
   `times=N`, or `times=every`. `how=release` lets go what is held, and takes away what
   was planted. The host wraps the operation as it hands it to the component, so the
   memory and PostgreSQL adapters are met alike and neither has a branch that only a
   test takes.
   - **For one session.** `/bench/store?fail=next` fails the next reader, whoever it is,
     and so one test's fault was another's.
   - **What is kept is read again**, since a kept value reaches no operation. It is
     expired and not forgotten, so it is still there for a query that falls back to it.
     The next reader of a shared one may be another session, whose read keeps it again.
   - **A key that no component of the build calls is refused.** A fault that nothing
     could meet would let a test pass for the wrong reason.
     So is one that a predicate alone reads, a delay past ten seconds, and `times=0`.
   - **A command that is held holds its turn.** A host runs one command at a time, so
     while one session's is slow or held, every other session's command waits behind it,
     as behind any slow one. A hold ends by itself after ten seconds, and the operation
     then goes on as if it had been let go. That is of each call: a command that makes
     five, each delayed, is as slow as the five together. On PostgreSQL a command that
     writes a table which keeps an upload waits five seconds at most, and is refused then,
     since it takes the uploads' own lock before its turn.
   - **A production host has no such route** (ADR-0396), so there nothing is planted, and
     a session with nothing planted is handed its operations as they are.
   - What the connection, the clock and the materializer do for a test is the host's
     already, and stays. What a database does as it fails is tested against PostgreSQL.
2. **How far a store is from a place is a row (G11).** The places are fixed in the
   repository, and no address is resolved outside them (ADR-0319), so the distance is
   known when a store is added. The ported store seeds a table of a place, a store and
   the metres between them (G2). Its radius and its courier's minutes stay its own
   arithmetic over that. The language gets no square root and no trigonometry for this.
   Before the hand-written distance is removed, a test holds every seeded row to it.
3. **A search is the program's own, over a bounded table (G12).** The program reads the
   menu whole and matches it. The store has two stores and a short menu, and no text
   index is added for it.

## Measured

2026-12-26, a debug build of the host, one page a request, the median of nine. A dish has
a name, a category and a description, about 130 bytes in all; each is made lower case and
looked through.

| rows | read whole, memory / PostgreSQL | and searched, memory / PostgreSQL |
|---|---|---|
| 100 | 3.5 / 4.8 ms | 3.9 / 4.9 ms |
| 1,000 | 26 / 22 ms | 21 / 29 ms |
| 3,000 | 49 / 58 ms | refused, 503 |

What refuses it is the budget of instructions that one call is given (50,000,000), and
the host says `stopped: out of fuel`. The last size that was answered had 2,400 rows, and
the first that was refused 2,600. A read of 9,000 rows without a search is answered.

## Consequences

- The specs that fail or delay the store's data by its own routes move to this one as the
  store is ported, and those routes go with its hand-written layer.
- A program with more to search than about 2,000 rows cannot search it this way
  (`KNOWN_LIMITATIONS.md`).

## Not decided, or not covered

- **A fault in what a predicate reads of the tables.** It is a component's own calls that
  are met. A predicate that fails refuses its caller, which is tested where predicates are.
- **A fault at a commit.** Nothing here makes one fail; PostgreSQL's own refusals do.
- **A read that is held is not stopped** when no one waits for it any more, as the
  store's slow category is (ADR-0152): a table's read is not either.

## To revisit

- G11, when a program's places are a reader's own coordinates.
- G12, when a program has more than fits: an index of text that its table declares.

## Tests

`tests::operation_faults`, seven cases, six of them on memory and on PostgreSQL, and
`it_has_nothing_of_the_development_servers`. `scripts/operation_faults_mutations.py`
undoes twelve rules, one at a time. Evidence: `docs/evidence/E14/operation-faults.txt`.

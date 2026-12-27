# ADR-0462: a table that names a user says who may read it

Status: accepted 2026-12-27, the owner's choice of the same day. Milestone E14 (charter
§7.8, §9.2). Amends ADR-0395 (ruling 5), whose "Not claimed" left this open.

## Context

On 2026-12-27 pleris.dev was read as a doubtful newcomer reads it, by two agents, one of
them told nothing of the project. The reading tried the app the site is about, a page of
notes, with `owned by` forgotten:

```pw
type Note = Note { id: String, author: UserId, text: String }

table Notes
    row     Note
    key     id
    bounded 100
```

The compiler refused it with PW6920: a table a reader's command writes says who may write
its rows, `owned by <field>` or `written by anyone`. The second is the shorter to write, and
with it the program checked clean. `Notes.all()` then gave every reader everyone's notes.

The home page says "Most code never says whose data it is, so nothing can check it". Here
the program did say that each note has an author, and nothing asked what that meant. It is
the mistake the language is for.

ADR-0395 had weighed asking PW6920 of every table that holds a `UserId`, and turned it
down: a table only the platform writes would have no true answer. That reason holds for
who *writes*. This asks who *reads*, and only where a reader writes too.

## Decision

1. **PW6927, `who_may_read`.** A table that says `written by anyone`, whose rows name a
   user, says which of two things is true:
   - `owned by <field>`, in the place of `written by anyone`: each row is its user's, who
     writes it and reads it, alone or with those it `shares with` (ADR-0395). A diary, and a
     message between two people;
   - `public table`: its rows are not private to the users they name, on purpose. A wiki's
     page, and a report its moderators read. A query that should show them to some readers
     only must limit them itself, by `requires` or by which rows it answers.
2. **A row names a user wherever it holds a `capability.UserId`**: a field, an argument
   (`Option<UserId>`), a field of a record it holds, a case's payload, or the program's own
   name for one (`opaque type MemberId = UserId`).
3. **`public table` may be said of a table no one owns.** It was accepted before and meant
   nothing. On such a table it says that the table itself limits no reader. It still changes nothing that is generated or served: `tables.json` states it,
   as it states an owned table's.
4. **It is told alone.** Where another rule already asks whose the rows are, that rule
   speaks: PW6920 where nothing is said of the writers, PW6901 for a handle in a row, and
   PW0369 or PW0370 for a `private`, a `shares with` or a wrong word on a table no one owns.
   The first repair of each is `owned by`, which answers this too.

The rule reads one declaration. It needs no knowledge of which queries exist, so it holds for
a query another module writes later.

## What it reached

One table in the repository: `Seens`, in the server's tests, which is now a `public table`.
The guestbook, the lessons and the reference apps were right already.

## Alternatives

- **A warning.** The compiler cannot tell a wiki from a diary, so it might be wrong about
  either. But the answer is one word, and a warning about whose data it is would be the one
  most worth not missing.
- **Ask at the query that reads the table.** It would find `Everyones()` and miss the next
  query. Every reader of a table reads what the table allows, so the table says it.
- **Make `written by anyone` read as `public`.** Then the shorter answer to PW6920 stays the
  one that shows everyone's notes, and still says nothing of it.
- **Refuse any unowned table that names a user.** A wiki's page names its last editor, and a
  shared list whoever ticked an item. Neither has an owner.

## Limits

- **A table read by some readers its rows do not name has no word of its own.** Reports that
  a reader files and a moderator reads are not private to whoever filed them, so the table is
  a `public table`, which reads oddly of it. What keeps other readers out is the query's `requires Moderator`, and a second
  query without one is not refused. A table that names who reads it, by a predicate every
  query of it then has to require, would close that. So with rows that are only counted.
- **A row shared with a list of users has no word either.** `shares with` takes a field that
  holds one user's id, so a message to several people is one row for each of them.
- **An owner reads the whole of their row**, so two users who each keep something from the
  other have a row each.
- **The rule does not know which of two users is the owner.** It names the first and says that
  the other may be. A table owned by the wrong one checks clean, and refuses its writer at run
  time.
- **A type that takes a `UserId` and never holds it** is read as naming a user.
- **A table only the platform writes is asked nothing**: a payment provider's rows, or an
  import's. No reader's command could write a row it owned, so `owned by` is no answer, and
  `public table` would often be false. A query can still show such rows to anyone.
- **A user named by anything but a `UserId`** is not seen: an email address or a name in a
  `String`.
- **A row copied from one table to another** by a command is not followed (ADR-0129). Each
  table says for itself whose its rows are.
- **A session or an organization** named by its id is not asked about.

## Tests

`compiler/pw-core/tests/table_owners.rs`, eight cases: the forgotten owner and both answers,
a user in each place a row can hold one, what each repair says to write, a table a guarded
query reads, a message between two users, the rules it stays silent beside, a table only the platform writes, and that the
word changes nothing generated. R-127 and A-064 in the corpus
(C37), and the pair `examples/generality/who_may_read/`. Fourteen mutants in
`scripts/row_ownership_mutations.py`.

## Reviewed

2026-12-27, three times, before the branch was pushed, by an agent that had not written it.

- The first message was untrue of a table only a guarded query reads ("any reader's request
  reads every row"), and its second repair false of one ("if every reader may read every
  row"). A repair left a `bounded` that an owned table refuses (PW0368), and one asked for an
  owner's field the row already had, after another that named a user.
- The next wording, `public table` "if no row is one user's alone", was true of a direct
  message, which is two users', and so sent it where every reader is shown it.
- The third pass found the first of two users offered as the owner with no word that it was a
  guess, and `shares with` offered for a list, which PW0370 refuses.

Each is repaired, with a test and a mutant.

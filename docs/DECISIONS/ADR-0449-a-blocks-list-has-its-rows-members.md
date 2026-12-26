# ADR-0449: a block's list has its rows' members

Status: accepted under the owner's delegation of 2026-10-02. Date: 2026-12-25.
Milestone: E14. Amends ADR-0172, which gave them to a list at the top of a page
alone.

## Context

A press is shown before it is answered: the browser renders again what reads the
value it changes (ADR-0172). A row's field is in that value, and what a member
computes of the row is not, `line.quantity.count`. The page's module computes it
for a list at the top of the page.

It did not for a list inside a block, and nothing said so:

    {#if cart.lines}
        <ul>
            {#each cart.lines as line (line.item_id)}
                <li>{line.quantity.count} of {line.name}</li>
            {/each}
        </ul>
    {/if}

This built, was served, and failed at its reader's first press, which said "This
did not work" and was not sent. It is how anyone would show a cart that may be
empty. Found writing ADR-0448's demo.

## Decision

1. **The page's module gives a region the value as the server draws it**: each row
   of each list the page loops over, with what the page reads of the row through a
   member, set in it by the path it is read at. The host sets the same, in the
   same places (ADR-0169, ADR-0170), so one renderer draws one thing of both.
2. **Every list of the value, however deep**: in blocks, in a record of the value,
   in another list's row, or the value itself. What two loops read of one list is
   in its rows once. A list that a member computes of a row is that row's.
3. **A list at the top of the page is drawn row by row**, as it was (ADR-0172), and
   each row is given what the lists inside it have too.
4. **A row's value computed from a field of its item is given too** (ADR-0228
   left it for later): the module reads the field and computes from it, as the
   host does. `<Loud t={x.text} />` in a list inside a row built before, and a
   press that added such a row failed.
5. **A page is given this only where it reads something computed.** Where its rows
   read fields alone, the module is what it was.

What no host computes stays refused when the program is checked (PW6601): a
member read of a row of a list that a member computes, or of one that an arm
binds. A value from a row and something beside it stays refused by the page's
plan. None of these is new.

## Limits

- A member is looked up in the module of the view that reads it, each step of
  the way. Where that module has another function of the same name for the same
  type, the page is refused, though a host could compute it.
- Two older faults, seen here and not mended (`docs/KNOWN_LIMITATIONS.md`): a view
  given a member that nothing else in the row reads, and a list whose items are
  no records.

## Why not

- **Give each region a list of its own**, by its place in the block. The first form
  of this. A loop inside a row, and a loop named as the one around it, each
  needed a rule of their own, and one of them was wrong: found in review.
- **Refuse all of them.** A list inside a block is what a page says when it lists
  what may be empty, and the same list outside its block built.
- **Compute them in the renderer**, where a row is made. It would need to be told
  which loop a value is of, and a page without speculation would carry that.

## Acceptance

- `compiler/pw-core/tests/speculated_rows.rs` runs the module that is built, under
  Node, and compares the value it gives with the one written in the test: text, an
  attribute, a block and a computed value in a row; a member of what a member
  computes; two loops over one list; a list in a record; a value that is a list; a
  list inside a row, in a block and at the top of the page; a row read inside
  another's loop; a loop named as the one around it; a list a member computes; a
  value from a field of the row. A row that reads fields is given nothing.
- The same suite, by the page's own plan, which a host computes by: for ten
  pages, some of whose views are given the value, a list or a row, the module sets
  what the plan names, in the rows it names, and nothing else.
- `e2e/redrawn.spec.mjs`, in three engines: a block's list shows what a press
  makes of each row before it is answered, and as the server has it after.
- `scripts/speculated_rows_mutations.py`.

`just e14-speculated-rows` records them.

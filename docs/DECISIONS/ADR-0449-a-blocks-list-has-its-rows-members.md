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

1. **The page's module gives the block its list, each computed value set in its
   item**, by the path the template reads it at, as a host sets it for a row
   (ADR-0170). It is one more value that a region computes (ADR-0235), so the
   renderer reads it as it reads the rest.
2. **Any list of the speculated value**, however deep the blocks around it, and
   also one inside another list's row. Two loops over one list are given it once,
   with what either reads.
3. **A list that is a row's, or is of what an arm binds, is refused by name** where
   its rows read a member: "a member read of a row the browser is not given". One
   inside a row at the top of a page had built and failed too.

## Why not

- **Refuse all of them.** The first one is what a page says when it lists what may
  be empty, and the same list outside its block built.
- **Compute them in the renderer**, where a row is made. It would need to be told
  which loop a value is of, and a page without speculation would carry that.
- **Give a row's own list its values too.** It can be done the same way, one list
  inside the other. No page here has one, and it is refused until one does.

## Acceptance

- `compiler/pw-core/tests/speculated_rows.rs`: text, an attribute, a block and a
  computed value in a row; two loops over one list; a list inside a row that is
  the page's; the three that are refused, each beside the same rows reading a
  field.
- `e2e/redrawn.spec.mjs`, in three engines: a block's list shows what a press
  makes of each row before it is answered, and as the server has it after.
- `scripts/speculated_rows_mutations.py`.

`just e14-speculated-rows` records them.

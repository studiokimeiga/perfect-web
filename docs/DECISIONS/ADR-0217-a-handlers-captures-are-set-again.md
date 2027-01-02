# ADR-0217: what a handler at the top of the page captures is set again when it changes

Status: accepted under the owner's delegation of 2026-10-02. It fixes
ADR-0210's urgent defect 2, under the rule the owner gave with it: "every
captured path is either re-rendered by each patch that can change it, or
refused at check". Date: 2026-10-05. Milestone: E14.

## Context

- **A handler's captures are written on its element** (ADR-0172), and the
  compiled handler reads them when it runs (ADR-0134).
- **A row's were set again with the row**, by the server and by a
  speculation (ADR-0172).
- **A handler at the top of the page was in no plan.** Reproduced: a button
  on the cart's page capturing `cart` (`resumable(captures = { cart }) =>
  kept = cart.lines`) checked and built. Its page's plan listed the
  attribute, the text parts and the blocks, and nothing for the button.
  - After a line was added, the server's patch left its captures as the
    page was first rendered, and a press sent the old cart.
  - So did a speculation, between the press of Add and the server's answer.
- **A top-level handler capturing what the page shows is common.** A feed's
  post page with a share or reply button captures its post. Refusing it would
  refuse ordinary programs, so this re-renders it.

## Decision

- **A handler's captures are a read of the template**, `ReadKind::Captures`,
  at its part, through each view around it (ADR-0136).
- **The page's plan lists each element at the top whose handlers capture a
  query's value**, by its first handler's part (`captures`). The server
  renders its captures with the page's values (`pw_render::captures_at`), and
  patches them where they change, as it patches an attribute (ADR-0171).
- **A speculation renders them again in the browser.** A `captures` region,
  one for each element, is given the element's handler parts. The browser's
  renderer writes the attribute as the server does (`captures_value`), and
  the runtime sets it.
- **Or refused at check, as the rule allows.** A handler inside a block that
  a speculation does not render again, capturing the speculated value, is
  refused as any read there is (ADR-0172). One inside a region that captures
  what the browser does not hold is refused by name, as before.

## Acceptance

Recorded by `just e14-top-captures` in `docs/evidence/E14/top-captures.txt`:

- **The dev server's test** `a_handlers_captures_at_the_top_of_the_page_are_set_again`:
  the cart's page given the button; after Add, the patch sets its captures
  to the cart with the line.
- **`compiler/pw-core/tests/top_level_captures.rs`**, 2 tests:
  - the button is planned, and the cart's speculation has its `captures`
    region;
  - the store's own cart page, whose handlers are in rows, plans none.
- **`runtime/pw-render-wasm`**: an element's captures are written as the
  server writes them, every handler's in one attribute.
- **`scripts/top_captures_mutations.py`**: 5 mutants.
  `row_reads_mutations.py` and `query_attributes_mutations.py` are
  re-anchored.

## Amended, 2026-12-31: what a handler or a view is given through a member is computed

`{shop.open}` in a page, where `open` is a function, is computed by the host
each time it renders the page (ADR-0323). The same words in a handler named a
path that nothing gave:

- `on:press={() => n = shop.open}` checked and built, and the page failed to
  render: "no value for `shop.open`". It rendered only where the page's text
  showed `{shop.open}` too.
- So did a view given one, `<Price k={shop.open} />`, in many places: in a
  match's arm, in a nested list, of a signal. The view's own template reads `k`,
  which is no member, and only its page knows how `k` was given.

### Decision

- **What a handler captures through a member is the page's to compute**, as what
  it shows is: of a query's value, of a row's item, or of what an arm binds. It
  is computed once, whatever reads it, and the handler is given the result. Its
  element's captures hold that and not the value it was computed from.
- **It performs nothing.** A member that reads a database would be read as the
  page is rendered, and the checker reads what a handler performs as the
  handler's. It is refused (PW6601), and told to bind a query of it.
- **A view's prop remembers that it was given through a member**
  (`Read::given`, `Hole::given`), through each view around it and for each field
  of it, and so does what the view computes from it, `{k + 1}`. Every place that
  asked whether a read runs a member where it is written asks this too: the
  page's plan, and the module that speculates.
- **Where no host computes it, the page is refused**, and named: of a signal, of
  a page's parameter, in a list that an arm binds. A handler of one is told to
  call the function there by its name, since it has the value.
- **A speculation computes it in the browser**, as it does what the page shows.

### Considered

- **The handler is given the value, and runs the function.** That was this
  change's first design, and its review found that it refused pages that had
  rendered: a value holding an `Option` cannot be written on an element, and a
  field or a computed number of it can. It also sends the whole of a value to
  the browser where one number of it was asked for.
- **Writing every value on an element**, an `Option` and a declared case too.
  It is worth doing for its own sake, and would still send the whole.

Recorded with the members' own evidence, `just e10-members`: the tests are
`compiler/pw-core/tests/captured_members.rs` and `speculated_rows.rs`.

## Amended, 2026-12-31: an element that reads two queries

A speculation writes an element's captures, and an attribute, again from the
speculated value. The document holds no other query's value, and one that read
two was written from one. `{bag.count}` beside
`on:press={() => n = bag.count + other.count}` checked and built, and a press
that speculated on `bag` stopped at `other.count`: the page showed nothing of
it until the server answered. So since this decision was made.

- **What a handler captures of another query is what its element has.** The
  element's own captures hold it, as the server last wrote it, so only the
  speculated value's are made again. Where the page speculates on both, by two
  commands, the element is written again for each and keeps the other's.
- **A field that the speculated value itself has not is still missing**, and
  not what it was.
- **An attribute is refused by name** where it reads another query's value
  beside a speculated one, `title="{bag.name}{other.name}"`, as a block is
  (ADR-0172). It is written whole, and the document holds only its text. Two
  attributes, one of each, are two regions. One query that a page binds twice
  is two values here, so an attribute that reads both bindings is refused too:
  read one of them.

In `top_level_captures.rs`, the runtime's own test
(`renderer-contract.test.mjs`) and five mutants of
`scripts/top_captures_mutations.py`.

## Amended, 2027-01-01: what a handler is given is held to the page's privacy

A handler holds `shop`, and its element holds what it reads of it, `shop.open`.
The rule that keeps a private value out of a document (PW5007, PW5018) was asked
of `shop`, and not of what a member makes of it. A page that shows `{shop.key}`,
where `key` gives a `Secret<Payments>`, was refused (PW5003). A button that reads
it was not told so: it was refused because a `Secret` made in a program does not
compile yet (PW6601), which is no rule. Nothing private was sent by what a program
makes: a user's, a session's and an organization's handle are the platform's alone
to make (PW5037), and a value that a program makes of a secret is itself a
secret's.

**Not repaired here**: a record that a host function gives may have a `Secret`
field that its type states, and a label says nothing of it. `{r.key}` is refused
(PW5003), and a handler that holds `r` whole is given the record, its `key` with
it; `log.public(r)` is accepted. That is older than these values, and is a change of
its own: what a type holds is part of its value's label.

Now each path that a handler reads is asked as the value it is read from is. A
value that is refused is told once, and not again for what is read of it. An
automated review of the pull request that computed these values said so first. In
`captured_members.rs`, and two mutants of `scripts/handlers_resumable_mutations.py`.

# ADR-0473: Every clause of a declaration is read

Date: 2026-12-27. Status: accepted. Follows ADR-0472 and ends two of its limits. Uses
ADR-0098's rule for a clause written twice, keeps ADR-0216's (a code body admits no
clause), and amends ADR-0303 (what a page with two layouts is told).

## Context

A declaration's clauses, `route "/x"`, `cache private`, `not_found_on Orders.Missing`,
may stand before its brace or in the braces. The compiler read the first list of them
it found, and the grammar made a list in the braces only before the first other line.
So two things were read by nothing, and nobody was told:

| Written | What became of it |
|---|---|
| `cache private` above the `{`, and `route "/d"` in it, on two pages | both checked clean |
| `cache banana` in the braces, below such a line | clean |
| `placement browser` above the `{` of a resource, `release(h) { .. }` in it | nothing in `release` was checked |
| `not_found_on Orders.Missing` after a page's `signal` | the page answered 200 where it means 404 |
| `redirect_on ..` and `fragment ..` there | no redirect, and no fragment |
| `cache private`, then a `signal`, then `cache shared` | the first counted, and the second was told nothing |
| `requires(Admin(id))` or `route("/x")` on a page, after such a line | a call of nothing, told nothing: no guard, and no route |
| `cache: private` above the `{`, `route"/x"` after a line | a clause named `cache:`, one named `route"/x"`: nothing read them |

`route`, `placement`, `cache`, `partition` and `layout` after a line were read, because
five readers each put the words together again from the body. `layout Shell` there was
read and refused all the same, with words about a name (PW0021, PW0030).

The code in a clause was checked by fewer rules than any other. No statement reaches
`acquire { .. }`, so some hundred rules that go through a body went past it, and names
there had a rule of their own that knew less. After a line it was a statement, and all
of them read it:

| In `acquire { .. }` | First in the braces | After a line |
|---|---|---|
| `if true { 1 } else { 2 }`, a type's case, `return 1`, `secrets.payments` | refused (PW0021) | right |
| `z = 2` where `let z = 1`; `id = 2`, a parameter | clean | told (PW0611) |
| a type written as a value; a `match` with a case left out | clean, or a case refused | told (PW0027, PW0305) |
| a name before its `let`, or outside its block, loop or lambda | clean | told (PW0021) |
| `task.spawn(detached) { .. }` | two names refused | told what it is (PW2002) |

A clause's word was also one where it was a value's name. `query Q(key: Int) -> Int {
key }` was refused, and `load.nothing`, first in a body, was a clause that nothing read.

## Decision

1. **A clause is read before the brace, first in it, and after any line of it.** All
   are one list, in the order they are written, and one set of rules judges them. The
   five readers are gone.
2. **On which lines depends on what is declared.** A `page`, `view`, `component`,
   `layout`, `materialize`, `resource`, `subscription`, `event`, `source`, `table`,
   `upload`, `predicate`, `replicated`, `paint`, `effect` and a `handler_policy` read
   them on every line of their block. A `query` and a `command` read them before their
   first other line, as before: what follows is code, and a word there is a name, and is
   told so (PW0021). A function reads its own before the brace alone. Both are ADR-0216's.
3. **A clause has its value on its line, or a block of its own.** In a block the same
   word is a value's name where an operator, a `.`, a call's `(`, a `=`, an `as` or a
   separator follows it, and where it stands alone. So a value may be named `key`,
   `load`, `cache`, `scope`, `order` or `window`, and be used first in a block or last.
   `affine` has no value, so alone it is the clause: first in the braces, and on any line
   of a `resource`, which is what is affine. What follows the word says only whether it is
   a clause. Whether the value is right is its rule's to say: `bounded lots` is no count
   (PW0335), and `order "x"` on a page is a table's (PW5105), in each place.
   **Before the brace the word is enough**, since nothing else can stand there: `row 3`,
   `order "added"` and `written` alone were told "expected a declaration" (PW0007), as was
   all that followed, and three lists in the grammar said which words were. Each is told
   what it takes now. Two of the words begin a declaration too, which may follow one with
   no brace: `private fn f()` and `layout Shell()`. A page has a brace, so above it
   `layout Shell()` is the page's clause, and is told so (PW0352). In a view a `{` after a
   word is a text's hole, on any line: `route {n}`.
4. **After a line, only a clause that is there to be read is one.** A word that the
   compiler does not know is a name there, as before (PW0021), where at the head it is an
   unknown policy (PW0005). A `;` in the braces ends a clause, as it ends a statement:
   `route "/d"; cache private` was right after a line, and first in the braces was one
   route. With nothing between, what follows a clause's word on its line is its value, so
   `route "/x" cache private` is no route (PW0340). A clause that is a block ends at its
   `}`: another may follow it there. A statement there is told to be separated (PW0030)
   where the clause stands after a line.
5. **A clause written twice is told once, at the second** (PW0028), wherever the two
   stand, and whether or not they say the same. This is ADR-0098's rule, which saw only
   the list that was read. An effect may still state several of `impact`, and a table of
   `index`. A page with two layouts was told by two rules (PW0028 and PW0352), and is told
   by the first alone. The help is to write it once. It said to give the second its own
   name, and a clause's name is the language's.
6. **A clause in a block of its own is that block's.** The `scope`, `acquire` and
   `release` of a `resource widget { .. }` in a component are the statement's, and the
   names check reads them as it did.
7. **A clause written as another language writes a setting is told so** (PW0335), once
   and at the whole of it: ``write `cache private` `` where the value is right, what is
   wrong with it where it is not. **It is read as the one it means**, so that nothing
   else is told for want of it. One line `key: id` in a table had told each query of the
   table, in other files too.
   - **A clause's word ends where no name goes on**, so `route"/x"` is a route.
   - **Where nothing else can stand, the grammar reads it**: before the brace and on
     each line of a table, `cache: private`, `cache = private`, `cache => private` and
     `cache(private)`. On a line of any other block that reads clauses, but a view's, a
     label and a `=`. A label names nothing, and no name is given a value on a
     declaration's own line (PW5300), so `order = 2` is the signal's only where a
     `signal` or a `let` above it has that name. The lowering takes the value that is
     meant, with no `:`, `=`, `( )` or quotes around a name.
   - **Elsewhere the names check tells it.** To the grammar `route("/x")` in a block is
     a call and `release = (h) => h` a function, and it cannot ask what a word names. A
     call, a `-1` and a word alone are a clause only where nothing has that name and this
     declaration takes it: `load(id)` in a subscription is a call of a function that is
     missing (PW0021), since `load` is a handler policy's. `key => key + 1` is a function,
     whose parameter it uses. What the declaration itself would be told for want of the
     clause is not told: `requires(May(id))` is not also told that nobody guards the
     command (PW0367).
   - **Where this declaration takes no such clause**, a label, a `=` and a `=>` whose
     function does not use its parameter are told whose it is (PW5105).
   - **The value goes to the end of the line**, to a `;`, a block, a `let` or another
     clause: `placement: edge, browser`, `redirect_on = Orders.Moved permanent`. A `,`
     that ends the line or stands before another clause ends it, as it ends a setting
     elsewhere, and the help says to leave it out. A list goes on over a line to a name in
     capitals, `Made(id),` and `Gone(id)`, but not to an answer, the `Ok(id)` that is a
     command's last line.
   - **What is in quotes is the value without them** where that is a value the clause has
     or the name of something: `privacy("Public")`. `layout("main")` is not told to write
     `layout main`, which is nothing. Where the value is a text, a `route`'s, which begins
     with `/`, or a predicate's `says`, and it is given none, the help is the form,
     ``write its text after it, `route "/.."` ``.
   - **A clause that is a block of code is told its form**, `acquire { .. }` or
     `release(held) { .. }`, whatever was given to it.
   - **In a query or a command, the lines up to the first other line may be ones**, and a
     word alone only where another line follows it. The last line of a query is its value.
     A right clause below a wrong one is right.
   - **A statement's own block tells its clauses so too**: `subtree independent {
     intrinsic_height: 24.px }`. An animation's labels are what it moves. Two words on a
     line of it with nothing between are a clause, also where the first is a name of the
     author's, if that statement reads the clause: `scope component` in a `resource scope
     { .. }`. A `frame` reads none, so `order 2` in it is two statements (PW0030), and may
     be an `order = 2` that lost its `=`. One table says what each reads
     (`policy::read_in`).
   - In a view, `cache: {id}`, `order {n}` and `order` alone are told as the text they
     look like (PW5056).
8. **A call of a clause's word is a call of nothing in code** (PW0021), in every body. The
   rule for calls passed every such word over, so `route("/x")` was told nothing in a
   function too. The `release(h)` of a `release(h) { .. }` is no call in the block of a
   declaration that reads clauses, or of a statement. In code, a function's or an `if`'s,
   it is one. A function may be named so too: `row(a)`, first in a query's block, is a
   call of it, whatever is below.
9. **A clause with no value is told so** (PW0335), and so is `release` or `release handle`,
   a block's clause with no block. Nothing read either one before the brace. There a
   table's is told how it is written, as one with a wrong value is, and once (PW0361):
   `order` names one field of the row, and `row 3` is not told that the table has no `row`. A call of nothing in a clause is told once: `acquire {
   nowhere(1) }` was told as a name and as a call, at one place.
10. **A clause's code is read as any code is.** The blocks that are the declaration's own
    work, a resource's `acquire` and `release` and a painter's `draw`, are part of what a
    rule about its body goes through (`Body::walk`), with braces around them or not, and
    one walk resolves every name, in a body and in a clause. So the second column of the table is the third. This is the
    architect's ruling of 2026-08-10, that there is no separate resolver for a clause's
    expression. Such code sees what its declaration takes, what the clause's own header
    binds, and nothing that the body does, which is how it was scoped already
    (`lexical.rs`): a `let` of the body read there checked clean and named nothing, and is
    told now, with where to bind it.
11. **The formatter lines up a `handler_policy`'s values**, as it does every other
    declaration's, since its lines are clauses now. `examples/accepted/A-014` is written
    so.
12. **`private page` in a table is a field named `page`.** `private` heads a clause or a
    declaration, by what follows it (ADR-0384), and a declaration's word with nothing
    after it declares nothing. So a field may be named `page`, `type`, `event` or `source`
    and be private, alone or in a list.

## Why not

- **Read the five words, and three more, from the body.** That is what there was: a
  reader for each word, and silence for a word that has none.
- **Refuse a clause after a line.** Pages with `route` after a `signal` are right today.
- **Read a query's clauses after its lines too.** The owner's ruling (ADR-0216) is that
  a code body admits none. It is no silence: `cache private` there is refused.
- **Give each of the hundred rules a clause's blocks.** A rule written later would leave
  them out again, and nothing would say so.
- **Let the later of two clauses win.** Then what a page does depends on a line that a
  reader of its head does not see.

## Limits

- **A clause in the `view { .. }` of a page, a component or a layout is read by nothing**,
  as before this. That block is not the declaration's own. One that the declaration does
  not take is told there (PW5105). One that it does take, `route "/x"` in a page's or
  `placement edge` in a component's, is told nothing. *ADR-0480 ends this: each is told.*
- **A clause after a line of a query or a command is told as names**: `freshness
  30.seconds` is told that `freshness` is nothing, and to put a `;` between, and `cache:
  private` that `private` is nothing.
- **One written as a call in a block is told, and not read**: `route("/x")` on a page is
  told how it is written, and each link to `/x` that nothing answers it (PW5009). A
  bracket or a `because` that is no value there is told as syntax.
- **`placement edge` in a function's body is told once now, as two names.** One of the
  five readers found it there too, and held the function to the edge beside refusing the
  words. It is held to it when the clause stands where a function's is read. The pre-C8
  text of R-026 is the one program that was told so (`tests/corpus_history.rs`).
- **Some values are judged nowhere, and so not after a line either**: `privacy Nonsense`
  on a page, which no rule reads, and `depends_on 3` or `invalidates_on "x"`. All were
  silent at the head before this. After a line `Nonsense` was told as a name, and is not
  now, since `privacy Public` there was refused with the same words. The rule for a
  value of each is its own to write. *ADR-0480 writes the one for a page's `privacy`.*
- **A statement beside a clause that is a block, first in the braces, is not told to be
  separated**: `acquire { 1 } let y = 2` checks clean there, as before, and is two
  statements on a line after a line.
- **Two words in parentheses are a syntax error** in a block that is no table's:
  `redirect_on(Orders.Moved permanent)` is told of its argument list (PW0010, PW0009), and not that it is a clause. The grammar
  has no call with two words in one argument.
- **In a view, a label with a bare word is told of the word**: `cache: private` is told
  that `private` is nothing (PW0021). A view's line may be a text, `total: {n}`, so a
  label there is not taken for a clause.
- **What `acquire` gives is not held to what the resource declares**: `resource R() ->
  Int { acquire { true } }` is clean wherever the clause stands. First in the braces it
  had been refused, for a name `true` that is nothing.
- **Above the `{`, a `;` ends no clause**, as before: `route "/x"; cache private` there is
  told that it is no route, and `cache;` that `;` is no value.
- **The formatter lines up two clauses on one line as if each had its own**:
  `route        "/x"; cache        private`, above a longer word. What they say is the same.
- **A comment inside a value that runs over two lines is read as part of it**, so the
  value is told to be wrong. A comment after a value is not.
- **A word that heads no block, and a block beside it, is told as a clause**: first in a
  query's block, `row { 1 }` is told to belong to a table, where `row` is a parameter too.
  It was a value and a block that nothing kept.
- **`layout Shell()` above the brace of what is no page begins a layout**, which takes the
  block: a query is told of a layout with no slot, and that its names are nothing. Only a
  page, a layout, a component and a view are known to have a brace.
- **In its braces, a table's `row` alone is told twice**: that it has no value, and that
  the table states no `row`.
- **A labelled line that is no clause's, `title: "x"` on a page, is told nothing**, as
  before: the grammar reads `word: value` on any line.
- **A comma after a clause was passed over after a line, and is told now**:
  `cache private,` is no cache. It was told at the head.
- **`placement browser, edge` after a line was read as `browser`.** It is read as it is
  at the head now: two worlds, so it is placed in neither by that line.
- **A line that is a value of the author's own, below a clause that ends with a `,`, is
  taken for one more of its list**: `emits: Made(id),` and then `Receipt(id)`. The help
  then says to write both.
- **`emits => Changed(id), Ok(id)` on one line takes the answer for one more event**, as
  `emits(Changed(id)), Ok(id)` does: the names check reads these two, and goes to the end
  of the line. With a `:` or a `=`, or with the answer on the next line, it does not.
- **A clause's word that is a name in a statement's own block, and another statement after
  a `;` on its line**: `resource cache { cache private; scope component`. `private` is told
  that it is given no value, beside the `;` that is missing (PW0030).
- **`release 2` in a component's `resource` is told nothing**, as before: a value where a
  block belongs. Where the author has a `release` of their own, it is two statements.
- **Two clauses on one line of a table are told as names**, `private page private at` as
  each of its words, and not once for the line. `row"Visit"` in one is told twice.
- **A `because` stands with its `unsafe` line.** A clause written between the two parts
  them, and both are told, as before.

## Acceptance

- `compiler/pw-core/tests/every_clause.rs`: a clause in each place, of each kind of
  declaration; what a host is told of the page; a clause written twice; one written
  another way, at the whole of its line, what to write, and that nothing else is told for
  want of it; a value named as a clause is;
  a private field named as a declaration is; fourteen mistakes told in
  a clause's code as in a function's; and a page formatted twice.
- `compiler/pw-core/tests/markup_place.rs` and `block_clauses.rs`: a clause that is not
  read there, and one in a block of its own, are told as they were.
- `scripts/every_clause_mutations.py`: each planted bug must fail the first.

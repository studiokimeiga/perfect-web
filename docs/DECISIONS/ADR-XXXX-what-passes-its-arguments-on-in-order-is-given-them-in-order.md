# ADR-XXXX: what passes its arguments on in order is given them in order

Status: proposed. Date: 2026-12-29. Amends ADR-0081.

## Context

ADR-0081 gave a named argument to the parameter of its name, in a call. A
probe on 2026-12-29, at 7b6f9c17, found seven other places that take
arguments, and none of them arranged:

| Written | What the build did |
|---|---|
| `let g = query Greet(last: a, first: b)` | read `Greet(a, b)`: `first` was given `a` |
| `<stream query={Greet(last = a, first = b)}>` | the same |
| `navigate Q(last = a, first = b)` | went to `/q/{a}/{b}`, not `/q/{b}/{a}` |
| `query Greet(nope: a, first: b)`, `navigate Q(nope = a, first = b)` | the same, though no parameter is `nope` |
| `invalidates_on Changed(last = first, first = last)` | wrote the key `first, last`, as the unnamed `Changed(first, last)` does |

Each checked with no diagnostic and built. `schedule`, `unschedule` and an
`optimistic` entry's key read their arguments by place too; they were found
by reading the compiler and are refused by the same rule, but no built program
was run to show the swap there. A `depends_on`, and what a command `emits` or
`invalidates`, is written to the same graph as an `invalidates_on`. The materializer compares a listener's key with an event's
values position by position, so a swapped one drops the wrong entry and keeps
the stale one. An independent review found those two.

- **A statement's names were read and dropped.** `Expr::Keyword` holds the
  values alone, and lowering threw the names away before anything checked
  them. Where the types differed, the message blamed the wrong argument:
  PW0605 said argument 1 is an `Int`, of an argument written `count: 1`.
- **A stream's query and an `optimistic` entry are calls**, and a clause's key
  is related as one (ADR-0088), so their names were checked. What builds the
  page or the graph then read the arguments in the order written.

No program in this repository names an argument in any of the seven.

## Decision

- **A statement keeps the names its arguments are written with**
  (`Body::names`), and they are related as a call's are: a name that is no
  parameter's, a parameter given twice, and a positional argument after a
  named one are PW0617.
- **A name out of its parameter's place is refused** in a `query`,
  `navigate`, `schedule` or `unschedule` statement, a stream's query and an
  `optimistic` entry (PW0617):
  "`t.Greet` is given its arguments in the order written here, and `last` is
  not in its place". Names written in the declaration's order pass, and so do
  positional arguments followed by names in order. Where an argument is missing, that
  is all that is said (PW0604).
- **The graph holds a clause's key in its parameters' order**, however it is
  written. ADR-0091's test already has a listener that names its arguments out
  of order, and says it is right.
- **A call and a page's address are unchanged.** Each arranges its arguments
  already.

Refusing is what a standard-library operation does with a named argument
(ADR-0081). Arranging a statement's would be kinder. It needs each of the
readers to do it (the page's plan, the stream's part, the handler's
`navigate`, the command's `schedule`, the speculation, and the labels), and one
missed is this defect again. Refused, no reader can be wrong. What the host
reads of a clause's key is the graph, and it is arranged there. The compiler
reads one in four other places (`outboxed`, `every_position`, `listener_keys`
and `emitted_no_value`), and each takes an argument by its name or asks
nothing of its place.

## Acceptance

- `compiler/pw-core/tests/named_arguments.rs`, two new tests. One writes two
  arguments in seven ways in each of five places; three of the ways must pass.
  The other asks that the graph hold the same five keys, two of a command's and
  three of what listens or depends, however they are written. Both fail at
  7b6f9c17.
- The 529 programs of this repository check as they did: 0 differ.
- Mutation controls: nine more in `scripts/named_argument_mutations.py`.

## Not claimed

- **`Ok`, `Err` and `Some` take any name**: `Ok(what = a)` checks. Each has one
  argument, so none is out of place.
- **`pw emit-marko` prints a call's arguments in the order written.** It is not
  what a build runs.
- **`subscribe Topic(args)` relates nothing**: neither the names, the number
  nor the types of its arguments. `subscribe OrderTracking(1, 2, 3)` checks
  over one `OrderId`. That is older than this and is not changed here.

# ADR-0460: what a host keeps for its readers has an end

Status: accepted, 2026-12-27. **Its tests of the host are written and not yet run**: what
was run is under "Tests". Amends ADR-0121 (what a session's commands leave), ADR-0151 (a
document's last attempt), ADR-0260 (uploads), ADR-0446 (a host that stays up) and
ADR-0447 (the machine). Builds on ADR-0173, ADR-0305, ADR-0325 and ADR-0443.

## Context

A review of the host found things kept for a reader for as long as it runs, or as many
as are asked for. A small machine is to serve strangers, so each needs an end, and one
that a reader who is there does not meet.

## Decision

### What a session's commands leave

Its last 64 outcomes (ADR-0121), its commands' order (ADR-0305) and what its pages were
shown to include went with its last page. A session that never had a page kept them.

| | value | why |
|---|---|---|
| Kept after its last command | 10 minutes | a page sends a command again for about 33 s (`retry` of the store: 2, each given 10 s); a program may name more, and 17 are done in ten minutes |
| Sessions kept at most | 16,384 | eight for each connection a host takes |
| Bytes kept at most | 64 MiB | a thirtieth of the smallest machine |
| Looked for | every 10 s | until now only as another page was served |

- A session with a page open is kept beyond ten minutes, and one with a command under way
  is never let go of.
- **Past the most, the oldest go**, those with no page before the others, until an eighth
  is free. No one is refused. The least harm is there: a command that committed is
  answered by its record for a day (ADR-0325), in memory and on PostgreSQL alike, and so
  runs once whatever is let go of. One that committed nothing would run again. An order
  that is forgotten delays a page's next command by two seconds at most.
- What a command was sent with is kept as its SHA-256, and no longer whole.
- Every interaction id is held to one form (128 characters), and not only that of a
  command that is idempotent by it: the order keeps each.
- A session's turns are kept while someone takes or waits for one.
- A runtime's trace keeps its latest 1,024 events, and twice as many at most.

### Documents held for their pages

- A document whose page has not subscribed is held for 60 s, and no longer 120. A page
  subscribes as its runtime starts.
- As many wait as the host takes connections (2,048), and as many are kept for pages that
  subscribed and ask no more. The oldest goes. If its page is there, it is told to read
  itself again where it stands (ADR-0443, ADR-0445).
- One that is being rendered or asked for is neither counted nor let go of.

### Uploads

| | value | why |
|---|---|---|
| Whole within | 30 s, and 1 s for each 32 KiB; 10 minutes at most | a poor mobile connection's pace: 5 MB have three minutes |
| Sent at once by one user | 4 | a form sends one |
| Sent at once by all | 64, and 128 MiB | each is read into memory whole; the largest there may be is 100 MB |

An upload is counted against its user's hour before its body is read, as large as it says
it is, and at most as an image may be. One that is refused is given back. Until now the
hour was asked for once the body was read. One that is late is told so (408).

### Each reader's share, at the proxy

ADR-0446 left a bound for each address to the proxy, and the proxy had none.

| of one address | at once | a second | in a burst |
|---|---|---|---|
| everything | 512 | 100 | 1,000 |
| `/stream` | 256 | 50 | 500 |
| `/command/` | (in the 512) | 50 | 500 |
| `/sign-in`, `/sign-up` | (in the 512) | 2 | 200 |

- They are for a few hundred readers behind one address: a school, an office. A host takes
  1,536 streams, so one address has a sixth of them.
- Past one the answer is 429. A page asks for its stream again after a pause. A press that
  is refused is not sent again by itself, and its reader is told that it failed.
- **The address is the one Cloudflare says** (`CF-Connecting-IP`), which it writes over
  whatever a reader sent. What connects must show the origin-pull certificate, and the one
  Cloudflare shares among its customers lets another customer's zone in, with that zone's
  rules. So the zone's own is required (`deploy/README.md`).
- An IPv6 network (a /64) is one reader. All who come with no address are one, for each
  of Cloudflare's machines.

### A page read again, and a copy put back

- A document that changed at both of its first readings was read the third time in the
  subscriber table, which every page needs. The third is read in its session's turn, as a
  keyed read's last is (ADR-0224). Where a menu sent to every page of it changed it even
  then, it is read in the table as before.
- `pleris-backup --restore` runs `pg_restore` as `pleris`, and no longer as `postgres`: a
  copy holds functions of the program's, and some run as it is put back.

## Not decided, or not covered

- **An outcome that is not known** (a commit whose answer was lost) is kept for good, as
  before: letting go of it could run its command twice.
- **Many commands at once, past the most.** At more than about 500 sessions' first
  commands a second, one that committed nothing may be let go of before its page stops
  sending it, and run again.
- **Many addresses.** Six fill the host's streams. That is Cloudflare's to stop.
- **The query cache** is bounded by neither: a public query's answers, one for each of its
  arguments, and the private ones of a session that never had a document.
- **What is refused at the proxy is in no log**, so that no one can fill the disk with it.
- **A copy that holds what only a superuser may make**, as some extensions, is not put
  back. Nothing here makes one, and it says that nothing has changed.

## To revisit

- The proxy's shares, once real readers have been counted.
- The 60 s, if pages on slow connections are seen to read themselves again.

## Tests

- `tests::kept_bounded`, `visits::tests`, seven of `uploads::tests` and
  `a_trace_keeps_its_latest_events`, with `scripts/kept_bounded_mutations.py`. **Not built
  and not run yet**; `just e14-kept-bounded` writes their evidence.
- `scripts/tests/test_machine_scripts.py`, with `scripts/machine_limits_mutations.py`: run,
  2026-12-27. They read what `nginx.conf` says, and play `pg_restore`.
- That nginx holds to it, and that a copy is put back by `pleris`, `deploy/try-machine.sh`
  tries on a machine of GitHub's: not run yet.

# ADR-0446: a host takes what it can hold, and ends when it is told

Status: accepted under the owner's delegation of 2026-10-02. Date: 2026-12-25.
Milestone: E14, L6, the second part of three. Builds on ADR-0396 (a production
host), ADR-0401 (kept connections), ADR-0443 (a page that is refused its
subscription waits) and ADR-0389 (a session's admission).

## Context

- **Nothing bounded how many connections were open.** Each holds a thread, and a
  page that is only open holds one for its subscription. Enough of them, by
  readers or by one program, and the process has no thread or file left: `accept`
  fails, and a press is answered no more than a page is.
- **A reader who takes nothing held a thread for ever.** A write had no limit.
- **A stop cut off what was under way.** The process ended at SIGTERM as at a
  crash. A press's transaction is whole or not at all, but its reader was not told
  which.
- **Nothing said what the host answered.** A 500 was in the log where its cause
  was logged, and a slow page nowhere.

## Decision

1. **A deployment takes `PW_CONNECTIONS` at once** (4 to 65536; 2048 where it
   does not say). One past them is answered 503, `Retry-After: 1`, by the thread
   that accepts, which starts none for it. The place is asked for and counted in
   one step, so the last is given once.
2. **Subscriptions take three quarters of them at most.** One more is refused, 503,
   and its page asks again later and later (ADR-0443, before which it asked again
   at once). A connection is kept for its next request (ADR-0401) while no more than
   an eighth of what the host takes are open, and 256 at most, as before. So readers
   who only have a page open never keep another's press out.
3. **The files those connections need are asked for at start**, three each and 256
   more, and a deployment whose service manager allows it fewer is refused.
4. **A write waits 30 seconds for its reader, and no longer.** It ends as soon as
   the reader takes some of it, so a slow reader is not cut off.
5. **Told to stop (SIGTERM, SIGINT), a production host takes no more, lets go of
   what waits, and finishes what it is answering**, for 8 seconds at most. A kept
   connection that is idle is closed, a subscription ended: their pages ask again,
   and find the next process. Told twice, it ends at once. It says how many it
   cut off.
6. **It logs one line for each request**: its method, its route as the program
   declares it, its status and how long it took. `/stream`, the health and the
   build's files are logged only where they fail. The line holds no address, query,
   parameter, session or cookie: `/user/{id}`, never whose. An address the
   program does not have is said as one, and not as it was asked for.
7. **A thread that panics says where, and not what**: a panic's words may be a
   reader's. The request it was answering is lost, and no other. Nor is one where
   the log cannot be written: the line is lost.

## Why not

- **A pool of threads.** A subscription holds its thread for as long as its page
  is open, so a pool is a bound with a queue behind it, and what waits in the queue
  is a press.
- **An event loop.** It would hold more pages on one machine. It is a different
  server, and one small server's worth of readers does not need it.
- **A bound for each address.** The proxy in front sees addresses; this server sees
  the proxy's. (The proxy had none until ADR-0460.)
- **A development server that finishes what it is answering.** Whoever stops one
  is waiting for it.

## Limits

- One thread holds each open page. At 2048, 1536 pages are open at once.
- A press cut off at 8 seconds has happened whole or not at all, and its reader is
  not told which until the page asks again.
- The proxy finds nothing listening between one process and the next, and says so
  to whoever asks then. A page that is open asks again (ADR-0443). A press then
  is told that it was not answered, and its reader presses again.
- A connection that has said only half of what it asks has a place for as long
  as a request may take to arrive (ADR-0401), and holds up a stop for the 8
  seconds.
- **A reader who takes an answer slowly keeps its place** for as long as it takes
  some of it, so the proxy in front is to buffer answers.
- **A host that is full says so of its health too**: whoever watches it is not to
  start it again for one 503.
- **A scheduled run under way at a stop is not waited for.** It is one transaction,
  and the next process runs it.
- **A log that is open and that no one reads** holds up whoever writes to it, once
  what is between them is full. A service manager's is read.
- A panic while a lock is held leaves what the lock guards refused until the
  process is started again. No panic is known that does.
- The log is the process's standard output and error, for its service manager to
  keep. It has no levels, and counts nothing.

## Acceptance

- `src/tests/host_stays_up.rs`: the last place asked for by many at once; what
  subscriptions and kept connections leave; how long a stop waits; a number that
  is none; an answer no one takes; what waits, let go of at once; no scheduled run
  begun; what a panic says.
- `tests/production.rs`, the binary as a process: full, and then not; allowed
  fewer files than it needs; what it logs of each request, two on one connection
  among them; a log that nothing takes; told to stop with a connection kept, a stream, a long poll, a press
  under way and one who asks after; told to stop with a request that never ends;
  told twice.
- `scripts/host_stays_up_mutations.py`, 43 mutants.

`just e14-host-stays-up` records them.

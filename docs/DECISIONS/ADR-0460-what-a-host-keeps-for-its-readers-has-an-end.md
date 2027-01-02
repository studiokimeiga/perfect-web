# ADR-0460: what a host keeps for its readers has an end

Status: accepted, 2026-12-27. What was run is under "Tests". Amends ADR-0121 (what a session's commands leave), ADR-0127
(queries' answers), ADR-0151 (a document's last attempt), ADR-0305 (how long a command
waits for the one before it), ADR-0260 (uploads), ADR-0277
(materializations), ADR-0446 (a host that stays up) and ADR-0447 (the machine). Builds on
ADR-0173, ADR-0177, ADR-0304, ADR-0325, ADR-0381 and ADR-0443.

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

### A command that waits for the one before it

A page's command names the one its page sent before it, and waits for it (ADR-0305): two
seconds where it is not here, and for as long as it ran where it was. A request holds its
connection as it waits, so that needs an end too.

| | value | why |
|---|---|---|
| A command that names itself, or whose names lead back to it | answered early at once | it would wait for itself. No page sends one: each names an earlier |
| The wait for one that is here | 10 s, from when it began | its page gives a send as long (`sendDeadline`, ADR-0381), and then sends it again once those before it are answered: no one is left to hear a later answer |
| Commands of all that wait so at once | a sixteenth of the connections (128 of 2,048), half of all that may be under way | those they wait for need the other half |

- **Answered early is what ADR-0305 has**: 409, nothing was run, and the page sends the
  command again when those before it are answered, naming none. A press is late by that
  and is not lost. One past the number that may wait is answered so too, and `busy` with
  it (below).
- One whose fate others wait for is not let go of before they hear it.
- **A client that hangs up does not end its command's wait.** A command is run though its
  page has gone (ADR-0268), so that the connection is lost says nothing of whether it is
  wanted. The ten seconds are the bound.

### Commands under way

A command that names none before it waits too: for the first of two sendings of one
interaction, for its session's turn, and for its turn on the program's tables, of which a
host runs one command at a time. Those waits have no time of their own, and a command is
run though its page has gone, so a client that hung up left its command in the line, and
the proxy counted it no more. The line had no end but the host's last connection.

| | value | why |
|---|---|---|
| Commands under way of all | an eighth of the connections (256 of 2,048), and one at least | from before its session is looked up until its answer is written: whatever it waits for |
| Commands under way of one session | 16 | a page sends one for each press, and few readers have sixteen unanswered; a sixteenth of the host's |

- **One past them is answered 409, `early` and `busy`, before anything is done for it.** So
  that sending surely did not run. (One before it, that the page had given up on, may have:
  "A press sent again" keeps that from counting twice.) The 503 that the host's other bounds answer would not do: a page
  takes that for a press that failed.
- **Its page sends it again by itself**, once those it sent before are answered and after a
  pause: up to one, two and four seconds, drawn at random, so that the pages that were
  refused together do not come back together. Refused a fourth time, the press fails as
  one that could not be sent, and its reader is told so, or, where an earlier sending of
  it had no answer, that it may have gone through ("A press sent again"). While it is sent again the page
  shows it as pressed. A page that is left meanwhile sends nothing more, and that press is
  lost.
- One place holds a command from its first wait to its answer. So one that has waited for
  its turn is never refused after it.

**What each kind may take of a host's 2,048 connections, and what is left:**

| | of all | at most |
|---|---|---|
| Pages' streams (ADR-0446) | three quarters | 1,536 |
| Commands under way | an eighth | 256, of which 128 wait for the one before them |
| Left | an eighth | 256, near enough: for pages, reads, files, sign-ins and uploads, of which uploads take 64 at most |

- **It is not strict.** A command's place comes back with its answer, and its connection is
  open for as long after that as it takes to tell other readers of the change. So while
  many are told, fewer than 256 are left. The place is not held until they are: readers who
  are slow to be told would then keep others' commands out.
- That holds for requests that have come whole, which behind the machine's proxy each has,
  but for uploads. A host that is asked with no proxy between has two things more in what
  is left: requests whose head or body is still coming, ten seconds at most each, and
  connections kept idle, of which there are 256 at most and none is kept while more than
  256 are open in all (ADR-0446). The proxy keeps none.
- Pages and reads have no number of their own. One whose reader hung up is finished, as a
  command is. Many slow ones at once can take all that is left.

**What several addresses together can still do.** The proxy lets an address send 50
commands a second, and 500 at once at first. While the tables keep up, those are answered
as they come. Where commits are slow, one address can fill the 256, from sessions that cost
nothing to make, until those in the line have run, and several can keep them full. Other
readers' presses are then told to come again, and fail where that lasts past some seven
seconds. Their pages, reads and streams go on, which is what the bound is for. Six
addresses fill the streams, as before.

The host's other waits with no time of their own that a request can come to: for a query's
answer or a materialization that another request is making, for a session's turn at a
document's third reading, and for a streamed part whose query declares no time. Each is for
work that is under way, and none for what another request may send. PostgreSQL's locks are
waited for 5 s, and each call of the program's code has 50 million instructions. How long
such a thing takes in all has no bound of its own.

### A press sent again

A page that gives up on a command after ten seconds sends it again where the command's
`retry` says so, and also where it had named one before it: it takes it to have waited all
that time (ADR-0381). It may have run for the last two of them. `retry` is written beside
`idempotent_by` alone (PW0312), but the second case asked nothing of the command, and one
that declares no `idempotent_by` was run each time it came: a press could count twice.

- **The host runs a press once, whatever its command declares.** What has an interaction
  is kept by it, as ADR-0121 and ADR-0325 have it: sent again while the first runs, it
  waits for what that one answers; sent again later, it is answered from memory, or from
  the record that the commit wrote, on another host too. Under the same interaction with
  other arguments it is refused.
- What comes with no interaction, which no page sends, runs as it is written, each time.
- It costs such a command a record for a day, and the read of one.
- One that committed nothing leaves no record, as before: past the host's memory of it, it
  runs again.
- **A reader is told what is known.** A press that is given up on after a sending that had
  no answer may have run, and one made anew is another. It was told that it "could not be
  sent" and to try again. It is now told: "No answer came, so this may have gone through.
  Look before trying again." One such sending is enough, and so is one whose answer broke
  off. So is one whose later sending the host refused.
- **"This could not be sent" is for what surely did not run**: each sending of it began with
  the browser saying that it had no network, or the host was too busy for it each time. The
  browser is asked as a sending begins, and not once it has failed: the drop that loses an
  answer takes the network away too. A browser that says it has a network may still reach no
  host, so a press that never left can read as one that may have.
- **An answer that it kept nothing speaks for that sending alone.** The one before it may
  have reached another host, which held the session for longer than this one waits (nine
  seconds, ADR-0397), and commits after. So a press answered so, where a sending before it had
  no answer, may have gone through too. An error that the command declares is told as it is.
- **Where the host itself does not know** (`outcome: "unknown"`), its page said "This did not
  work. Try again." It now says: "It is not known whether this went through. Look before
  trying again." A reader whose session changed after the command had run is told to look too,
  and one whose session changed before it is told, as before, to reload.

### An answer that is known

- **An answer from a record waits for no other press of its session.** Before it the host
  reads the session's pages again, in the session's turn, so that they show what the press
  did (ADR-0397). Another tab's press can have that turn for as long as it runs. Where one
  does, the answer is given at once, and the pages are read once that one has ended: by its
  own connection, when it has answered, or by the listener to the other hosts, which wakes
  each second whatever it hears. No other session's telling waits for it meanwhile. It is noted that they are owed it, and not left to
  what the other host said of its commit, as nothing is said to a host of its own commit
  whose answer it lost. The page may show for that long what it showed before the press.

### What is kept of a press

So every command's commit writes a record (ADR-0325). It held the press's arguments, and
its reader's id, handle and name, as text: a note deleted a minute later was there still.

| | value | why |
|---|---|---|
| Of what was sent | a SHA-256 of it and the record's key | it is compared, and never read. Bound to the key, one text sent twice is not seen to be one |
| Of what was answered | the answer, readable | it is what the press sent again is answered |
| Kept | a day, and a minute or so | ADR-0325's |
| Forgotten | each minute, 10,000 at most, and at once again where that many were | until now only as another command committed, so a quiet site kept them |
| Counted, and looked through for text | once an hour, 1,000 at a time and 10,000 at most each ten seconds, from where the last ended | it reads each of them |
| Told in the log | past 250,000 records, once an hour | three presses a second for a day |

- **The answer can hold what a command returns of its reader's**, and is as readable to who
  reads the database as the program's tables are. The nightly copies hold it for as long as
  they are kept, the last 14 of them, and whatever the records of an earlier build held too.
- **A digest hides nothing that can be guessed.** Who has the table can try short arguments,
  a number or a yes, against it. A key would stop that, and each host and each release would
  have to have the same one.
- **Records that hold the text** are compared by the digest of it, so that a press made
  before this release is neither run twice nor refused, and the text is replaced by that
  digest from the start on, at some 60,000 records a minute. No migration: a host of the
  release before may still be writing them, and those are found within the hour. Such a host refuses a press that this one recorded, and does not
  run it.
- **None is let go of before its day**, however many there are: its press could run twice.
  How many there were when last counted is `records` at the development host's `/metrics`, beside `kept`, and
  in that line of the log. Neither names anything.
- On a program's tables a commit forgets none any longer. A row that the sweep removed as a
  command ran would have refused that command's commit. In memory, and in the two adapters
  written by hand, a commit does as before.

### A request that says it has a body

- **A GET or a HEAD that says so is refused** (400) and its connection closed, before a
  byte of the body is waited for. None is served here that has one.
- Any other's is read for ten seconds at most, as before, and up to 64 KiB.
- **The proxy passes a request on once all of it is there**, and 64 KiB at most. A body that
  does not come holds a connection of nginx's, which has 8,192, and none of the host's. Only
  `/uploads/` is passed on as it comes, since the host reads that at a pace of its own.

### An outcome that is not known

A commit was sent, and its answer was lost with the connection. Its command must not run
again, so its outcome is kept, and is let go of by neither bound above.

- **Every ten seconds the host asks whether that commit wrote its record** (ADR-0325),
  for 16 at once. Where it did, the outcome is known: the record answers the command
  sent again, as it does every other's, and what was kept in memory goes. Never while
  its session sends a command, which may have looked for the record before there was one.
- **A press that kept nothing here is let go of with no record too.** Each of its runs met
  another's work and was rolled back, and then the records could not be read, which say
  whether the same press committed on another host (ADR-0397). Its page is told that the
  outcome is not known. Once the records can be read, no run of this host's can still commit.
  Another host's can, and nothing is lost by it: sent here again, the press finds that
  commit's record, or waits for that host's turn on the session and finds it then. Of two
  commits only one can write the interaction's record, so only one stands. One that waited
  may still read what the other left and answer an error its command declares, `NotFound` of
  a row the same press removed: where nothing conflicted the record is not asked again
  (ADR-0397), so its reader is told wrongly, and nothing is done twice. It was held until
  the host stopped, with nothing that could settle it.
- **One sent to its commit, with no record, is kept as long as the host runs.** That there is none proves
  nothing: the database may be at that commit still. Run again, the command could take
  effect twice.
- **There are few of those.** On a program's tables a host has one command in its
  transaction at a time, and every refusal the database answers is known as one. So one
  is made each time the connection is lost between a `COMMIT` and its answer, and at most
  one: by a database that stops or a network that fails, and not by what a reader sends.
  Each is some hundred bytes.

### The answers of queries

A public query's answer was kept for each of the arguments it was asked with, and those
come from an address. A private one went with its session's last page, or its commands.

| | value | why |
|---|---|---|
| Answers kept at most | 16,384 | as many as sessions, and more than a small program's pages ask for |
| Bytes of them at most | 64 MiB | a thirtieth of the smallest machine, as for commands |
| The largest that is kept | 8 MiB | an eighth: it would put out many others |
| A private one, of a session with no page that sent no command | 60 s after its last use | nothing says when such a session left |

- **Past the most the least recently used go**, until an eighth is free. One that a
  reader is reading stays, and a request under way is no answer yet, and is not touched:
  all who wait for it get what it answers.
- **An answer that went is asked of its origin again.** None is served stale for it. What
  tells a page of a change is kept by resource and by document, and not with the answer:
  a page is told whether or not what it read is still kept, and a reader whose snapshot
  is older than a change still reads alone.
- The instant an answer holds until (ADR-0304) is kept as long as the answer, or as
  someone reads it.
- A query with `fallback last_known_good` has none to fall back on once its answer went.

### Materializations

One was kept for each of the arguments too, and every change looked through all of them.
16,384 now, and 32 MiB, looked for each second: a page may be read with the tables held
that say which are in use. The least recently used go, and are made again where they are
asked for. **One that an open page reads stays**, however many those are, since a page is
told of a change by its materialization being kept. So does one that is being made.

### Documents held for their pages

- A document whose page has not subscribed is held for 60 s, and no longer 120. A page
  subscribes as its runtime starts.
- As many wait as the host takes connections (2,048), and as many are kept for pages that
  subscribed and ask no more. The oldest goes. If its page is there, it is told to read
  itself again where it stands (ADR-0443, ADR-0445).
- One that is being rendered or asked for is neither counted nor let go of.
- **What they show is bounded in bytes too**: 64 MiB of those that wait, and 64 MiB of those
  whose pages ask no more, with what each address named. A thirtieth each of the smallest
  machine, of whose 1,945 MiB `MemoryMax` leaves the host 1,654. The oldest go. The latest
  stays however large, or no page that large could ever subscribe. It is counted near
  enough, from the texts and values and what holds them, and not from the allocator.
- What the pages that ask now show is bounded by their connections alone: 1,536 streams, of
  pages as large as the program makes them.

### Uploads

| | value | why |
|---|---|---|
| Whole within | 30 s, and 1 s for each 32 KiB; 10 minutes at most | a poor mobile connection's pace: 5 MB have three minutes |
| Sent at once by one user | 4 | a form sends one |
| Sent at once by all | 64, and 128 MiB | each is read into memory whole; the largest there may be is 100 MB |

An upload is counted against its user's hour before its body is read, as large as it says
it is, and at most as an image may be. One that is refused is given back. Until now the
hour was asked for once the body was read. One that is late is told so (408).

**What has come of it says how long the rest may take**, at that same pace, and not what
its sender says it holds: one that sends nothing ends after half a minute, and no longer
after ten. A stall of more than half a minute early on ends an upload that would have come
in time. And the proxy lets one address send 16 at once, a quarter of all: a user is a
session where no one has signed in, and those cost nothing to make. Four addresses that
send at just that pace can still hold every place, and one or two the 128 MiB, for as long
as the size they said takes.

### Each reader's share, at the proxy

ADR-0446 left a bound for each address to the proxy, and the proxy had none.

| of one address | at once | a second | in a burst |
|---|---|---|---|
| everything | 512 | 100 | 1,000 |
| `/stream` | 256 | 50 | 500 |
| `/command/` | (in the 512) | 50 | 500 |
| `/sign-in`, `/sign-up` | (in the 512) | 2 | 200 |
| what a page runs and is drawn with | 256 | 500 | 5,000 |
| `/uploads/` | (in the 512), 16 of them sent | (in the 100) | (in the 1,000) |

- They are for a few hundred readers behind one address: a school, an office. A host takes
  1,536 streams, so one address has a sixth of them. All that one address may have under
  way is 768, three eighths of what the host takes. A command that was given up on is not
  among them, and is bounded above.
- Past one the answer is 429. A page asks for its stream again after a pause. A press that
  is refused is not sent again by itself, and its reader is told that it failed. **A page
  that reads itself again takes a 429 as it takes a 502** (ADR-0443): it asks again, and
  stays. It was loaded, and a second 429 left the proxy's own page in its place.
- **A page's files have a share of their own**: the runtime, its table of handlers, what was
  compiled for the page, and scripts, styles, Wasm and fonts beside it. One that is refused
  leaves a page that does nothing, and a page may ask for twenty as it opens, so two hundred
  readers who open one at once were past the thousand. They are the build's, short reads
  that a browser keeps for as long as the build is the same, so five thousand may come at
  once and still few are under way at a time. A program's page whose own path
  is one part and ends as a file's does is held to that larger share.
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

- **An outcome with no record, settled.** A row put under the interaction's key would wait
  for the lost commit to end, and say for good which came first. It is a change to the
  database adapter, for a number that stays small.
- **The two adapters written by hand** (`PW_FEED_DATABASE_URL`, `PW_STORE_DATABASE_URL`)
  do not tell a commit the database refused from one it did not answer, so there an
  outcome is not known after a refusal too: where another host's commit is in conflict, or
  a session ends as its command does, and that number has no bound. **So a production host
  does not start where either is set** (ADR-0396's refusals), and says to use
  `PW_TABLES_DATABASE_URL`: the program's tables (ADR-0457) have the adapter that tells
  them apart. `deploy/machine/setup.sh` refuses both names too, as it is run and in the
  machine's settings. Neither says an address. Development hosts, tests and measurements
  keep both adapters. What follows from it: a program on the feed's or the store's data
  written by hand, and one that schedules runs and declares no tables, has no production
  deployment. One that declares none and signs its readers in starts, and its sessions and
  its commands' records end with the process: that was what `PW_STORE_DATABASE_URL` kept
  for it.
- **A command that panics** leaves an outcome that is not known, and is a defect.
- **Many commands at once, past the most.** At more than about 500 sessions' first
  commands a second, one that committed nothing may be let go of before its page stops
  sending it, and run again.
- **Many addresses.** Six fill the host's streams. That is Cloudflare's to stop.
- **An address asked with ever new arguments** puts out what others asked for, and the
  origin is asked again. That costs time, and the proxy's share holds each address to it.
- **The store's menus**, as its open pages show them, are kept for each store there is. A
  page of a store that does not exist renders none.
- **What is refused at the proxy is in no log**, so that no one can fill the disk with it.
- **A copy that holds what only a superuser may make**, as some extensions, is not put
  back. Nothing here makes one, and it says that nothing has changed.

## To revisit

- The proxy's shares, once real readers have been counted.
- The 60 s, if pages on slow connections are seen to read themselves again.
- The 64 MiB of answers, once a program's are seen to be asked for again too often: the
  host's `kept` counts them.

## Tests

- A command's waits, and how many are under way: `order::tests`, `tests::under_way`, whose
  clients hang up, `e2e/command-order.spec.mjs` in three engines, and `tests/production.rs`
  over HTTP, whose clients wait 8 s and so fail where an answer takes the ten. A press sent
  again while the first runs and once it has committed, with `idempotent_by` and without, in
  memory and on PostgreSQL: `tests::sent_again`, which without this decision counts two for
  the command that declares nothing. What a reader is told of a press that may have run:
  `e2e/command-order.spec.mjs` and `e2e/command-deadline.spec.mjs`. A GET with a body: `tests/production.rs`. Their controls
  are in `scripts/command_order_mutations.py`: 57 of 57 found, 2026-12-30
  (`just e14-command-order`, `docs/evidence/E14/command-order.txt`).
- What a record holds, one that holds the text, and that they are forgotten where no press
  comes: `tests::records_kept`, on PostgreSQL and in memory, and `records::tests`. What a pass
  reads of 100,000 of them, by EXPLAIN: 2 pages in a minute that finds none past its day, and
  1,010 for 1,000 of a lap (`runtime/pw-table-postgres/src/platform.rs`). With controls in
  `scripts/interactions_mutations.py`: 25 of
  25 found, 2026-12-28 (`just e14-interactions`, `docs/evidence/E14/interactions.txt`).
- A 429 as a page reads itself again: `e2e/read-again.spec.mjs`, with a control in
  `scripts/read_again_mutations.py`: three engines, and the control found, 2026-12-27. That
  script's others were not run again.
- `tests::kept_bounded`, `visits::tests`, two of `materializations::tests`, seven of
  `uploads::tests`, `runtime/pw-resource/tests/kept.rs` and
  `a_trace_keeps_its_latest_events`, with `scripts/kept_bounded_mutations.py`:
  92 of its 92 controls found, 2026-12-28 (`just e14-kept-bounded`,
  `docs/evidence/E14/kept-bounded.txt`).
- `scripts/tests/test_machine_scripts.py`, with `scripts/machine_limits_mutations.py`: run,
  2026-12-27. They read what `nginx.conf` says, play `pg_restore`, and run `setup.sh` as
  far as the first package it would install.
- That a production host is refused the adapters written by hand, and starts with its
  tables' database: `tests::production_host` and `tests/production.rs`, with four new controls
  in `scripts/production_host_mutations.py`, whose 111 were all found, 2026-12-27.
- That nginx holds to it, and that a copy is put back by `pleris`, `deploy/try-machine.sh`
  tries on a machine of GitHub's, with a page's files
  asked for by two hundred at once, two hundred requests whose bodies do not come, and four
  hundred presses that are given up on while their table is held: run, 2027-01-02. The host
  held 256 of the four hundred, as many as it may, and each ended in its turn.

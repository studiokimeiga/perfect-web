# ADR-0447: one machine, set up by a script and released to by a commit

Status: accepted under the owner's delegation of 2026-10-02. Date: 2026-12-25.
Milestone: E14, L6, the third part of three. Builds on ADR-0396 (a production
host), ADR-0446 (a host that stays up) and ADR-0429 (`pw build --dist`). It takes
from `wip/deploy` (2026-11-02) what still held, and drops the rest.

## Context

- **Nothing put the host on a machine.** ADR-0396 says where it will run: one
  small Linux server, with PostgreSQL on it and Cloudflare in front.
- **`wip/deploy` had a recipe that no machine had run.** Its proxy and its database
  came from two software sources that are not Ubuntu's, since the Ubuntu of the
  time had neither at the version wanted.
- **The first reader of a new dictionary got an error page.** kiokun.com's search
  index is built from its data, 4 seconds for 55 MB, and it was built as the
  first page asked for it. Every page asked for meanwhile failed too.

## Decision

1. **Ubuntu 26.04, and nothing on it that is not Ubuntu's own**: nginx, and
   PostgreSQL 18 where the program keeps something. Both are in the archive that
   gets security updates, and the machine takes them each night by itself. A new
   kernel waits for a restart, which is the owner's.
2. **A release is one file, made of one commit** (`deploy/package.sh`): the host,
   the program built for production, and the scripts that set a machine up for
   them. One build packs to the same file each time. That two builds of a commit are
   the same is not tried.
3. **`setup.sh` makes a machine ready**, and run again changes only what differs. It
   makes the key that signs sessions there, where root alone reads it. The program
   reaches its database by its socket, as its own user, so there is no password.
   Given another domain, it moves the program there, and where it is stopped midway,
   the next run does what is left.
4. **`pleris-switch` puts a release in place** and restarts the service. If the
   release ends, or does not say that it serves within two minutes, the last that
   served is put back, and what the new one said is shown. So it is where the switch
   is stopped midway. All that needs room on the disk is written before anything
   changes. The last three that served stay, and any of them is put back by its
   commit; one that never served is not kept. The one that runs and says that it
   serves counts as the last that did, whatever was written.
5. **Only Cloudflare is answered**, on port 443, and only for the program's own
   name: it shows a certificate, and whoever has none is refused. Another name never
   reaches the program: a connection that opens with it is answered nothing, and a
   request that names it after is answered 421, misdirected. Neither the host's port
   nor the database's is open to the network.
6. **The proxy keeps no log of what was asked.** The host logs each request by its
   route (ADR-0446), and nginx's own lines would hold the address. Of what failed
   (5xx) it logs when, its status and the host's, and how long it took, and nothing
   else. It packs nothing either,
   and asks nothing twice: what was not answered may have been a press.
   It takes an answer whole, however slow its reader is, but for one that the host
   says as it comes, which says so (`x-accel-buffering: no`). And it takes more
   connections than the host does, so that it is the host that is full first, and
   keeps room for a press.
7. **The service may do little**: its own user, no capability, a file system it
   cannot write but for its own two folders, and the memory a machine of 2 GiB can
   spare. One that ends is started again, after 2 seconds and later 15, and is never
   given up.
8. **A copy of the database is made each night**, read back whole before it counts
   as one, and fourteen are kept. One that fails leaves nothing behind, and none is
   begun where it would leave the database less than 1 GiB. Putting one back needs
   the program stopped, and as much room as what is there takes. It keeps that under
   another name, and where it cannot be done changes nothing. The step that puts it
   in place is not stopped midway, so what is said after it is so.
9. **A production host works out what its data needs before it listens**: the
   dictionary has its search index before its first reader. Where there is nothing
   to make it of, the host does not start. What one that was ended midway left is
   cleared first.
10. **All of it is tried on a real machine.** `.github/workflows/machine.yml` takes
    one of GitHub's Ubuntu 26.04 machines, sets it up, and puts a program on it that
    keeps something. It then releases again, releases one that does not start and one
    that never says it serves, goes back, ends the host, and puts a copy back.
    kiokun.com's program is started with what a machine of 2 GiB and one processor
    would give it, on as many rows to search as kiokun.com has, and 28 entries. What
    cannot be brought about there, as a full disk at a given step, or takes long, as
    the two minutes, `scripts/tests/test_machine_scripts.py` tries with the
    machine's programs played.
11. **Nothing here reaches a machine by itself.** The workflow makes a release only
    when it is asked for by hand, and the owner puts it on the machine
    (`deploy/README.md`).

## Why not

- **A container.** One more system to update, for one program on one machine. What it
  would confine, the service manager confines.
- **Caddy**, which gets its own certificate. Ubuntu does not keep it up to date, and
  behind Cloudflare a certificate of Cloudflare's own lasts 15 years.
- **Cloudflare's tunnel**, which needs no open port. It is a program from another
  source that runs beside the host, and cannot be tried without an account.
- **Building on the machine.** A compiler needs more memory than the program does.
- **Two hosts, and a switch between them with nothing missed.** kiokun.com's takes
  over a gigabyte as it starts, so it would need a machine twice the size. Pages that
  are open wait and ask again (ADR-0443, ADR-0444).

## Limits

- **For a few seconds at each release nothing answers**, and Cloudflare says so to
  whoever asks then.
- **A release goes back only over data it can read.** A host applies the changes to
  its database that it knows, and none is undone. So a change that the release
  before cannot read past is made in two releases.
- **The copies are on the same machine.** One that is elsewhere is the owner's to
  arrange, and so is a copy of the files a program is sent (`/var/lib/pleris`).
- **Data that is not there stops every release alike.** It is not in a release, so the
  one before does not start without it either.
- **A machine that goes off during a switch comes back with the release that was being
  tried.** Where it does not serve, the next switch goes back from it to the last
  that did.
- **A release that needs its machine set up otherwise may not serve before that.**
  `pleris-switch` says so first, and its owner runs the release's `setup.sh`.
- **A copy larger than the database that is there may not have the room that was
  looked for.** Putting it back then fails, and changes nothing.
- **Any site behind Cloudflare shows the same certificate.** It proves that Cloudflare
  asks, and not for whom: some of its customers may name another's site. A
  certificate of the owner's own, for its zone, closes this (`deploy/README.md`).
- **Nothing tells the owner that a night's copy failed**, or that the host is down.
- **A body sent with no length is refused** (501). A browser says the length of what a
  page sends. Whether Cloudflare always passes it on is not known.
- **A slow reader of a page whose parts follow it holds its place in the host**, up to
  the host's own bound (ADR-0446).
- One program for each machine.

## Acceptance

- `deploy/try-machine.sh`, on Ubuntu 26.04 by `.github/workflows/machine.yml`: 1 to 8
  above, but for the night, the kernel, and Cloudflare itself, which is played.
- `scripts/tests/test_machine_scripts.py`, 24 tests: a full disk, a switch that is
  stopped or killed, releases that fail in a row, a record that is lost, copies that
  fail, one that is stopped as it is put in place.
- Not tried: the pauses before a host that ends is started again, and a machine whose
  power goes.
- `tests/production.rs`: a dictionary with no search data does not start, and one with
  it has its index before it listens, and what was left half made is gone.
- `scripts/host_packaging_mutations.py`: 7 planted faults in the host.
  `just e14-host-packaging` records these and the scripts' tests in
  `docs/evidence/E14/host-packaging.txt`.

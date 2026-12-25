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
   gets security updates, and the machine takes them each night by itself.
2. **A release is one file, made of one commit** (`deploy/package.sh`): the host,
   the program built for production, and the scripts that set a machine up for
   them. The same commit packs to the same files.
3. **`setup.sh` makes a machine ready**, and run again changes only what differs. It
   makes the key that signs sessions there, where root alone reads it. The program
   reaches its database by its socket, as its own user, so there is no password.
4. **`pleris-switch` puts a release in place** and restarts the service. If the
   release does not say that it serves within a minute, the one before is put back,
   and what the new one said is shown. The last three stay, and any of them is put
   back by its commit.
5. **Only Cloudflare is answered**, on port 443, and only for the program's own
   name: it shows a certificate, and whoever has none is refused. Neither the host's
   port nor the database's is open to the network.
6. **The proxy keeps no log of what was asked.** The host logs each request by its
   route (ADR-0446), and nginx's own lines would hold the address. It packs nothing
   either, and asks nothing twice: what was not answered may have been a press.
7. **The service may do little**: its own user, no capability, a file system it
   cannot write but for its own two folders, and the memory a machine of 2 GiB can
   spare.
8. **A copy of the database is made each night**, read back whole before it counts
   as one, and fourteen are kept. Putting one back needs the program stopped, and
   keeps what was there under another name.
9. **A production host works out what its data needs before it listens**: the
   dictionary has its search index before its first reader. Where there is nothing
   to make it of, the host does not start, and the release before stays.
10. **All of it is tried on a real machine.** `.github/workflows/machine.yml` takes
    one of GitHub's Ubuntu 26.04 machines, sets it up, and puts a program on it that
    keeps something. It then releases again, releases one that does not start, goes
    back, ends the host, and puts a copy back. kiokun.com's program is started with
    what a machine of 2 GiB would give it.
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
- Any site behind Cloudflare shows the same certificate. It proves that Cloudflare
  asks, and the name asked for says for whom.
- One program for each machine.

## Acceptance

- `deploy/try-machine.sh`, on Ubuntu 26.04 by `.github/workflows/machine.yml`: each of
  1 to 9 above.
- `tests/production.rs`: a dictionary with no search data does not start, and one with
  it has its index before it listens.

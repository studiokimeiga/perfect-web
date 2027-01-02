# Putting a Pleris program on a machine

How one is set up, released to and brought back (ADR-0447). Each step is the
owner's: nothing in this repository reaches a machine by itself.

## Once

1. **A machine**: Ubuntu 26.04 LTS, x86_64, 2 GiB of memory or more, reached by
   SSH with a key.
2. **Cloudflare**, for the domain:
   - a DNS record for the name, proxied, that points to the machine;
   - SSL/TLS: "Full (strict)", "Always Use HTTPS", and "Authenticated Origin
     Pulls" on;
   - an origin certificate for the name;
   - a certificate of your own for "Authenticated Origin Pulls", made for the zone
     and given to Cloudflare (its API: `origin_tls_client_auth`), in place of the
     one that all of its customers share;
   - "Remove visitor IP headers" off, as it is at first: the proxy's limits are for
     each address that `CF-Connecting-IP` names;
   - whatever rewrites a page off: Rocket Loader, Email Address Obfuscation, and
     the script that Web Analytics adds;
   - while it is a preview, a rule that adds `X-Robots-Tag: noindex`.
3. **A release**: run the workflow "Machine" on `master`, download what it made,
   and compare its SHA-256 with the one in the run's summary.
4. **On the machine**, as root, with the release in `kiokun.tar.gz`:

   ```sh
   mkdir release && tar -xzf kiokun.tar.gz -C release
   release/machine/setup.sh preview.example.com
   ```

   A program that keeps something is given its database here:
   `--database PW_TABLES_DATABASE_URL`. Rows that it begins with are a JSON file named
   by `PW_TABLES_FIRST_ROWS` in `settings.env`: they go in at the first start that names
   one, and the setting is then taken out (ADR-0456).
5. **The certificates**, in `/etc/pleris/tls`: the origin certificate as
   `site.pem` and its key as `site.key`, and as `front.pem` the certificate that
   signs what your zone shows ("Authenticated Origin Pulls", step 2). Then
   `nginx -t && systemctl restart nginx`. **The zone's own is required, not a
   choice** (ADR-0460): the proxy limits each reader by an address that it takes
   Cloudflare's word for, and with the certificate that Cloudflare shares among its
   customers, another customer's zone can ask this machine too, by that zone's rules
   and not by yours.
6. **kiokun.com's data**, in `/srv/kiokun`: `output_dictionary/`,
   `output_search_index.csv` beside it, and from its app
   `src/lib/japanese-labels.json`, `src/lib/generated/search-aliases.json` and
   `static/game_data/component_glosses.json`, under `app/`. In
   `/etc/pleris/settings.env`:

   ```sh
   KIOKUN_DATA=/srv/kiokun/output_dictionary
   KIOKUN_APP=/srv/kiokun/app
   KIOKUN_CACHE=/var/cache/pleris
   ```

   Anyone on the machine can read that file. A secret goes in `secrets.env`
   beside it, which root alone reads.
7. **Where readers sign in** (a program with accounts), register the deployment at
   its OpenID provider. For Google that is an OAuth client of the type "Web
   application", whose one redirect URI is `https://DOMAIN/sign-in/callback`. In
   `settings.env`, in place of `PW_IDENTITY=none`:

   ```sh
   PW_IDENTITY=oidc
   PW_OIDC_ISSUER=https://accounts.google.com
   PW_OIDC_CLIENT_ID=…
   ```

   And in `secrets.env`, `PW_OIDC_CLIENT_SECRET=…`. Where the
   provider cannot be reached as the host starts, the log says so.

## Each release

```sh
pleris-switch kiokun.tar.gz
```

It says that the release serves, or why it does not, and then the last that
served is back. To go back later, name its commit: `cat /opt/pleris/served` holds
the three that are kept, the one that runs last. Then `pleris-switch COMMIT`.

Where it says that the release sets a machine up otherwise, unpack it as in step 4,
run its `machine/setup.sh` with the domain, and then `pleris-switch` with the file
again. A release that needs this may not serve before.

`/opt/pleris/machine/setup.sh` with another domain moves the program to that name:
put its certificate in place first. Where it stops midway, run it again.

## What only its operator does

A program says what that is, in its commands `invoked_by Operator` (ADR-0454). One
is asked for on the machine, as root, each argument in JSON:

```sh
pleris-operate store.app.restock '"espresso"' 12
```

It prints what the command answered, and ends with 0 where it committed. Where it
says that it may have committed, ask again as it says, with `--name`: it commits
once. A command that the program does not have is answered with those it has.

## When something is wrong

| | |
|---|---|
| What it says | `journalctl -u pleris -n 100` |
| Whether it serves | `curl http://127.0.0.1:8080/_pw/health` |
| A copy of the database now | `systemctl start pleris-backup` |
| Whether the nightly copies are made | `systemctl status pleris-backup`, `ls -l /var/backups/pleris` |
| One put back | `systemctl stop pleris`, `pleris-backup --restore FILE`, `systemctl start pleris` |
| Why no one can sign in | `journalctl -u pleris \| grep sign-in` |
| What the proxy got no answer to | `/var/log/nginx/pleris.log`, `systemctl status nginx` |
| Readers are answered 429 | they share an address, and are past what `nginx.conf` allows one: its limits, each with what it is for, are at the top and in its `location`s |
| The machine went off during a switch | whether it serves; where not, `pleris-switch COMMIT`, of the last in `/opt/pleris/served` |

The copies are in `/var/backups/pleris`, on the same machine. Keep some elsewhere.
Fourteen are kept, whoever asked for them, and nothing says so where one fails: look
now and then.

## Now and then

- **What was there before a copy was put back** is kept as a database of its own.
  `sudo -u postgres psql -l` lists them, and
  `sudo -u postgres dropdb pleris_until_...` takes one away.
- **Each dictionary leaves its search index** in `/var/cache/pleris`. All but the
  newest `kiokun-search-v2-*` may go.
- **Updates come each night, but a new kernel waits for a restart.**
  `/var/run/reboot-required` is there when one does: `reboot`, and the program comes
  back by itself.

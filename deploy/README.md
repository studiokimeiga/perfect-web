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
   `--database PW_TABLES_DATABASE_URL`.
5. **The certificates**, in `/etc/pleris/tls`: the origin certificate as
   `site.pem` and its key as `site.key`, and Cloudflare's "Authenticated Origin
   Pull" certificate as `front.pem`. Then `systemctl restart nginx`.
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

## Each release

```sh
pleris-switch kiokun.tar.gz
```

It says that the release serves, or why it does not, and then the one before is
back. To go back later, name its commit: `ls -t /opt/pleris/releases`, then
`pleris-switch COMMIT`.

## When something is wrong

| | |
|---|---|
| What it says | `journalctl -u pleris -n 100` |
| Whether it serves | `curl http://127.0.0.1:8080/_pw/health` |
| A copy of the database now | `systemctl start pleris-backup` |
| One put back | `systemctl stop pleris`, `pleris-backup --restore FILE`, `systemctl start pleris` |

The copies are in `/var/backups/pleris`, on the same machine. Keep some elsewhere.

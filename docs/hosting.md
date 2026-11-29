# Putting it on the web

Status: written and tested as far as this workspace allows (2026-11-19). The Studio's lock and the
built Reader and Studio were run here on one port. The Docker images (Postgres, Caddy) could not be
pulled here, so `compose.prod.yaml` itself has not been run yet.

## What runs

One server answers everything:

- `/` the Reader
- `/studio/` the Studio, behind a password
- `/graphql` the API; without signing in, only the library (what readers see) can be read
- `/files/…` recordings and sketches

`compose.prod.yaml` runs three things: Postgres, the app, and Caddy, which answers on the web and
gets the HTTPS certificate by itself.

## Steps

1. Rent a small Linux server (1 GB of memory is enough) and install Docker on it.
2. Point the domain at it: an A record for `example.com` (or whichever) to the server's address.
3. On the server: `git clone git@github.com:fourthplaces/dotwork.git && cd dotwork`
4. `cp .env.example .env` and fill in `DOMAIN`, `STUDIO_PASSWORD` and `ANTHROPIC_API_KEY`.
5. `docker compose -f compose.prod.yaml up -d --build`

To update later: `git pull && docker compose -f compose.prod.yaml up -d --build`.

## The lock

- One author, one password: `STUDIO_PASSWORD`. Signing in lasts 30 days on that browser.
- Changing the password signs every browser out.
- Five wrong passwords in a minute and sign-in is refused until the minute passes.
- With `NODE_ENV=production` the server refuses to start without a password.
- On your own machine, leave `STUDIO_PASSWORD` empty and the Studio stays unlocked.

## Moving your pages to the server, and backups

Settings in the Studio has two buttons.

- **Download a backup** saves one zip file: `data.json` (folders, pages, pictures, history, settings)
  and the recordings and sketches they point to.
- **Restore from a backup** replaces everything in that Studio with what the file holds, after a
  confirmation. If the file is damaged or incomplete, nothing is changed.

To move from your Mac to the server: download a backup from the Studio on your Mac, open the
server's Studio, and restore it there. To keep a backup, download one now and then.

## Not done yet

- **Automatic backups.** Backups are made by hand. Nothing copies them elsewhere on a schedule.
- **Very large libraries.** A backup is built and read in memory, so it suits hundreds of megabytes,
  not many gigabytes.
- **Files are not locked.** Anyone with the exact address of a recording or sketch can fetch it,
  including a draft's. The addresses are not listed anywhere public.
- **Storage.** Recordings are on the server's disk. S3 or R2 is still a later step.

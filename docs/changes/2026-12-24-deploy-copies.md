# The deploys' copies of the database: made by the app's user, closed again, pulled by name

The security audit of 17 to 24 December 2026 read the deploy docs as an
attacker who has taken the app, or the whole box. The rollback, the
restore and the backups each gave them more than they had. Fixed here
first, in the docs alone: no code changed.

## Why

- **Root copied in a folder the app can write to.** The deploy made
  `db.prev/` and the rollback copied it back as root, in
  `/var/lib/app-prod`. `cp` follows a link standing where it writes, so a
  taken app could leave one there and have root write a file of its choice
  anywhere: root at the next rollback.
- **An old database brings back what was closed since.** A session signed
  out, a sign-in waiting for its code, a reset link already used: all open
  again after a rollback or a restore.
- **A taken box could empty the copies off it.** The pull took the whole
  folder and kept the newest seven by their time on disk: seven files with
  a later time, and every real one was deleted in one night.
- **One broken database stopped the backups of all.** The script ran under
  `set -e` in one loop, so the first failure ended the night.

## What changed

| Where | Change |
|---|---|
| Deploy, the line that makes `db.prev/` (`production.md`, `staging.md`, `dev-server.md`) | Made and filled by the app's user: `runuser -u app-prod -- sh -c 'umask 077 && …'`. Root only removes the old one |
| Rollback, the database line (the same three) | The app's user moves and copies; then the sessions, the waiting sign-ins and the mailed links' tokens are cleared with `sqlite3`. It checks first that `sqlite3` is there and that the app's user can read `db.prev/`, else `nothing changed` |
| Restore (`production.md`) | The archive waits in root's own folder (`/var/backups/app/restore.tar`), the app's user unpacks it, the same rows cleared before the start |
| `app-backup` (`production.md`) | Each database a run of its own; a failure is named, the others go on, the unit still ends red |
| The pull (`production.md`) | A key that reads one folder (`restrict,command="/usr/bin/rrsync -ro …"`); tonight's file asked for by its name, no file replaced, old ones deleted by the dates in their names; seven nights and the first of each month for a year |

The lines themselves are in `production.md`, "Deploy", "Rollback" and
"Backups".

## Gotchas

- **A `db.prev/` made by the old deploy line is root's:** the new rollback
  answers `nothing changed` until one deploy has run with the new line.
- **`sqlite3` must be on the box** for the rollback, as it already was for
  the backups.
- **Clear every row that opens an account,** not these alone: a project
  with other tokens (an invitation, a remembered browser, an API key) adds
  its own tables and columns.
- **A rollback undoes more than sessions:** a changed password, an admin
  taken off and a deleted account come back. The docs say to do them again.
- **`rrsync` comes with `rsync`** from Debian 11 and Ubuntu 22.04 on, not
  with Ubuntu 20.04's in `/usr/bin`.
- **The docs changed, not the box:** the backup script, the key and the
  pull are put in place by hand.

## Tests

Nothing in the suite runs a deploy. The lines were run in a throwaway
Ubuntu 22.04 container: a deploy, a rollback, an old `db.prev/` ("nothing
changed"), planted links (root's file untouched), a restore, an empty
archive ("nothing changed"), a night with one broken database (the other
still backed up, exit 1), and the pull against `rrsync` with planted files
of a later date (ignored). Not run: a real server, systemd, ssh with the
restricted key.

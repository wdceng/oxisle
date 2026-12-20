#!/usr/bin/env bash
# The scan's admin (security/README.md), run by shared CI's `cargo xtask
# scan` against the site `cargo xtask scan-site` started (SCAN_SITE): signed up
# through the form, made an admin in the database as the browser tests make
# theirs (e2e/src/accounts.rs, `make_admin`: the command line's task sends
# its mail from a job its process ends before), then signed in as a person
# is: the welcome mail's link pressed, the password, the mailed code. Prints
# its session cookie, `session=<value>`, which ZAP puts on every request;
# nothing where it could not sign in.

if ((BASH_VERSINFO[0] < 4)); then
  echo "security/sign-in.sh needs bash 4 or newer (Homebrew's), not $BASH_VERSION" >&2
  exit 2
fi
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"
own=${SCAN_SITE:?"SCAN_SITE, the site's address, is shared CI's scan's to give"}
web=8121
lane="$root/target/security"

admin=scan-admin@example.com
password=$(python3 -I -c 'import secrets; print(secrets.token_urlsafe(24))')
curl -s -o /dev/null -H "Origin: $own" --data-urlencode "name=Scan Admin" \
  --data-urlencode "email=$admin" --data-urlencode "password=$password" "$own/register"
if ! sqlite3 "$lane/app_e2e.sqlite" "UPDATE users SET role = 'admin' WHERE email = '$admin'" 2>"$lane/seed.log"; then
  echo "the admin could not be made; target/security/seed.log:" >&2
  cat "$lane/seed.log" >&2
  exit 1
fi

# The text of the newest mail to the admin whose subject holds $1, waited
# for a few seconds: the site sends it after its answer.
mail_text() {
  python3 -I -c '
import json, sys, time, urllib.request
base, to, subject = sys.argv[1:4]
for _ in range(20):
    listed = json.load(urllib.request.urlopen(base + "/api/v1/messages?limit=50"))
    for mail in listed.get("messages", []):
        if subject in mail.get("Subject", "") and any(a.get("Address") == to for a in mail.get("To", [])):
            print(json.load(urllib.request.urlopen(base + "/api/v1/message/" + mail["ID"]))["Text"])
            sys.exit(0)
    time.sleep(0.5)
sys.exit(1)
' "http://127.0.0.1:$web" "$admin" "$1"
}

jar="$lane/cookies.txt"
rm -f "$jar"
session=
token=$(mail_text "Welcome to" | grep -oE 'verify\?token=[^[:space:]&]+' | head -1 | cut -d= -f2) || true
if [[ -n $token ]]; then
  curl -s -o /dev/null -H "Origin: $own" --data-urlencode "token=$token" "$own/verify"
  curl -s -o /dev/null -c "$jar" -H "Origin: $own" --data-urlencode "email=$admin" \
    --data-urlencode "password=$password" "$own/login"
  code=$(mail_text "sign-in code" | grep -oE '[0-9]{6}' | head -1) || true
  if [[ -n $code ]]; then
    curl -s -o /dev/null -b "$jar" -c "$jar" -H "Origin: $own" --data-urlencode "code=$code" "$own/login/code"
    session=$(awk '$6 == "session" { print $7 }' "$jar")
  fi
fi
if [[ -z $session ]]; then
  echo "the admin could not be signed in (target/security/server.log, the Mailpit on $web)" >&2
  exit 1
fi
echo "session=$session"

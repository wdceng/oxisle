#!/usr/bin/env bash
# The site scanned, as a visitor's browser never would, by two scanners in
# Docker (the maintainer's go, 2026-12-01; security/README.md; as an
# islands app on this stack scans its own):
#
#   security/scan.sh
#
# A throwaway site, built, started and stopped as every browser lane's
# (e2e/lib/site.sh), on 5181 with its Mailpit on 1121 and 8121, between the
# lanes' ports (e2e/run.sh), its files in target/security/, bound on
# 127.0.0.1, where Docker reaches it at host.docker.internal (`localhost` is
# [::1] alone on the Mac, which Docker never reaches). An admin signed up
# through the form, made an admin in the database, and signed in as a
# person is, its mails read from the Mailpit; then ZAP's
# plan, security/zap.yaml (the signed-out forms by a second name, the
# admin's cookie kept off it, then the site signed in as the admin: its
# spiders, the passive rules and the active scan's attacks), and Nuclei's
# templates under security/nuclei.yaml, signed out, one after the other;
# their reports in target/security/ (zap.html, zap.json, nuclei.jsonl),
# read by a person. The run fails where a scanner wrote no report, where
# ZAP failed or met a rule its plan FAILs or a High, where the admin's
# session did not last the scan, where Nuclei failed, skipped the site or
# lost it on more than a few requests, where a signed-out form got no post
# from the scan, and where the site answered any request with a 5xx (its
# server.log, a line a request). Then our own forged posts, each with the
# answer it must get within 10 s, failing the run on any other. Its
# verdict is a `scan` line in the results log (ci/lib.sh), red with its
# exit where it stopped midway. E2E_BUILT=1 skips the build, a lane's way.

if ((BASH_VERSINFO[0] < 4)); then
  echo "security/scan.sh needs bash 4 or newer (Homebrew's), not $BASH_VERSION: run it from a login shell (zsh -l)" >&2
  exit 2
fi
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"
# Started by another path (`./scan.sh` from security/), started again by
# this one, so its command line names security/scan.sh and the lanes see
# it (`lanes_running`, e2e/lib/site.sh; as an islands app on this stack).
[[ $0 == *security/scan.sh ]] || exec "$BASH" "$root/security/scan.sh" "$@"
# shellcheck source=e2e/lib/site.sh
source "$root/e2e/lib/site.sh"
# shellcheck source=ci/lib.sh
source "$root/ci/lib.sh"

# The scanners at the versions docs/prerequisites.md pins, each by its
# digest too, since a tag is rebuilt in place (ZAP's monthly), and the
# templates at their tag.
zap_image=ghcr.io/zaproxy/zaproxy:2.17.1@sha256:d0fa70b1d435b883ed66ab97f8b50a5406dc75e9fbaeef80a8884293c8f9437c
nuclei_image=projectdiscovery/nuclei:v3.11.1@sha256:582d5546902e67052097cb2d07296c642d50a1afc5e44623cb038845df9a32eb
templates=${E2E_NUCLEI_TEMPLATES:-$HOME/nuclei-templates-v10.5.3}

site=5181 smtp=1121 web=8121
lane="$root/target/security"
target="http://host.docker.internal:$site"

for image in "$zap_image" "$nuclei_image"; do
  if ! docker image inspect "$image" >/dev/null 2>&1; then
    echo "no $image in Docker (docs/prerequisites.md, The security scan)" >&2
    exit 1
  fi
done
if [[ ! -d $templates ]]; then
  echo "no Nuclei templates at $templates (docs/prerequisites.md, The security scan)" >&2
  exit 1
fi

mkdir -p "$lane"
export E2E_BINDING=127.0.0.1
# A line a request in the site's log, its route, status and time
# (tower-http's at debug), the rest at the lanes' info: what the scanners
# reached, counted from server.log.
export RUST_LOG=info,tower_http=debug
# The site-wide bucket and the forms' own past what the attacks send
# (config/e2e.yaml), so the forms are attacked, not answered with a 429.
# Their limit itself is tested in tests/requests/ and the lanes.
export E2E_RATE_BURST=100000000
export E2E_AUTH_BURST=100000000
ports_free "$site" "$smtp" "$web"
if [[ -z ${E2E_BUILT:-} ]]; then
  build
fi
# ZAP's container kept after its run for its log, then gone; Nuclei's
# named too, so a scan stopped midway ends both.
zap_box="starter-scan-zap-$$"
nuclei_box="starter-scan-nuclei-$$"
# The scan's line in the results log on every way out once its site is
# started: its verdict at the end, else red with the exit it stopped on
# (as an islands app on this stack writes its own, 2026-12-11).
hash=$(git rev-parse --short=8 HEAD)
branch=$(branch_of)
where=$(mac_of)
verdict_said=
# shellcheck disable=SC2329 # run by the EXIT trap below
scan_ended() {
  local status=$?
  docker rm -f "$zap_box" "$nuclei_box" >/dev/null 2>&1 || true
  stop_site
  [[ -n $verdict_said ]] || line scan red "did not finish, exit $status (target/security/)"
}
trap scan_ended EXIT
start_site
wait_up

# The site from inside a container, or the scanners would scan nothing.
if ! docker run --rm --entrypoint sh "$nuclei_image" -c "wget -qO- -T 10 $target/up" >/dev/null 2>&1; then
  echo "Docker does not reach $target" >&2
  exit 1
fi
echo "the site up on $target"

# The admin, signed up through the form, made an admin in the database as
# the browser tests make theirs (e2e/src/accounts.rs, `make_admin`: the
# command line's task sends its mail from a job its process ends before),
# then signed in as a person is: the welcome mail's link pressed, the
# password, the mailed code. Its session cookie ZAP puts on every request.
own="http://127.0.0.1:$site"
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
signed_in() {
  [[ $(curl -s -o /dev/null -w '%{http_code}' -b "session=$session" "$own/account") == 200 ]]
}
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
if [[ -z $session ]] || ! signed_in; then
  echo "the admin could not be signed in (target/security/server.log, the Mailpit on $web)" >&2
  exit 1
fi
echo "the admin signed in"

rm -f "$lane"/zap.html "$lane"/zap.json "$lane"/zap.log "$lane"/zap-summary.json "$lane"/nuclei.jsonl "$lane"/nuclei-errors.jsonl
# The plan read from the folder ZAP works in, the session's cookie on every
# request ZAP sends to the site's own name (ZAP_AUTH_HEADER, _SITE), none
# on the visitor's (visitor.internal, the same site), no call home
# (-silent). The scan's posts counted from here on (`scan_from`).
cp security/zap.yaml "$lane/zap.yaml"
scan_from=$(wc -l <"$lane/server.log")
zap_exit=0
docker run --name "$zap_box" -v "$lane:/zap/wrk:rw" --add-host visitor.internal:host-gateway \
  -e ZAP_AUTH_HEADER=Cookie -e ZAP_AUTH_HEADER_VALUE="session=$session" \
  -e ZAP_AUTH_HEADER_SITE=host.docker.internal "$zap_image" \
  zap.sh -cmd -silent -autorun /zap/wrk/zap.yaml >"$lane/zap.txt" 2>&1 || zap_exit=$?
docker cp "$zap_box:/home/zap/.ZAP/zap.log" "$lane/zap.log" >/dev/null 2>&1 || echo "ZAP's log not kept" >&2
docker rm -f "$zap_box" >/dev/null 2>&1 || true
# Its own exit kept: 0 whatever it found, anything else a fatal error, a
# panic or a kill, its scan cut short (v3.11.1's cmd/nuclei/main.go).
nuclei_exit=0
docker run --rm --name "$nuclei_box" -v "$templates:/templates:ro" -v "$root/security:/security:ro" -v "$lane:/out" "$nuclei_image" \
  -u "$target" -t /templates -config /security/nuclei.yaml -j -or -o /out/nuclei.jsonl -nc \
  -elog /out/nuclei-errors.jsonl \
  >"$lane/nuclei.txt" 2>&1 || nuclei_exit=$?

failed=0
echo
if [[ -s $lane/zap.json ]]; then
  echo "ZAP's alerts, the plan's IGNORE and false positives left out (target/security/zap.html):"
  # Its alerts printed, and counted where one fails the run: a rule the
  # plan FAILs, or a High.
  alarms=$(python3 -I -c '
import json, re, sys
names = {"0": "Informational", "1": "Low", "2": "Medium", "3": "High"}
plan = open(sys.argv[2]).read()
fails = set(re.findall(r"\{id: (\d+), action: FAIL\}", plan))
ignored = set(re.findall(r"\{id: (\d+), action: IGNORE\}", plan))
alarms = 0
for site in json.load(open(sys.argv[1])).get("site", []):
    for alert in site.get("alerts", []):
        rule, risk = str(alert.get("pluginid")), alert.get("riskcode")
        if rule in ignored or alert.get("confidence") == "0":
            continue
        fails_the_run = rule in fails or risk == "3"
        alarms += fails_the_run
        print("  ", names.get(risk, "?") + ":", alert.get("name"), "[" + rule + "]", "(" + str(alert.get("count")) + ")", "FAILS THE RUN" if fails_the_run else "", file=sys.stderr)
print(alarms)
' "$lane/zap.json" security/zap.yaml) || alarms=1
  if ((alarms > 0)); then
    echo "ZAP raised $alarms alerts that fail the run: target/security/zap.html" >&2
    failed=1
  fi
else
  echo "ZAP wrote no report: target/security/zap.txt" >&2
  failed=1
fi
# The plan's own exit `$1`: 0 done, 2 a job's warning (said, read in
# zap.txt), 1 an error, the plan cut short; returns 1 where it fails the run.
zap_exit_judged() {
  case $1 in
    0) ;;
    2) echo "ZAP's plan ended with a warning: target/security/zap.txt" >&2 ;;
    *)
      echo "ZAP failed (exit $1): target/security/zap.txt, zap.log" >&2
      return 1
      ;;
  esac
}
zap_exit_judged "$zap_exit" || failed=1
if ! signed_in; then
  echo "the admin's session ended during ZAP's scan, its pages scanned signed out from then on: a path security/zap.yaml should exclude (target/security/server.log)" >&2
  failed=1
fi
if [[ -f $lane/nuclei.jsonl ]]; then
  # Our site's findings alone: some templates probe the Mac's other
  # ports, where another project's site may answer.
  python3 -I -c '
import json, sys
ours, elsewhere = [], 0
for line in open(sys.argv[1]):
    found = json.loads(line)
    if ":" + sys.argv[2] in (found.get("matched-at") or "") or found.get("port") == sys.argv[2]:
        ours.append(found)
    else:
        elsewhere += 1
print("Nuclei'\''s findings on the site (target/security/nuclei.jsonl):", len(ours), "(" + str(elsewhere) + " on other ports, not ours)")
for found in ours:
    print("  ", str(found.get("info", {}).get("severity")) + ":", found.get("template-id"), found.get("matched-at"))
' "$lane/nuclei.jsonl" "$site"
else
  echo "Nuclei wrote no report: target/security/nuclei.txt" >&2
  failed=1
fi
if ((nuclei_exit != 0)); then
  echo "Nuclei failed (exit $nuclei_exit), its findings until then alone: target/security/nuclei.txt" >&2
  failed=1
fi
# A site Nuclei stopped asking after its timeouts was not scanned, whatever
# it found before: its zero is no verdict (an islands app on this stack,
# 2026-12-01: a scan beside a suite skipped the site after a minute and
# reported none). Our site's own address alone: its templates probe other
# ports, which it skips as closed every run.
if grep -qF "Skipped host.docker.internal:$site from target list as found unresponsive" "$lane/nuclei.txt" 2>/dev/null; then
  echo "Nuclei skipped the site as unresponsive, its checks cut short: run it again on a quiet Mac (target/security/nuclei.txt)" >&2
  failed=1
fi
# Short of skipping it, a site that stopped answering shows only as
# network errors in Nuclei's log, and past a few its zero is no verdict
# (as a sister project counts them, 2026-12-09). Our site's own port
# alone; the templates whose requests never end their headers time out by
# design.
nuclei_lost_limit=10
if ! lost=$(python3 -I -c '
import json, sys
by_design = ("CVE-2019-12987", "CVE-2019-12988")
network = ("i/o timeout", "deadline exceeded", "could not connect", "connection refused", "connection reset", "context cancel", "EOF")
lost = []
try:
    lines = open(sys.argv[1]).readlines()
except FileNotFoundError:
    lines = []
for line in lines:
    if not line.strip():
        continue
    error = json.loads(line)
    where = str(error.get("address")) + " " + str(error.get("input"))
    template = str(error.get("template"))
    if ":" + sys.argv[2] not in where or any(name in template for name in by_design):
        continue
    if any(word in str(error.get("error")) for word in network):
        lost.append(template.rsplit("/", 1)[-1])
print("Nuclei lost the site on", len(lost), "requests (target/security/nuclei-errors.jsonl)", file=sys.stderr)
for template in sorted(set(lost)):
    print("  ", template, file=sys.stderr)
print(len(lost))
' "$lane/nuclei-errors.jsonl" "$site"); then
  echo "Nuclei's error log could not be read: target/security/nuclei-errors.jsonl" >&2
  failed=1
elif ((lost > nuclei_lost_limit)); then
  echo "Nuclei lost the site on $lost requests, past $nuclei_lost_limit, its checks cut short: run it again on a quiet Mac" >&2
  failed=1
fi

# What the scanners reached, from the site's own line a request (its
# `http.path`, the route's pattern, never the query:
# src/middleware/request_log.rs): the routes that answered (never a miss's
# 404 or a 405), and any 5xx, which fails the run: a scanner's probe must
# never break a page. Each signed-out form must have had a post from the
# scan (from `scan_from` on), or its attacks never reached it.
broke=0
if ! broke=$(python3 -I -c '
import re, sys
line = re.compile(r"finished processing request .*status=(\d+) http\.method=(\S+) http\.path=(\S+)")
forms = ("/login", "/register", "/forgot", "/reset", "/verify", "/verify/resend")
routes, broke, refused, posted = set(), [], 0, set()
for number, raw in enumerate(open(sys.argv[1], errors="replace")):
    found = line.search(re.sub(r"\x1b\[[0-9;]*m", "", raw))
    if not found:
        continue
    status, method, uri = found.groups()
    if number >= int(sys.argv[2]) and method == "POST":
        posted.add(uri.split("?")[0])
    refused += status == "429"
    if status.startswith("5"):
        broke.append(status + " " + method + " " + uri[:120])
    elif status not in ("404", "405") and not re.match(r"/(pkg|js|vendor|favicon|uploads)(/|$)", uri):
        routes.add(method + " " + uri.split("?")[0])
print("The routes that answered the scan:", len(routes), "(target/security/server.log);", refused, "requests refused by a bucket (429)", file=sys.stderr)
for route in sorted(routes):
    print("  ", route, file=sys.stderr)
for each in broke:
    print("   broke:", each, file=sys.stderr)
unposted = [form for form in forms if form not in posted]
for form in unposted:
    print("   no post from the scan: POST", form, file=sys.stderr)
print(len(broke) + len(unposted))
' "$lane/server.log" "$scan_from"); then
  echo "the site's log could not be read: target/security/server.log" >&2
  failed=1
fi
if ((broke > 0)); then
  echo "the site answered $broke requests with a 5xx or a signed-out form had no post from the scan, each named above: target/security/server.log" >&2
  failed=1
fi

# Our own forged posts, which neither scanner sends: a browser's post from
# another site refused (403, logged), one from our own page let through
# (src/middleware/cross_site.rs, tower-http's CsrfLayer). To the forgotten
# password's form, which needs no sign-in; an empty body, so a post let
# through mails nobody. A post let through gets the form's own answer to
# an empty body, the same page as any post's (pinned by the request test
# an_empty_post_from_our_own_page_gets_its_forms_own_answer).
refusals=0 as_expected=0
logged_before=$(grep -cF "cross-site post refused" "$lane/server.log" || true)
post() {
  local want=$1 what=$2 answer=200 got
  shift 2
  got=$(curl -s --max-time 10 -o /dev/null -w '%{http_code}' -X POST -d '' "$@" "$own/forgot" || true)
  if [[ $got == 000 ]]; then
    echo "   not $want: $what (no answer within 10 s)" >&2
    failed=1
    return
  fi
  if [[ $want == refused ]]; then
    refusals=$((refusals + 1))
  fi
  # Let through means the form's own answer and nothing else: never the
  # refusal, a server's error (5xx), which the log's count above, read
  # before these posts, would not see, or any other status.
  if [[ $want == refused && $got == 403 ]] || [[ $want == passed && $got == "$answer" ]]; then
    as_expected=$((as_expected + 1))
    echo "   $want: $what ($got)"
  else
    echo "   not $want: $what ($got)" >&2
    failed=1
  fi
}
echo "Our forged posts to /forgot:"
post refused "an old browser's from another site, by its Origin" -H "Origin: https://another.example"
post refused "a browser's from another site" -H "Sec-Fetch-Site: cross-site" -H "Origin: https://another.example"
post refused "a browser's from a sibling subdomain" -H "Sec-Fetch-Site: same-site"
post passed "an old browser's from our own page, by its Origin" -H "Origin: $own"
post passed "a browser's from our own page" -H "Sec-Fetch-Site: same-origin" -H "Origin: $own"
# Each refusal the layer's, its line in the site's log, a second at most.
logged=0
for _ in 1 2 3 4 5; do
  logged=$(($(grep -cF "cross-site post refused" "$lane/server.log" || true) - logged_before))
  ((logged >= refusals)) && break
  sleep 0.2
done
if ((logged != refusals)); then
  echo "the site's log has $logged refusals of $refusals (target/security/server.log)" >&2
  failed=1
fi
verdict=green
((failed == 0)) || verdict=red
verdict_said=1
line scan "$verdict" "ZAP failing alerts ${alarms:-no report}, Nuclei lost the site on ${lost:-?} requests, a 5xx or a form with no post $broke, forged posts $as_expected/5 as expected (target/security/)"
exit "$failed"

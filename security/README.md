# Security scans

The site scanned from outside, as an attacker's tools would, apart from the browser tests (`e2e/`). Docker for these scanners alone; their images and templates in [docs/prerequisites.md](../docs/prerequisites.md), The security scan.

The scan, about 45 min once built (ZAP's attacks half an hour at most); prints ZAP's alerts, Nuclei's findings, the routes that answered and our forged posts' answers:

```bash
cargo xtask scan
```

The scan is shared CI's (`ci/shared/src/scan.rs`), its values in `xtask/src/main.rs` (`scan`); these files are this project's part:

| File | What it is |
|---|---|
| `site.sh` | the throwaway site on 5181, built and started as a browser lane's (`e2e/lib/site.sh`), its Mailpit on 1121 and 8121, until the scan's TERM; never run by hand |
| `sign-in.sh` | the admin made and signed in, its `session=` cookie printed for ZAP |
| `zap.yaml` | ZAP's plan (its Automation Framework): signed in as the admin, the cookie kept off the paths that would end the session, the signed-out pages and their forms sent first (a signed-in visitor's `/login` links none), the classic spider signed in and a browser's signed out, the passive rules, the active scan's attacks (default policy, 30 min at most); each rule decided with its reason, FAIL what the site must never answer, a false positive where an alert is false, IGNORE where it is true and decided |

- **Nuclei's options are shared CI's** (`NUCLEI_CONFIG`): the HTTP templates alone, no update check, no interactsh, the dos, fuzz and intrusive tags out, a 20 s timeout; signed out.
- **ZAP's FAIL and IGNORE rules** are the plan's alone: the scan reads each `- {id: N, action: FAIL|IGNORE}` line of `zap.yaml`, and refuses a plan with none or a rule line it cannot read.

- **The sign-in:** the admin signed up through the form and made an admin in the database, as the browser tests make theirs (`user:create` sends its mail from a job its process ends before), then signed in as a person is: the welcome mail's link pressed, the password, the mailed code, each mail read from the run's Mailpit. ZAP puts its `session` cookie on every request but the excluded paths, by the plan's replacer rule (`${SCAN_COOKIE}`, filled by the scan): ZAP's browsers submit forms `excludePaths` leaves out.
- **Reports in `target/security/`:** `zap.html`, `zap.json`, `zap-summary.json`, `nuclei.jsonl`, Nuclei's errors (`nuclei-errors.jsonl`), the scanners' output (`zap.txt`, `nuclei.txt`), ZAP's own log (`zap.log`), the admin's making (`seed.log`), and the site's `server.log`, a line a request (tower-http's, at debug), from which the run prints the routes that answered.
- **The order:** the build, the site, the admin signed in, ZAP's plan, Nuclei, the site's log read, our forged posts, the verdict.
- **The run fails** where:
  - the admin could not be signed in, or its session ended before ZAP did;
  - a scanner wrote no report;
  - ZAP's plan exited other than 0 or 2 (2 a job's warning, said), or met a rule it FAILs or a High;
  - Nuclei exited other than 0, skipped the site as unresponsive, or lost it on more than 10 requests (a busy Mac: run it on a quiet one);
  - the site answered any request with a 5xx, or a signed-out form had no post from the scan;
  - a forged post got another answer than its own, or none within 10 s.
- **Its verdict** is a `scan` line in the results log, green or red with its counts; red with its exit where it stopped midway, both scanners' containers removed.
- **The rest is read by a person** and checked in the code and the config: real, decided (with its reason), or noise. A real one is a task of its own.
- **Our forged posts are a verdict:** five POSTs to `/forgot` a browser could send, from another site (its `Origin`, `Sec-Fetch-Site: cross-site`, `same-site`) refused with a 403 and logged, from our own page let through with the form's own 200 (`tests/requests/scan_posts.rs`).
- **The site's bucket and the forms' own raised** for the run (`E2E_RATE_BURST`, `E2E_AUTH_BURST`, `config/e2e.yaml`), past what the attacks send, so the forms are attacked, not answered with a 429; their limit itself is tested by `tests/requests/rate_limit.rs`.
- **Versions:** ZAP 2.17.1, Nuclei v3.11.1, each by its digest, templates v10.5.3, pinned in shared CI's scan and named again in docs/prerequisites.md (`tests/scripts.rs` holds them the same).
- **Not scanned yet:** a member's pages signed in as one (the admin's are the same pages), TLS (the site here is plain HTTP on 127.0.0.1).

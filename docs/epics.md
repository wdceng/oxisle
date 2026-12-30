# Epics

The work by epic and task. A task has a branch of its own
(`e1t7-words`), from main, or from the task before it while that one is
unmerged; a sub-task, a follow-up of its task, `e1t6s2-words`. A task
merges into main on its green run (`testing.md`, Merging); an epic is its
tasks' ids here, no branch. The ids live here and in the branch names
alone; anywhere else the work is named in words with its date.

**Merged:** the commit on main that first carried the task, 8
characters; `none` where no commit was made.

| Epic | Name | What it holds | Blocked by |
|---|---|---|---|
| E1 | Another app's week | What an islands app on this stack built in the week to 2026-11-29, applied here | — |
| E2 | Upkeep to 2026-12-18 | Closed: audits, upgrades, guards, CI and the Macs' tools, before the epics by feature | — |
| E3 | CI and runs | Shared CI, its pin, the runs at a hash, the watcher, the merge, the Macs' tools | — |
| E4 | Security and the scan | Auth, sessions, headers, the CSP, the scan (ZAP, Nuclei), advisories' fixes | — |
| E5 | Dependencies | Upgrades of crates, npm, vendored JS, Gradle and Swift packages | — |
| E6 | The apps | The phone and desktop apps, their lanes, devices and stores | — |
| E7 | The site | Pages, islands, htmx and Alpine, accounts, mails, the deploy docs | — |
| E8 | Docs, skills and guards | The docs, the skills, the guards and the browser tests' tooling | — |

New work takes the next id in its feature's epic; a section of its own
comes with an epic's first task.

## E1: another app's week

| Task | Stage | What | Merged |
|---|---|---|---|
| E1t1 | Merged | Gradle 9.9.2 (four High advisories), AGP 9.3.3, uuid 1.29.2 | 2f26572f |
| E1t1s2 | Merged | uuid 1.29.3 in both locks that hold it | d596142e |
| E1t2 | Merged | `brace-expansion` held at 5.0.13 by an npm override | ed605d3d |
| E1t2s2 | Merged | The override at 5.1.0; cross-spawn's and minimatch's advisories on the dependency list | 4d59ab38 |
| E1t3 | Merged | Each indexable page its own absolute canonical; the 192px icon linked | 091ab7bd |
| E1t3s2 | Merged | The canonical and `og:url` follow a move in place and Back | 4a16d4e1 |
| E1t3s3 | Merged | No empty `<!>` in the head after a move; the canonical written in the layout alone, guarded | f3da7112 |
| E1t4 | Merged | The page's region an Alpine root, so the first page's region is let go; its memory test | 0b00ec47 |
| E1t5 | Merged | A lazy island's refused chunk wakes it after a move home: its test | 09cedc83 |
| E1t6 | Merged | The home page's `WebSite` JSON-LD, `/sitemap.xml`, `robots.txt`, one list of public pages | a1c47569 |
| E1t6s2 | Merged | Every absolute address one way (`absolute`); production refuses the template's domain | afe069f2 |
| E1t7 | Merged | Go-live in production's deploy doc: Search Console, Bing, PageSpeed; the ids guarded | d9b8d800 |
| E1t8 | Merged | A long-files guard: 800 lines before the tests, the long ones named with their reason | 1f24eedc |
| E1t9 | Merged | Keeping the test Mac awake during long runs, in the maintainer's own file | none |

## E2: upkeep to 2026-12-18

| Task | Stage | What | Merged |
|---|---|---|---|
| E2t1 | Merged | An SEO audit, read-only: 5 Low (`.claude/seo.md`) | none |
| E2t1s2 | Merged | The audit's five Lows fixed | fa3919e5 |
| E2t1s3 | Merged | The header's sign-in left out where the visitor is known signed in | 7c934a22 |
| E2t2 | Merged | The docs no longer call Java 27 a Mac's default; the Macs keep Java 21 | 6c32d606 |
| E2t3 | Merged | Android's activity 1.13.0: edge-to-edge follows a configuration change; a Back test | fa3919e5 |
| E2t4 | Merged | A note to another app's session on its edge-to-edge call | none |
| E2t5 | Merged | Loco 1.4.0 and the Loco skill's indexes from its release commit | 87aee076 |
| E2t6 | Merged | The start page offline: `ACCESS_NETWORK_STATE`; its test starts the app offline | 8ff4ec7a |
| E2t7 | Merged | Cross-site posts refused by tower-http's `CsrfLayer` on every route; tower-http 0.7.1 | f3da7112 |
| E2t8 | Merged | `cargo audit` over the three locks and `npm audit` with every suite run | f3da7112 |
| E2t9 | Merged | The throwaway site's build, start and stop in one file, `e2e/lib/site.sh` | 883edc2d |
| E2t9s2 | Merged | A security scan of the throwaway site: ZAP, Nuclei and our own forged posts | 883edc2d |
| E2t9s3 | Merged | The README names the cross-site check, the advisories and the scan | c9008b53 |
| E2t10 | Merged | The December upgrades, two weeks old; nix 0.32 and AGP 9.5 each a commit | 2501c6fa |
| E2t10s2 | Merged | mac_address 1.2.2 in `Cargo.lock` alone, dropping nix 0.31.4 | 78bd4e97 |
| E2t11 | Merged | sqlx 0.9.1 (`close_stuck` gone), htmx 4.0.2 and its extensions, Tauri 2.12.7 | df45fba2 |
| E2t12 | Merged | The skills' copies level with their source; `/deps-align` added | 2059231e |
| E2t13 | Merged | The template's leftovers: `LANG` one constant, hex colours guarded, link schemes trimmed | 96341491 |
| E2t14 | Merged | `libsqlite3-sys` 0.40.0 (SQLite 3.54.1); RUSTSEC-2026-0459's exception gone | d7ee3dca |
| E2t15 | Merged | The utilities and offsites lists and their skills' copies | d7ee3dca |
| E2t15s2 | Merged | Both skills compare two projects alone | d7ee3dca |
| E2t16 | Merged | The scan signed in, on ZAP's own plan; an overlong name answered 404, not 500 | d7ee3dca |
| E2t16s2 | Merged | ZAP reaches the signed-out pages and forms: 24 routes | 4d59ab38 |
| E2t16s3 | Merged | The scan gives a verdict: the forms' bucket raised for it, Nuclei's error limit 100 | 491bcb9b |
| E2t17 | Merged | The browser bar named `high` (`all` its alias); a full run over both Macs in three rounds | d7ee3dca |
| E2t18 | Merged | The scripts' guards, the JS helpers' Node tests, `npm test` and `format:check` | d7ee3dca |
| E2t19 | Merged | Every Alpine expression checked by the CSP build's own parser in the lint | d7ee3dca |
| E2t20 | Merged | ESLint over the hand-written JS and the JSON | d7ee3dca |
| E2t21 | Merged | The iPhone's and iPad's app lanes; an app lane refused beside other lanes | 014c3da2 |
| E2t22 | Merged | `security.txt`'s language from `LANG`; unused JUnit and Espresso out; Loco's `testing-core` | 8f9cb6c4 |
| E2t23 | Merged | Names in NFC and domains in ASCII when saved and looked up; passwords as typed | 8f9cb6c4 |
| E2t24 | Merged | A loading bar while a page moves in place, and a line when it did not load | 14ca7c46 |
| E2t25 | Merged | The first admin made through a one-time link; the welcome mail sent before the task ends | 8f9cb6c4 |
| E2t26 | Merged | The async patterns (`docs/async.md`) and the WASM's budget | 8f9cb6c4 |
| E2t27 | Merged | The deploy docs' gaps: rollback, backups, restore, certificates, monitoring, the box | c9fb87c3 |
| E2t28 | Merged | The store docs' gaps: App Store signing, the reviewer kit, Play's upload and key reset | c9fb87c3 |
| E2t29 | Merged | A lane ending while `lanes_running` reads it no longer stops run.sh | c9fb87c3 |
| E2t30 | Merged | The whole project's review, auth and security: sessions, tokens as digests, mails | 97cfc69f |
| E2t31 | Merged | The review's islands, accessibility and look findings | 97cfc69f |
| E2t31s2 | Merged | The shrink's hold per form, tested with two forms on one page | d5630d1d |
| E2t31s3 | Merged | A deletion sent after its fifteen minutes: refused, its dialog reopens, focused | 4d59ab38 |
| E2t31s4 | Merged | The full bars' failures: faked error pages' headers, the lost move's line, iOS's `pagehide` | de3be947 |
| E2t31s5 | Merged | An address typed on iOS while Back's page waits is no longer lost | de3be947 |
| E2t32 | Merged | The review's guards and scripts findings: one escape, one FNV, run.sh's summary | 97cfc69f |
| E2t32s2 | Merged | A lane stopped by TERM ends the browser its driver started | 11d4ae07 |
| E2t33 | Merged | The review's test findings: one list of every page, the buckets, the avatar | 97cfc69f |
| E2t34 | Merged | The review's docs findings made true | 97cfc69f |
| E2t35 | Merged | The epics' rows up to date; Safari's double `.wasm` download on the dependency list | 24a2110f |
| E2t36 | Merged | Android's remade activity destroys its old webview (tauri #16668); its app-lane test | ef447f4f |
| E2t36s2 | Merged | The app lane's settings tests start from Android's own text size and Bold text | 775cd0a5 |
| E2t37 | Merged | The loopback rule kept through `nftables.service`'s start, reload and stop | 79a2ce6c |
| E2t38 | Merged | Android's text size and Bold text followed in place, the page kept | 60804752 |
| E2t39 | Merged | serde_json 1.0.157 for RUSTSEC-2026-0649/0650; regex, AGP 9.5.2, lifecycle | 4d59ab38 |
| E2t40 | Merged | Caddy passes `CF-Connecting-IP` only from Cloudflare's addresses | 4d59ab38 |
| E2t41 | Merged | Android's Bold text drawn by the site: the app's word in the user agent, `data-bold-text` | 491bcb9b |
| E2t41s2 | Merged | The iPhone's Bold text needs no plugin: WebKit bolds the system font itself | ff3b8ec6 |
| E2t41s3 | Merged | The iPhone app checked under Bold Text | ef527069 |
| E2t42 | Merged | The site named a hypermedia-driven application, a boosted MPA; the full-load rule | 4d59ab38 |
| E2t42s2 | Merged | The README's introduction without the decision's attribution | 1b7ff522 |
| E2t42s3 | Merged | The README says the site feels like an SPA | 083e80e1 |
| E2t43 | Merged | Data answered only where an API asks for it, its files listed, guarded | 3ba70903 |
| E2t44 | Merged | The low bar's desktop Chrome 124 in place of 114 | 94608447 |
| E2t45 | Merged | One iPad web lane, the Air upright; `ipad` and `ipad-low` gone | 4e5b3e4d |
| E2t46 | Merged | The app installs from iOS 26, Android 15 and macOS 14.5, held by two tests | d576fa62 |
| E2t46s2 | Merged | Android's Bold text read without its Android 11 check | 23057969 |
| E2t47 | Merged | The low bar's desktop browsers refused off their floors, read from `--version` | 23057969 |
| E2t47s2 | Merged | The `lanes_running` test calls the function plainly, not in `$(…)` | 23057969 |
| E2t48 | Merged | The template named OxIsle; the README cut to Laravel's shape | 3eaf60b5 |
| E2t48s2 | Merged | The run repo and results log named `oxisle-ci` | f379fe80 |
| E2t48s3 | Merged | The README's "Why OxIsle", the first run's tools, a security section | fd13b7af |
| E2t48s4 | Merged | The AI skills listed in `docs/skills.md`, guarded against the folders | 9141dcb5 |
| E2t49 | Merged | The secrets' examples: each mail variable names its deploy doc; `replace_me` throughout | f339e8d6 |
| E2t50 | Merged | Every address constant a mounted route, every redirect to one; a request test, a guard | b5facc7e |
| E2t51 | Merged | `Guest` sends a signed-in person from the sign-in and sign-up to the account | b5facc7e |
| E2t52 | Merged | A sign-in leads back to the page that sent it, by a 15-minute cookie used once | b5facc7e |
| E2t53 | Merged | A stop waits for the work after the answer: `after::spawn` on a `TaskTracker` | b5facc7e |
| E2t54 | Merged | Secrets kept out of the logs: `Password` with a redacted `Debug`, guarded | af5ef49a |
| E2t55 | Merged | A refused field asserted in one place: `assert_field_refused`, `assert_none_refused` | 4f26ad04 |
| E2t56 | Merged | The browser tests' script: refusals, waits, sessions, tests, emulator names | 878eb61a |
| E2t56s1 | Merged | `run.sh`'s refusals and names: each with its doc pointer and its reason in the summary | af4e0d38 |
| E2t56s2 | Merged | `run.sh`'s waits: the build guard, "did not run", time limits on boots | af4e0d38 |
| E2t56s3 | Merged | The harness's sessions: a hung browser ended, untested names listed, time limits | af4e0d38 |
| E2t56s4 | Merged | Scripts tests: floors, every bar's lanes once, refusals before the build | af4e0d38 |
| E2t56s5 | Merged | The emulators' AVDs named by variables (`E2E_AVD_*`) | 878eb61a |
| E2t57 | Merged | The apps' scripts, tests and lanes, and the app mark | 489d7657 |
| E2t57s1 | Merged | The app's start page script a file, linted and unit-tested | af4e0d38 |
| E2t57s2 | Merged | The Android app's in-page scripts as files, unit-tested | af4e0d38 |
| E2t57s3 | Merged | A renderer crash survived (Android's `RenderGuard`) | af4e0d38 |
| E2t57s4 | Merged | App tests: Retry, links to the system, a turn, the bars, the renderer's crash | 4f113a77 |
| E2t57s5 | Merged | iOS app lanes in a second checkout (`E2E_IOS_CHECKOUT`), crashes read | 60301242 |
| E2t57s6 | Merged | App lanes on a release build, opt-in (`E2E_APP_RELEASE=1`) | 882fb9fd |
| E2t57s7 | Merged | The app mark: ` oxisle-app` in the user agent, `data-app`, no pinch, Dynamic Type | bd3516b2 |
| E2t57s8 | Merged | The app lanes named by their system: `app-android-17`, `app-ios-27`, `app-ipad-27` | 489d7657 |
| E2t58 | Merged | The scan's config, script and tests | 01d7442a |
| E2t58s1 | Merged | The scan's config: images by digest, the `.DS_Store` false positive, `exclude-templates` | 882fb9fd |
| E2t58s2 | Merged | `scan.sh`: signed-out forms, POST /login, lost requests counted, containers removed | a1da62ea |
| E2t58s3 | Merged | The scan's scripts tests | 01d7442a |
| E2t59 | Merged | The one-job, pages', sign-in and config guards; a password asked again counted | ef0d1450 |
| E2t59s1 | Merged | One-job guards: timers, `RETURNING` in `sql::write`, Alpine's `.outside`, `hx-boost` | 2a2e0d24 |
| E2t59s2 | Merged | The pages' guards: one canonical home, `any` icons, every Alpine expression parsed | 2518ab41 |
| E2t59s3 | Merged | The sign-in's guards: `Session::close_ways_in`, the second step's own bucket | 058d6256 |
| E2t59s4 | Merged | The config tests: the nightly restart, `get_env` reading no shell variable | 49dec80a |
| E2t59s5 | Merged | A password asked again counted per account (`auth_events`), the owner mailed at five | ef0d1450 |
| E2t60 | Merged | The apps' scripts in one home, the iOS floor in every file, no TV launcher | 0045d657 |
| E2t60s1 | Merged | The app mark's script `in-page/agent.js`, run by its one helper | 0045d657 |
| E2t60s2 | Merged | The Podfile's platform at 26.0, read by the floor's test | 0045d657 |
| E2t60s3 | Merged | Android's TV launcher dropped and guarded | 0045d657 |
| E2t61 | Merged | One fold, no hot-reload check, three servers' shapes, the test database, the pool | f7152a5e |
| E2t61s1 | Merged | The native `Fold` kept, `<details` refused outside `views/parts.rs` | 4946d97f |
| E2t61s2 | Merged | The hot-reload check dropped (`tests/templates.rs` removed) | 4946d97f |
| E2t61s3 | Merged | Staging shaped like production, dev-server keeps debug; each pinned by a test | 4946d97f |
| E2t61s4 | Merged | `config/test.yaml` reads `TEST_DATABASE_URL` alone, guarded | 4946d97f |
| E2t61s5 | Merged | The pool: 10 in development and on the servers, 1 in tests, 10 in browser tests | 4946d97f |
| E2t61s6 | Merged | The reload port 5159, the block's last; the ports' order pinned | af574db9 |
| E2t61s7 | Merged | `CLAUDE.md` made true for staging, dev-server and `TEST_DATABASE_URL` | f7152a5e |
| E2t62 | Merged | The code, app and config guards widened | e3867e7c |
| E2t62s1 | Merged | Code guards: `_with_handle` timers, `.begin(` outside `sql::write`, `public/` versioned | e3867e7c |
| E2t62s2 | Merged | The app's guards: Bold text, Back to the background, the webview destroyed, the CSP | e3867e7c |
| E2t62s3 | Merged | Config guards: the security baseline, the e2e site, mail over TLS, the timeouts' order | e3867e7c |
| E2t62s4 | Merged | `safe-area.js`'s 2 px boundary tested both sides | e3867e7c |
| E2t62s5 | Merged 2026-12-26 | `safe-area.js` tested with storage refused; the hand-written JS's coverage command in `docs/testing.md` | |
| E2t63 | Merged | The advisories audited afresh each run; red on a new one, npm's held by `tools/npm-audit.mjs` | e17288be |
| E2t64 | Merged | The runs at a hash: `ci/run.sh`, the results log, `ci/check.sh`, `ci/merge.sh`, the watcher | a206337a |
| E2t64s1 | Merged | The results log's one line: date, hash, branch, run, where, verdict, count | e7f896fc |
| E2t64s2 | Merged | `ci/run.sh`: suite, lint, the app's tests and advisories at a hash; `ci/lib.sh` | 1e56db5a |
| E2t64s3 | Merged | npm's two weeks by `.npmrc` (`min-release-age`); the accepted list with ends | a68da2c5 |
| E2t64s4 | Merged | Crash reports into `target/`; one Rust floor, 1.100; `ci/` type-checked | e9c94ced |
| E2t64s5 | Merged | The advisories' script at `security/advisories.mjs` | 88952c67 |
| E2t64s6 | Merged | Both two-week rules pinned by value, `both_two_week_rules_hold` | 2aa98618 |
| E2t64s7 | Merged | The runner installs the hash's npm packages before the suite | 05605aab |
| E2t64s8 | Merged | `ci/lib.sh` the runs' values' home; the Mac read from its chip; the log on its Mac | 8b60114e |
| E2t64s9 | Merged | The runner's start: from the hash's copy, a lock, the wrong Mac refused | a10d8b8c |
| E2t64s10 | Merged | The runner's flags: `--app`, `--no-app`, `--carried-from` | 7b869580 |
| E2t64s11 | Merged | The advisories' wording: each id with its crate and lock; `LOCKS`, `DEPS` at the top | 30cc883a |
| E2t64s12 | Merged | The gone ignores in `.claude/deps.md`; the README badge at 1.100; Actions off | 30cc883a |
| E2t64s13 | Merged | `ci_lane`, `ci_app` in the lib's block; `--lane none\|all\|<filter>`; the suite `--workspace` | 169d8350 |
| E2t64s14 | Merged | `ci/run.sh` in the shellcheck command; `ci/lib.sh` checked through its callers | 8b63d737 |
| E2t64s15 | Merged | A lane line red where `boot.txt` is not `booted` or the count is below zero | cab27f2a |
| E2t64s16 | Merged | The accepted npm ids read from `### npm` alone; a round line red unless all green | eabd032b |
| E2t64s17 | Merged | `--lane` takes a part of a test's name, never an `-E` expression | bcfa756d |
| E2t64s18 | Merged | Red lane and lint lines name their failed tests (`failed_names`); 8-character hashes | 5303c329 |
| E2t64s19 | Merged | A retried lane's `TRY 2 FAIL` named too | a4371acb |
| E2t64s20 | Merged | The maintainer's own file launches the runner as `testing.md` gives it | none |
| E2t64s21 | Merged | `ci/merge.sh`: a green tip alone, merged in a worktree; the verdict a git note | 4873117b |
| E2t64s22 | Merged | `ci/check.sh`, a task's checks in `target/claude`; caller's `CARGO_TARGET_DIR` dropped | 4873117b |
| E2t64s23 | Merged | `ci/merge.sh` takes `claude-<words>` into main; `ci_wasm_package` | 4873117b |
| E2t64s24 | Merged | No epic branches: `ci/merge.sh` merges a task into main alone | ae60da72 |
| E2t64s25 | Merged | `ci/check.sh` checks the app's fmt and clippy where `ci_app` changed | f983852e |
| E2t64s26 | Merged | A push starts the run: `ci/watch.sh` under launchd; a browser change needs its lane note | 92de54e8 |
| E2t64s27 | Merged | After a merge the run checkout's origin moves to the merged main | a206337a |
| E2t65 | Merged | CLAUDE.md's word rules enforced, a guard, test or lint each | aa304cb1 |
| E2t65s1 | Merged | An island lives in `src/islands.rs` or `src/islands/` alone | f01a79ee |
| E2t65s2 | Merged | Every page a signed-out visitor opens is in `PUBLIC_PAGES` or `NOT_PUBLIC` | b8695e36 |
| E2t65s3 | Merged | Cargo `[lints]`: no `unsafe`, `unwrap`, `expect` or `#[allow]`; every crate on one list | 490e7303 |
| E2t65s4 | Merged | `ci/prepare.sh`: `cargo sqlx prepare` on a copy of the dev database | 351caad0 |
| E2t65s5 | Merged | Every `middlewares` key named in `tests/config.rs` | aa304cb1 |
| E2t65s6 | Merged | No attribute gets round the Rust rules (one list in every sister project, the maintainer's go, 2026-12-25): `unwrap_used` and `allow_attributes` at `forbid`, a silenced warning without its reason refused | f30b882d |
| E2t65s7 | Merged | The rule on Swift's and Kotlin's shortcuts written beside the Rust's and the JS's (the maintainer's go, 2026-12-26); the check itself came with shared CI v1.48.0 | docs alone |
| E2t66 | Merged | Guards (s1), skills (s2, s4), docs (s3, s5, s6), CI scripts (s7 to s9) | 6e97caa9 |
| E2t66s1 | Merged | Five guards: `tap_target!`, mails as views, Android's permissions, secrets, hosts | f996563d |
| E2t66s2 | Merged | The skills' copies level with their source; the skills and review lists completed | 37990fc2 |
| E2t66s3 | Merged | The docs, first pass: 25 steps | 0aec3ea7 |
| E2t66s4 | Merged | The Loco skill's indexes for loco-rs 1.3.1; two skills named as not copied | 0db6f87e |
| E2t66s5 | Merged | The docs, second pass: 13 steps | 015a11f6 |
| E2t66s6 | Merged | The full build served by its binary, never `cargo loco start` (no island wakes) | a0d24107 |
| E2t66s7 | Merged | shellcheck in `ci/check.sh` where a script changed; the device scripts made clean | e5798052 |
| E2t66s8 | Merged | A daily advisories audit of main by `ci/watch.sh`, one log line, no mark | 64088098 |
| E2t66s9 | Merged | `ci/run.sh` and `ci/merge.sh` one with the other copies; `ci_app_sources` | 6e97caa9 |
| E2t67 | Merged | lettre 0.11.26 for RUSTSEC-2026-0665 to -0669; an advisory blocks the merge | 0aec3ea7 |
| E2t68 | Merged | Review, first group: an avatar's file synced before its rename; a code closes its sign-in | f9e63215 |
| E2t68s2 | Merged | Review, all seventeen passes: the app's findings fixed | 9c37f020 |
| E2t68s3 | Merged | Review: the scripts' and the app start page's findings fixed | ac05149d |
| E2t68s4 | Merged | Review: the CI scripts' carry, branch deletion and TERM fixed | f3f3b0b4 |
| E2t68s5 | Merged | A hash's verdict keeps every run's lines; `waiting` until the lane note's filter runs | bcd1f266 |
| E2t68s6 | Merged | The tests the review left out: the empty mail bucket, the cross-site token, TERM | 44c2727b |
| E2t69 | Merged | Alpine's CSP build 3.17.6, cross-spawn 7.1.2, eslint 10.16.0 | 5af7e3a6 |
| E2t69s2 | Merged | minimatch 11.0.10 for its advisory; tailwind-csstree 0.4.3 | 90fadca2 |
| E2t69s3 | Merged | Alpine's CSP build leaves `window.fence` unread, so Chrome reports no deprecated API (the maintainer's go, relayed, 2026-12-26), until a release skips it itself | ba64a667 |
| E2t70 | Merged | Tauri 2.13.0; the render guard passes wry 0.58's `doUpdateVisitedHistory` | 87aee076 |
| E2t70s1 | Merged | Back on the first page sends the app to the background again (tauri#16548) | 0d52b01c |
| E2t71 | Merged | AGP 9.5.3, built first in a scratch worktree | 5d59aa65 |
| E2t72 | Merged | The year's cache only on a file's own 200, 206 and 304 | 968603d8 |
| E2t73 | Merged | serde 1.0.230 and pin-project-lite 0.2.19 in all three locks, their releases yanked | c5965db7 |
| E2t74 | Merged | tauri-cli 2.13.0, Gradle 9.9.3 with its sum, sha2 0.11.3, cargo-leptos 0.3.13 | 0d52b01c |
| E2t75 | Merged | The docs' pins said one way; the skills' lists and copies | 5c6bba58 |
| E2t76 | Merged | Every migration in one transaction (`use_transaction`), guarded | 5c6bba58 |
| E2t77 | Merged | Every crate at its line's newest release two weeks old; sha2 0.11.3, rand 0.10.4 | 5c6bba58 |
| E2t78 | Merged | The scan: ZAP 2.17.1 by digest, a `scan` log line, ZAP's and Nuclei's exits judged | dff0c442 |
| E2t79 | Merged | `ci/run.sh` and `ci/watch.sh` one with the other copies; `step`, `stop_tree` in the lib | dff0c442 |
| E2t80 | Merged | The full run's apps bar, Safari's quit, and every refusal of a lane named | dff0c442 |
| E2t81 | Merged | iPhone and iPad tests: text size, no pinch, a turn; one `Page::reload`, guarded | dff0c442 |
| E2t81s2 | Merged | The start page's Try again draws no press, as the site; guarded | dff0c442 |
| E2t82 | Merged | Ten guards that needed no change; the rest in the sub-tasks | dff0c442 |
| E2t82s2 | Merged | The views' guards: `SECTION_TITLE`, `NOTE`, headings, buttons, `autofocus`, `TO_MIDDLE` | dff0c442 |
| E2t82s3 | Merged | The server's guards: `site_address`, `upload_route`, `RequestHead`, `no_store`, the pool | dff0c442 |
| E2t82s4 | Merged | The forms' guards: `BusyForm`, `hx-sync`, field limits as constants, one file field | dff0c442 |
| E2t82s5 | Merged | The long-files guard reads the harness and plugins; the islands script's branches tested | dff0c442 |
| E2t83 | Merged | The apps' guards in the app's crate; the iPhone's backup off the app's data | ffbe16b1 |
| E2t83s2 | Merged | The scripts' tests hold the run's lock through one helper | ffbe16b1 |
| E2t84 | Merged | E2t78 to E2t83s2 marked Merged | fd301cc6 |
| E2t85 | Merged | The iOS lanes and Safari Simulators on iOS 27.3 | 2f1e6323 |
| E2t85s2 | Merged | shellcheck 0.12.0's SC2337: `grep -q` reads a process substitution, seven places | 7a7a3262 |
| E2t86 | Merged | The app's pictures on iOS 27.3: the iPad mini (A20 Pro), the iPhone Duo | d5b16751 |
| E2t87 | Merged | The results log on the Mac the runs are on (`ci_log_mac`) | 930c8f3a |
| E2t88 | Merged | This list made true; a path on the maintainer's disk refused by the names guard | 11760eaf |
| E2t88s1 | Merged | Every row cut to about 100 characters; the Merged column's one rule | 1525f3a2 |
| E2t89 | Merged | Shared CI's copy at its pin in `ci/shared/`, `ci/settings.sh`, `ci/pin.sh`; pinned at shared CI's tested hash | 95a91906 |
| E2t90 | Merged | Popovers for dropdown panels in tried-and-dropped: the top layer lies over the page's own layers | 1e461aed |
| E2t91 | Merged | Shared CI in Rust: its crate's copy in `ci/shared/`, built by `xtask/` by path, pinned in `xtask/pin` | 02206ee6 |
| E2t91s2 | Merged | The scripts tests build shared CI's binary once, behind a file lock | 6f56eef6 |
| E2t92 | Merged | The cache's prepare and the scan by shared CI v1.2.0; `security/site.sh`, `sign-in.sh` | 07ffa69f |
| E2t92s2 | Merged | Shared CI v1.3.0: ZAP's rules read from `security/zap.yaml` alone | 9506e7b4 |
| E2t92s3 | Merged | ZAP's browser crawl signed out: signed in, it submitted the sign-out form | 429fa685 |
| E2t92s4 | Merged | Shared CI v1.4.0: the admin's cookie by the plan's replacer, kept off the excluded paths | 2be5dd82 |
| E2t93 | Merged | Shared CI v1.3.1: one cargo audit at a time on the Mac, behind a lock | fd3f05bf |
| E2t94 | Merged | Leptos 0.9.0-rc2: its islands fix upstream, the vendored copy gone | 6f9d8c65 |
| E2t94s2 | Merged | The epics list: Leptos rc2's row marked Merged | a3b62e8e |
| E2t95 | Merged | Epics by feature from here (E3 to E8); this epic closed, its ids kept | eec88fb0 |
| E2t95s2 | Merged | The epics list: the split's row marked Merged | b705bbce |

## E3: CI and runs

| Task | Stage | What | Merged |
|---|---|---|---|
| E3t1 | Merged | The browser lanes, the bars, the full run and the site on shared CI v1.12.0 (`cargo xtask lane`, `full`, `scan-site`); the app lanes `e2e/apps.sh` on its words | d034a046 |
| E3t1s2 | Merged | Shared CI v1.14.0: the app lanes side by side in one checkout (`beside`, `lane-turn`), its emulator-crash reader; `E2E_IOS_CHECKOUT` gone | 8af4a5a4 |
| E3t2 | Merged | The app scripts in Rust (`e2e/apps.sh`, `src-tauri/app-for.sh`, `devices.sh`, `links.sh`, `screens.sh`): shared CI's, one for every project | ee53adc3 |
| E3t2s2 | Merged | The app's call, mail and text links tested on the Android app lane (`e2e/tests/app.rs`), `src-tauri/links.sh` deleted | 71d81d36 |
| E3t2s3 | Merged | Shared CI v1.20.0's app lanes, `app-for` and `screens`: `e2e/apps.sh`, `src-tauri/app-for.sh`, `devices.sh`, `screens.sh` and `ci/lib.sh` deleted | a45cc6f0 |
| E3t2s4 | Merged | Shared CI re-pinned to `v1.20.2` (by ci, 2026-12-20): one claim a device across repos on a Mac, `categories` refuses a library with none | ee53adc3 |
| E3t2s5 | Merged | Shared CI re-pinned to `v1.22.0` (by ci, the maintainer's go, 2026-12-20): the scan's sign-in is shared CI's (`Scan.sign_in`), `xtask/src/sign_in.rs` and `http.rs` deleted; `own_lanes` and `own_command` gone | cc3c3171 |
| E3t2s6 | Merged | `serde_json` dropped from the xtask: nothing uses it since the sign-in moved to shared CI | 718d7bcc |
| E3t2s7 | Merged | Shared CI re-pinned to `v1.24.1` (by ci, the maintainer's go, 2026-12-20): `cargo xtask check` runs the xtask's fmt where `xtask/` changed | 3d24e458 |
| E3t2s8 | Merged | Shared CI re-pinned to `v1.36.0` (the maintainer's "go all", relayed by ci, 2026-12-20): the docs' pasted recipes swapped for its words (`green`, `dist`, `release-try`, `wasm-size`, `watcher`), `ci/watch.plist` deleted; the icons stay a line, no drawings as files | ab1a6095 |
| E3t2s9 | Merged | Shared CI re-pinned to `v1.39.0` (by ci, the maintainer's go, 2026-12-20): `native: None`; a new shell script refused by `cargo xtask check` | 911950c4 |
| E3t2s10 | Merged | Shared CI re-pinned to `v1.40.0` (by ci, the maintainer's go, 2026-12-23): `cargo xtask check` refuses every script tracked or new in every script language, but `scripts.allowed` (Gradle's wrapper), no kept shell here (`scripts.kept: false`); E3t3s11 can delete the guard | 9232c4cc |
| E3t2s11 | Merged | Shared CI re-pinned to `v1.41.0` (by ci, the maintainer's go, 2026-12-23): the advisories read Gradle's own for the wrapper's version (OSV), an accepted id under `### Gradle` in `.claude/deps.md`; no front-end size limit (`budget: &[]`) | cbd65dfa |
| E3t2s12 | Merged | Shared CI re-pinned to `v1.42.0` (by ci, the maintainer's "go all" on shared CI's own review, 2026-12-24): the ways a run, a lane or the scan could read green when it was not are closed; `check` lints and tests the xtask itself; a missing setting exits 2; `wasm-size` refuses beside a watch loop | 2c9bc260 |
| E3t2s13 | Merged | Shared CI re-pinned to `v1.43.0` (by ci, the maintainer's go, 2026-12-24): `green` and `dist` refuse edits not committed outside `carry_paths`, so a deploy builds only code a run has tested; the scan's raised limits fit a slow refill | 6a63f47b |
| E3t2s14 | Merged | Shared CI re-pinned to `v1.45.0` (by ci, the maintainer's go, 2026-12-24): Nuclei's templates at v10.5.4; what is downloaded is checked, Nuclei's templates by their tag's commit, every browser and driver over https alone, Firefox by Mozilla's signature (the security audit's Low finding); `setup` fetches Firefox 128 again; its copy clean under Rust 1.101's lint | cb9a03b5 |
| E3t2s15 | Merged | Shared CI re-pinned to `v1.48.0` (by ci, the maintainer's go, 2026-12-26), then one scan: `check` refuses shortcuts in Swift and Kotlin; a scan whose attacks were cut is red; `dist production` asks before it builds with placeholders left (none set here) | e7297085 |
| E3t2s16 | Merged | Shared CI re-pinned to `v1.49.0` (by ci, the maintainer's go, 2026-12-26): a run does `cargo xtask check`'s checks again on the commit, so none merges without them | a13b52ff |
| E3t2s17 | Merged 2026-12-26 | Shared CI re-pinned to `v1.50.0` (by ci, the maintainer's go, 2026-12-26): `queue` lists each pushed branch, `queue --merge` merges the green ones; this list merges row by row; a browser change with no test named is held, never red; two runs at a time a Mac; a merge moves the project's own main too | |
| E3t2s18 | Merged 2026-12-26 | The runs at a hash, their log and their watcher on the test machine, in place of the development Mac (the maintainer's "go C", relayed, 2026-12-26); a task's branch pushed by `cargo xtask push` alone | |
| E3t2s19 | Merged 2026-12-26 | Shared CI re-pinned to `v1.51.0` (by ci, the maintainer's go, 2026-12-26): where no branch waits and two merges in a row left `main` with files no run saw, the watcher runs `main` itself, with the browser tests its branches named since | |
| E3t2s20 | Merged 2026-12-26 | Shared CI re-pinned to `v1.51.1` (by ci, the maintainer's go, 2026-12-26): `main`'s own run does the checks its changes since its last green run reach, as its tests did already | |
| E3t2s21 | Merged 2026-12-26 | `CLAUDE.md`: a browser change's tests named by `cargo xtask push`, in place of a git note by hand | |
| E3t3 | Merged | The project's own scripts in Rust: the scan's sign-in `cargo xtask sign-in` in place of `security/sign-in.sh` | 1de513da |
| E3t3s2 | Merged | Shared CI's copy brought by `cargo xtask pin`, in place of `ci/pin.sh` | c34f2899 |
| E3t3s3 | Merged | The Linux app's Docker build by `cargo xtask linux`, in place of `src-tauri/linux.sh` | 9abe02de |
| E3t3s4 | Merged | `ci/check.sh` and `ci/merge.sh` deleted: `cargo xtask check` and `cargo xtask merge` alone, the project's last shell gone | 1de513da |
| E3t3s5 | Merged | `cargo xtask pin` dates the copy's files now, not at their commit, so a build before it is rebuilt (ci found a stale shared CI) | 5ca5b4c5 |
| E3t3s6 | Merged | The iPhone's icons without alpha by `cargo xtask opaque`, in place of `src-tauri/opaque.swift` | d5a86122 |
| E3t3s7 | Merged | Shared CI re-pinned to `v1.23.0` (by ci, the maintainer's go, 2026-12-20): `opaque` is shared CI's, `xtask/src/opaque.rs` and `png` gone from the xtask | cd275dec |
| E3t3s8 | Merged | The chromedriver fetched by hand with shared CI's `cargo xtask fetch-chromedriver`, in place of curl and unzip (`docs/prerequisites.md`) | f9c196ee |
| E3t3s9 | Merged | A guard: no hand-written script tracked, Gradle's wrapper aside; the server's and the installs' recipes stay shell | b56f0ca6 |
| E3t3s10 | Merged | Shared CI's new-shell check and the guard side by side: no kept shell here, the guard the stricter | a60ceb54 |
| E3t3s11 | Merged | The guard deleted: shared CI's check (v1.40.0) takes every script language and every tracked file, Gradle's wrapper allowed, no kept shell | b7b68033 |
| E3t4 | Merged | The apps' icons from four drawings in `src-tauri/icons/source/` by `cargo xtask icons`: Android's mark whole, the iPhone's at 73%, the Mac's on Apple's template | 03a6c9f4 |

## E4: security and the scan

| Task | Stage | What | Merged |
|---|---|---|---|
| E4t1 | Merged | The whole review's auth fixes: a picture only from an open session, the code step's one extractor, the email checked as kept | 2250e2e0 |
| E4t2 | Merged | The whole review of 2026-12-23, accounts and mails: a failed mail's link taken back, the reset link verifies, an address no mail can reach refused, the sender checked at boot | e0602a7d |
| E4t3 | Merged | The security audit of 17 to 24 December: a picture's colour profile bounded, a new session secret at a new password, a cut mail's link, the iPhone's camera, the deploys' copies as the app's user, the off-box backups | 06390778 |
| E4t3s2 | Merged | The deploy docs' fixes carried to the projects built from the template: the changelog (`docs/changes/2026-12-24-deploy-copies.md`) and a plan for them | 47b18aa1 |
| E4t3s3 | Merged | The deploy docs' one-time `chmod 600` on files alone, never through a link; the scan's time as it runs now | e894f2d5 |

## E5: dependencies

| Task | Stage | What | Merged |
|---|---|---|---|
| E5t1 | Merged | http 1.6.0 in the browser tests; @eslint/json 2.1.2, globals 17.15.0, prettier 3.10.2 | 318db373 |
| E5t2 | Merged 2026-12-29 | prettier 3.10.3 | |
| E5t3 | Merged | Gradle 9.9.4 with its sum, a security release (GHSA-586q-8676-p43g critical, GHSA-882j-w269-vr32 high; the maintainer's go, relayed by a sister project, 2026-12-23) | 78920f5a |
| E5t4 | Merged 2026-12-26 | tokio 1.54.2, Tauri 2.13.1, eslint 10.17.0 | |
| E5t5 | Merged 2026-12-29 | zbus 5.19.1 for RUSTSEC-2026-0724, field-offset 0.3.8 for a yanked release, both in the Linux app alone | |
| E5t6 | Merged 2026-12-30 | zbus 5.19.2 and zvariant 5.15.2 (RUSTSEC-2026-0740, -0741; the Linux app alone), minimatch 11.0.25 (GHSA-p9q2-3w37-w9wr; ESLint's) | |

## E6: the apps

| Task | Stage | What | Merged |
|---|---|---|---|
| E6t1 | Merged | The Android emulators on API 37.2 (the 16 KB page size image), emulator 37.3.10 | 70b451a0 |
| E6t1s2 | Merged | Its review: the emulator's pin and way back at 37.3.10; the renderer-crash test not retried | 23423680 |
| E6t2 | Merged | Appium 4.0.2 and its XCUITest driver 13.8.5 in the prerequisites, as the Macs run them (an alignment's gap) | 4b91c544 |
| E6t3 | Merged | The whole review of 2026-12-23, the apps: the iPhone's camera sentence, Back after Android remakes the activity, a failed page back to the start page, the Linux box's CLI | 1e5234d6 |
| E6t3s2 | Merged | The app's lost-load test really cut off: the webview offline too, as its open connections outlive airplane mode | 8052f99f |
| E6t4 | Merged 2026-12-26 | The iPhone app's scene declared, as the iOS 27 SDK asks: turned on its side it keeps clear of the camera, its test with it | |

## E7: the site

| Task | Stage | What | Merged |
|---|---|---|---|
| E7t1 | Merged | The whole review's small site fixes: 429's viewport, `PAGE_MAIN`, `noindex`, the resend page's title, the fold's marker, `busy:`'s guard | c6173d14 |
| E7t2 | Merged | A post's outcome page named by its heading, both from `pages` (`PageMeta::named`), guarded | e26d6e57 |
| E7t3 | Merged | The error page's request through `RequestHead` (guard widened), `Role::ALL`, the failed post's line drawn by the server | 22149c0c |
| E7t3s2 | Merged | A refused field marked one way (`RefusedForm`, `refused_field`): after a refused post, cleared as it passes; sign-in, the code and the deletion too, guarded | 94a8811c |
| E7t4 | Merged | The whole review of 2026-12-23, page moves: the last move asked for wins, a refused field in sight, the address kept with the page, Back across a deploy | 2596f4c7 |
| E7t5 | Merged | The whole review of 2026-12-23, the deploy docs: Rollback after a cut upload, a restore command of its own, the backup past a changing picture, the origin key once per server, staging's mail lines | f52a6319 |
| E7t6 | Merged | Back whose answer never comes loads its page plainly after htmx's 60 s, which htmx 4.0.2 can't do itself (#4274) | 46ac23e8 |

## E8: docs, skills and guards

| Task | Stage | What | Merged |
|---|---|---|---|
| E8t1 | Merged | The whole review's docs: Loco 1.4, Back, the scan's pins, the native parts, the nightly restart's row, stale CI names | 23423680 |
| E8t2 | Merged | The tests' tooling: one adb, one SDK path, one tag reader in the request tests, the browsers matched in full | 23423680 |
| E8t3 | Merged | The whole review of 2026-12-23, tests: a case rstest dropped runs again, guarded; the scan's own port read; the pages behind a sign-in in the every-page checks; the slow post on Chrome's lane | 6fbaa34f |
| E8t4 | Merged | The whole review of 2026-12-23, the small ones: a post to a missing name is the not-found page, the nightly stop's limit, helpers written twice made one, the docs' stale lines | ca2b5829 |
| E8t5 | Merged | "Leave out what you don't need" (`docs/development.md`): the template without the apps, or without the browser tests, each tried in a copy; Rust 1.101's one new clippy finding | 0ece05a1 |
| E8t6 | Merged | `docs/decisions.md` and `docs/testing.md` cut to about half: every choice, reason and way back kept, what ended in one table | 4f9d3929 |
| E8t7 | Merged | No comment in the JavaScript, its tests' too, switches a check off (one list in every sister project, the maintainer's go, 2026-12-25): `eslint-disable`, `@ts-ignore` and its kind, and `any` refused by ESLint | 4ee585d0 |
| E8t7s2 | Merged | ESLint leaves every `target/` alone, a build's in `xtask/` too (the maintainer's go, 2026-12-25) | 554a9fbd |
| E8t8 | Merged 2026-12-26 | What the coverage run of 2026-12-26 found untested, the server's part: the mailer never the stub, production's boot refused, the logs, the waits, the buckets, the migrations and `.sqlx/`; four tests that failed under load made to hold | |
| E8t8s2 | Merged 2026-12-26 | Its browser part: the page's errors proven heard, the leak check proven to count, a photo held and turned upright as it shrinks, Back after signing out and under a pressed link, a link or form that hangs, the refusal's, the bar's and the buttons' look, the app's bars; the start page's waits and parts | |
| E8t8s3 | Merged 2026-12-26 | Its apps' part: a sign-in kept through the app's end, Android's photo picker, its status icons at night, the bars' own word, a turned phone's camera side, a move the network lost, the microphone refused on the iPhone; the hand steps before a store; the three app lanes run | |
| E8t8s4 | Merged 2026-12-26 | The release build's islands woken in Chrome: the one check of the hashed, split WASM a deploy ships, by hand before each | |

# Dependency check: the starter's own list

Read by `/deps-check`. Four workspaces, each with its own lock: the root (`Cargo.lock`), the app (`src-tauri/Cargo.lock`), the browser tests (`e2e/Cargo.lock`), the project's own commands (`xtask/Cargo.lock`). The update rules: `docs/prerequisites.md`, "Updates".

## Stacks

- `/loco-deps-check`: Loco with SQLite alone (no `db-postgres`, no `compression`), its mailer, sessions of the app's own (no JWT mounted).
- `/leptos-deps-check`: Leptos islands, `--split`, `leptos_axum`; cargo-leptos.
- `/htmx-deps-check`: `public/vendor/htmx-*.min.js`, with `hx-alpine-compat` and `hx-preload`.
- `/alpine-deps-check`: `public/vendor/alpinejs-csp-*.min.js`, no plugin.
- `/tauri-deps-check`: `src-tauri/`, with `tauri-plugin-opener`; the Android and iOS projects in `src-tauri/gen/`.

## Watched

- `sqlx`: the app's own queries (`sqlx::query!` on `sql::pool`), beside Sea-ORM's; its version is the one Sea-ORM asks for.
- `lettre`: the mail's boot checks (`src/settings.rs`, `src/deploy_checks.rs`) and Loco's mailer.
- `image`: the avatar (`src/uploads.rs`), its decoding limits.
- `icu_normalizer`, `idna`: a name in NFC (`users::composed`), an address's domain in ASCII (`users::normalized_email`); both already built for validator, lettre and url.
- `tower_governor`, `governor`: the rate limits (`src/middleware/rate_limit.rs`).
- `thirtyfour`: the browser tests (`e2e/`).
- **leptos-rs/leptos#4907** (WebKit never uses `HydrationScripts`' `.wasm` preload, so Safari and the iOS app download it twice on a cold load): closed as not planned 2026-12-06, no workaround here (`src/views/layout.rs`). Ends when WebKit fixes bug 236009.

## Accepted advisories

One `###` part a kind; shared CI's advisories (`ci/shared/src/advisories.rs`) read `### npm` alone.

### Cargo

In `.cargo/audit.toml`, each with its reason:

- RUSTSEC-2024-0436, `paste` (via Leptos): unmaintained, compile-time only. Ends with a Leptos release that drops it.

### npm

npm has no ignore file: shared CI's advisories read the ids below, green while only these remain:

None since 2026-12-14.

### Allowed warnings

Which `cargo audit` prints and passes (shared CI's advisories keep them in their output):

- Unmaintained, the root lock: `chrono` (RUSTSEC-2026-0543) and `chrono-tz` (RUSTSEC-2026-0555), ours, the nightly restart's; `unsafe-libyaml` (RUSTSEC-2024-0449), through Loco's `serde_yaml_ng` and the config tests' `serde_yaml`. No fix; each ends when its user leaves it.
- Unmaintained, the app's lock, its Linux build alone: `zbus_names`, `zvariant`, `zvariant_derive` (RUSTSEC-2026-0371, -0370, -0372), through `tauri-plugin-opener`'s zbus. End with the plugin on a newer zbus.

### Yanked

None since 2026-12-14: a yanked release in a lock is taken at once, whatever its age (the maintainer's call, 2026-12-14); `pin-project-lite` 0.2.19 and `serde` 1.0.230 taken that day in all three locks. `field-offset` 0.3.6, the app's lock, its Linux build alone (through gtk), yanked and 0.3.8 taken 2026-12-29.

## Ignores gone

Each out of `.cargo/audit.toml`, the day and why, so a returning id is known:

- RUSTSEC-2026-0173, `proc-macro-error2` (via `leptos_macro`), unmaintained: gone 2026-11-06, Leptos no longer pulled it in.
- RUSTSEC-2023-0071, `rsa`, timing side-channel, and RUSTSEC-2026-0387, `crypto-bigint` 0.5, timing variability, both through jsonwebtoken in Loco's `auth`: gone 2026-11-09, the crates left with jsonwebtoken on Loco 1.3.1.
- RUSTSEC-2024-0370, `proc-macro-error`, unmaintained, and RUSTSEC-2024-0429, `glib` 0.18.5 unsound, both through Tauri's gtk-rs 0.18 in the app's Linux build: gone 2026-12-14 with Tauri 2.13.0's gtk-rs 0.19.
- GHSA-ghv9-86vm-4v8m, GHSA-m6qr-m48x-3xhh and GHSA-w3gc-668g-rf8f, `cross-spawn` 7.0.6 (via ESLint), command and argument injection on Windows: gone 2026-12-14 with 7.1.2.
- GHSA-3924-r96c-gp9w, `minimatch` 11.0.8 (via ESLint), low, a proto key past its shared cache's weighting: gone 2026-12-14 with 11.0.10.
- RUSTSEC-2026-0459, `libsqlite3-sys` 0.37.0 (via sqlx-sqlite 0.9.0), stale memory beside a crafted `-wal`: accepted 2026-11-11, gone 2026-12-02 with `libsqlite3-sys` 0.40.0.

## Workarounds

- **sqlx #4434** (a connection a full disk left inside a transaction): fixed in sqlx 0.9.1 (#4473), taken 2026-12-01, `close_stuck` gone. Its test stays: `a_transaction_sqlite_ended_leaves_the_connection_writing` (`tests/models/sql_pool.rs`).
- **tower-http #744** (`ServeDir` answers 500 for a name too long for the system, ENAMETOOLONG; 0.7.1 knows NotFound, PermissionDenied and NotADirectory alone): `files` in `src/controllers/not_found.rs` answers it with the miss. Canary: `serve_dir_alone_still_answers_a_name_too_long_with_a_500` (same file). Merged 2026-09-30, unreleased at 0.7.1; ends with the tower-http release that has it.
- **tower_governor #65** (a sub-second wait rounded down to 0, so `Retry-After: 0`): `too_many_requests` in `src/middleware/rate_limit.rs` adds a second. Its test, `a_wait_under_a_second_is_never_zero` (same file), passes either way, so the fix is watched by hand. Open on 2026-12-10; ends with the tower_governor release that rounds up, then the added second goes.
- **htmx #4147 and #4182** (`parseHTMLUnsafe` dropping Leptos's comments, then refused by older Chrome): `delete Document.parseHTMLUnsafe` in `public/js/htmx-islands.js`. #4182 fixed in htmx 4.0.2, taken 2026-12-01; ends once Chrome 156 is below the low bar.
- **leptos-rs/leptos#5024** (a lazy island whose chunk fails to load hung the islands script, every island after it asleep): fixed in Leptos 0.9.0-rc2 (#5027), taken 2026-12-18, the vendored copy gone. Its tests stay: `without_a_lazy_islands_chunk_the_islands_after_it_wake` (`e2e/tests/blocked.rs`) and `the_islands_loader_goes_on_past_an_island_that_fails` (`tests/requests/home.rs`).
- **tauri #16668** (Android's activity remade, its old webview and page left running): `onDestroy` destroys it (`MainActivity.kt` in `src-tauri/gen/android`). Its test: `a_display_size_change_leaves_one_page` (`e2e/tests/app.rs`). Ends with a Tauri release that destroys it itself (its notes read; the test passes either way); 2.13.1 does not.
- **Tauri's Back** (`AppPlugin` adds its callback to the first activity alone, so a remade one has none; read in 2.13.0's source 2026-12-23, the same in 2.13.1, no issue filed): `pageBack` in `MainActivity.kt`. Its test: the end of `a_display_size_change_leaves_one_page`. Ends with a Tauri release that adds it for each activity.
- **htmx #4274** (Back's request never timed out, `ajax()` replacing the request): `back_asked` in `src/islands/waiting.rs`; `e2e/tests/moves.rs` checks it. Ends with a release that has #4276, open 2026-12-24.
- **htmx #4193** (the history state wiped): `keep_scroll` merges `htmx: true` (`HTMX_KEY`, `src/islands/scroll.rs`); `e2e/tests/moves.rs` checks it. Ends with a release that has #4198.
- **alpinejs/alpine #4947** (the CSP build reads every global as it starts, `window.fence` among them, which Chrome reports as deprecated on every page): `fence` added to the list it skips in `public/vendor/alpinejs-csp-3.17.6.min.js`, that one condition alone. Canary: `the_parser_is_the_vendored_alpines` (`tests/requests/alpine.rs`), red once a release changes that list. Ends with a release that has #4935, open 2026-12-26: its build is then copied as it is.

## Last run

- 2026-12-30: `zbus` 5.19.2 and `zvariant` 5.15.2 in the app's lock for RUSTSEC-2026-0740 and -0741 (the Linux app alone), `minimatch` 11.0.25 (via ESLint) for GHSA-p9q2-3w37-w9wr, never an ignore.
- 2026-12-29: `zbus` 5.19.1 in the app's lock for RUSTSEC-2026-0724 (a message with an unknown header field cuts a program off from D-Bus; the Linux app alone, through `tauri-plugin-opener`), never an ignore.
- 2026-12-26: three upgrades alone, tokio 1.54.2, Tauri 2.13.1 and eslint 10.17.0, their notes read. The Tauri CLI stays at its pin, 2.13.0. Waiting: tokio 1.55.0 (2027-01-03).
- 2026-12-14, main `6f64b289`: no whole `/deps-check` yet; `/loco-deps-check` (as a workflow) and `/deps-upgrades`, then `/tauri-deps-check` before Tauri 2.13.0. Acted on: Loco 1.4.0, Tauri 2.13.0 (wry 0.58's Back passed on by the render guard), Alpine 3.17.6, AGP 9.5.3, cross-spawn 7.1.2, minimatch 11.0.10 (its advisory), the yanked serde and pin-project-lite, the files' year cache only on a file's own answers (from Loco 1.4's `spa`). A second `/deps-upgrades` at main `968603d8`. Waiting: http 1.6.0 (2026-12-15), mac_address 1.2.2 (2026-12-17, one nix), Leptos 0.9.0-rc2 (2026-12-18), Gradle 9.9.4 and chrono (2026-12-24), tokio 1.54.2 (2026-12-25), tauri 2.13.1 (2026-12-26).

# Test coverage: the starter's own list

Read by `/test-coverage`. The whole testing doc: `docs/testing.md`. The test machine and its repo: `CLAUDE.local.md`.

## Workspaces

- The root (`Cargo.toml`, `migration/` a member): `cargo nextest run`, the server's unit and request tests in `tests/`, the guards in `tests/one_job.rs`, the config in `tests/config.rs`.
- The app: `src-tauri/` (its own lock), its tests in `src-tauri/src/lib.rs`.
- The app's plugin: `src-tauri/app-mark/`, in the app's workspace, no test of its own.
- The browser tests: `e2e/` (its own lock), the helpers in `e2e/src/`, the tests in `e2e/tests/`. The helpers' own unit tests need `cargo llvm-cov nextest --manifest-path e2e/Cargo.toml --lib --ignore-default-filter`: the lanes' filter leaves them out.
- The CI's words: `xtask/` (its own lock), the settings in `main.rs`, `pin.rs` and `linux.rs` with their unit tests, run after a change there, at no hash.

## Lanes and bars

- The lanes: shared CI's (`cargo xtask lane`), their settings in `xtask/src/main.rs` (`lanes`: its table, every bar, `desktop`, `phones`, `tablets`, `main`, `high` with `all` its old name, `low`, `beta`, `apps`); the app lanes `app-android-17`, `app-ios-27`, `app-ipad-27` shared CI's too (`apps`), the app's pictures `cargo xtask screens`; a full run's halves over two Macs, `cargo xtask full m1|m5`.
- Each lane's files: `target/e2e/<lane>/` (`server.log`, `nextest.txt`, `skipped.txt`, `failures/`).
- The results log: on the test machine, named in `CLAUDE.local.md`.

## Floors

The low bar (`docs/testing.md`, "The Low Bar"): Chrome 124, Firefox 128, Safari on iOS 17.5, Chrome 124 on Android 15. The apps: `src-tauri/tauri.conf.json` and the generated projects in `src-tauri/gen/`.

## Parts

- The islands: `src/islands.rs`, `src/islands/` (`dialogs.rs`, `latest.rs`, `scroll.rs`, `shrink.rs`, `waiting.rs`).
- The views: `src/views/`, the mails in `src/views/mail.rs`.
- The stylesheets: `style/tailwind.css`, and the `<style>` in the app's start page, `src-tauri/offline/index.html`.
- The hand-written JS: `public/js/`, the start page's `src-tauri/offline/start.js`, the scripts the app runs in the page, `src-tauri/in-page/`; the type declarations `jsconfig.types.d.ts` and `tests/js/modules.d.ts`; its unit tests in `tests/js/` (`npm test`).
- The scripts' own tests: `tests/scripts.rs`, in the suite.
- The scripts: `xtask/src/{pin,linux}.rs` (shared CI's copy, the Linux app's Docker build; their unit tests in the xtask crate); `opaque` (the iPhone's icons without alpha) is shared CI's, run in `tests/scripts.rs`.
- The native files: `MainActivity.kt` and `RenderGuard.kt` in `src-tauri/gen/android`, the rest of `gen/` Tauri's; the iPhone's plugin `src-tauri/app-mark/` (`AppMarkPlugin.swift`, its crate) and `main.mm`, Tauri's.
- The Linux app's build box: `src-tauri/linux/Dockerfile`, checked by its build alone (`cargo xtask linux`).
- The config: `config/*.yaml`, `src-tauri/tauri.conf.json`, the Android manifest; no `capabilities/`.

## Scans

- `cargo xtask scan` (shared CI's, `security/README.md`): ZAP 2.17.1's plan, signed in as an admin and attacking, and Nuclei v3.11.1 in Docker, the templates at v10.5.4, against a throwaway site (`cargo xtask scan-site`); ZAP's plan `security/zap.yaml`, Nuclei's options shared CI's. Its own attacks: five forged cross-site posts to `/forgot`, each with the answer it must get, and the server log's count of the refusals. Reports in `target/security/`; each run's date and hash in the results log.

## None here

- Shaders: none.
- Native unit tests: none.
- The app lanes (`cargo xtask lane apps`: `app-android-17`, `app-ios-27`, `app-ipad-27`, named `app`, `app-ios`, `app-ipad` until 2026-12-09) only on the maintainer's word; each run in the results log.
- Push, widgets, extensions: none.

## Hand checks

`docs/testing.md`, "Manual Testing".

## Maps so far

- 2026-12-26, before its gaps' tests: 889 behaviours, 590 tested, 117 partly, 82 untested, 27 by hand only, 73 with none needed. Lines: the server 81.5% (560 tests; the islands, which only a browser runs, the lowest), the app's Rust 89.1% (50), the browser tests' helpers 21.5% (22), the JS 100% (49). Not run: the server under the lanes, the routes no lane opens, the clean builds at the floors, mutation.
- 2026-12-26, its gaps' tests merged the same day, not mapped again: the server's suite 576 tests, the app's Rust 52, the browser tests' helpers 24, the JS 52; the three app lanes run in full, 21, 13 and 13. Left untested on purpose: a second renderer crash within a minute, the iPhone's backup. Open: the iPhone app's insets once turned (`docs/development.md`, "The app").

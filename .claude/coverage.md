# Test coverage: the starter's own list

Read by `/test-coverage`. The whole testing doc: `docs/testing.md`. The test machine and its repo: `CLAUDE.local.md`.

## Workspaces

- The root (`Cargo.toml`, `migration/` a member): `cargo nextest run`, the server's unit and request tests in `tests/`, the guards in `tests/one_job.rs`, the config in `tests/config.rs`.
- The app: `src-tauri/` (its own lock), its tests in `src-tauri/src/lib.rs`.
- The browser tests: `e2e/` (its own lock), the helpers in `e2e/src/`, the tests in `e2e/tests/`.

## Lanes and bars

- The lanes: shared CI's (`cargo xtask lane`), their settings in `xtask/src/main.rs` (`lanes`: its table, every bar, `desktop`, `phones`, `tablets`, `main`, `high` with `all` its old name, `low`, `beta`, `apps`); the app lanes `app-android-17`, `app-ios-27`, `app-ipad-27` by `e2e/apps.sh`; a full run's halves over two Macs, `cargo xtask full m1|m5`.
- Each lane's files: `target/e2e/<lane>/` (`server.log`, `nextest.txt`, `skipped.txt`, `failures/`).
- The results log: on the test machine, named in `CLAUDE.local.md`.

## Floors

The low bar (`docs/testing.md`, "The Low Bar"): Chrome 124, Firefox 128, Safari on iOS 17.5, Chrome 124 on Android 15. The apps: `src-tauri/tauri.conf.json` and the generated projects in `src-tauri/gen/`.

## Parts

- The islands: `src/islands.rs`, `src/islands/` (`dialogs.rs`, `shrink.rs`, `waiting.rs`).
- The views: `src/views/`, the mails in `src/views/mail.rs`.
- The stylesheet: `style/tailwind.css`.
- The hand-written JS: `public/js/`, its unit tests in `tests/js/` (`npm test`); the app's start page `src-tauri/offline/index.html`.
- The scripts' own tests: `tests/scripts.rs`, in the suite.
- The scripts: `e2e/apps.sh` (the app lanes), `xtask/src/{sign_in,pin,linux}.rs` (the scan's sign-in, shared CI's copy, the Linux app's Docker build; their unit tests in the xtask crate), `src-tauri/{app-for,devices,links,screens}.sh`, `src-tauri/opaque.swift` (a build script).
- The native files: `MainActivity.kt` and `RenderGuard.kt` in `src-tauri/gen/android`, the rest of `gen/` Tauri's; the iPhone's plugin `src-tauri/app-mark/` (`AppMarkPlugin.swift`, its crate).
- The config: `config/*.yaml`, `src-tauri/tauri.conf.json`, the Android manifest; no `capabilities/`.

## Scans

- `cargo xtask scan` (shared CI's, `security/README.md`): ZAP 2.17.1's plan, signed in as an admin and attacking, and Nuclei v3.11.1 in Docker, the templates at v10.5.3, against a throwaway site (`cargo xtask scan-site`); ZAP's plan `security/zap.yaml`, Nuclei's options shared CI's. Its own attacks: five forged cross-site posts to `/forgot`, each with the answer it must get, and the server log's count of the refusals. Reports in `target/security/`; the passive baseline's last run 2026-12-01, green; the plan's first run under way (2026-12-02).

## None here

- Shaders: none.
- Native unit tests: none.
- The app lanes (`cargo xtask lane apps`: `app-android-17`, `app-ios-27`, `app-ipad-27`, named `app`, `app-ios`, `app-ipad` until 2026-12-09) only on the maintainer's word; first run 2026-12-02, all green (`app` 5, `app-ios` 3, `app-ipad` 3).
- Push, widgets, extensions: none.

## Hand checks

`docs/testing.md`, "Manual Testing".

## Maps so far

None yet.

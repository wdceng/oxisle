---
name: e2e
description: Use when running, reading or fixing this starter's browser tests (`cargo xtask lane`, shared CI's, the apps' too; the eighteen browser lanes and the three app lanes, the Simulators, emulators and Appium). The starter's one browser is Chrome (xtask/src/main.rs's lane): a browser change's own tests run there by its commit's hash and its lane note; every other lane and bar only when the maintainer calls for it.
---

# Browser tests

What each test covers, the lanes and their ports: [docs/testing.md](../../../docs/testing.md), "Browser tests" and "The Low Bar". The drivers, Simulators and emulators: [docs/prerequisites.md](../../../docs/prerequisites.md).

## When

- **A browser change** (a path in `xtask/src/main.rs`'s `browser_paths`: the islands, the views, `render.rs`, `public/`, `style/`, `e2e/`): its own tests on Chrome, those alone, on the task's commit, by its hash, before its merge (Running a change's own tests, below).
- **Every other lane, every bar:** only when the maintainer asks ("run e2e", "run the lanes"). A go on a change is not a go to run them.
- While developing: write the test and compile it, `cd e2e && cargo fmt --check && CARGO_TARGET_DIR=../target/claude-e2e cargo clippy --all-targets -- -D warnings`. A plan lists it as "written, not run".

## Where

- A full run over two Macs: `cargo xtask full m1` on the test machine and `cargo xtask full m5` on the development Mac, each in a checkout of its own at the commit, three rounds (docs/testing.md, Browser tests).
- A test machine with 48 GB or more: `high` (`all` its old name) runs the eight top lanes at once (the settings' `big_mac`). Then `low` (two batches on every Mac) and `beta`, one after another, never two families at once.
- A smaller Mac: `main`, then `tablets`; never all eight at once (a 24 GB Mac ran out of memory, 2026-10-12).
- Never beside another project's run: the apps on this stack share the Simulators and the emulators. `cargo xtask lanes-running` first.
- A Safari lane refuses while Safari or Safari Technology Preview is open.
- The app lanes (`apps`: `app-android-17`, then `app-ios-27`, then `app-ipad-27`, each named by its system, `apps` in xtask/src/main.rs) run alone (the settings' `alone`) but for Android's beside one iOS app lane (`beside`): `apps` runs Android's beside the iPhone's, then the iPad's, one app build at a time.
- A test machine of the maintainer's own, and how a commit reaches it, is in `CLAUDE.local.md` where there is one.

## Running a change's own tests, by hash

A commit's tests run by its hash in the run checkout (`run_repo` on `run_mac`, `xtask/src/main.rs`), never the working folder: the watcher there runs the suite, then the project's lane with the tests named ([docs/testing.md](../../../docs/testing.md), The runs at a hash).

- **A browser change names its tests** as it is pushed, one word, a part of a test's name (`swaps::`), never an `-E` expression, which matches none; without one the run is held. A plain `git push` never reaches the runs:

```bash
cargo xtask push <branch> --lane <part of a test's name>
```

- **Its verdict,** waited for:

```bash
cargo xtask wait <hash>
```

- **Or by hand,** on the run Mac, where the watcher can't; several parts a run each:

```bash
cd ~/Developer/<project>-ci-suite && git fetch -q origin <branch> && cargo xtask run <hash> <branch> --lane <part of a test's name>
```

- **The verdict is the lane's line** in the results log, written by shared CI's `lane-lines` from its boot line and its `==` counts, never a bar's exit code: green is booted, `0 failed` and a test run, flaky reported beside it.

## Running by hand: a probe or a full bar

`cargo xtask lane` in a folder by hand only for a probe or a full bar the maintainer called for, started in the background (`run_in_background`), its output to a file, never waited on.

The three bars, one after another:

```bash
caffeinate -dimsu zsh -lc "cargo xtask lane high > /tmp/starter-e2e-high.log 2>&1; cargo xtask lane low > /tmp/starter-e2e-low.log 2>&1; cargo xtask lane beta > /tmp/starter-e2e-beta.log 2>&1"
```

One lane, one test file, the start gaps shrunk:

```bash
caffeinate -dimsu zsh -lc "E2E_DEVICE_GAPS=\"5 5 5 5 5\" E2E_STAGGER=1 cargo xtask lane android moves"
```

- **A rerun of one lane or one test shrinks the gaps** (`E2E_DEVICE_GAPS`, `E2E_STAGGER`), or minutes go to waiting.
- **Wait on the background task's notice,** never on a loop of `pgrep -f`: it matches the waiting command itself.

## Reading a run

- **A bar's exit code is no verdict,** each lane's line is.
- **Each lane's line in the results log comes from shared CI's `lane-lines`**, from its boot line and its `==` counts, written by its `line` as a run writes its own, never a grep of the `==` lines; a bar or a lane that said nothing gets a "did not run" line. In the run checkout at the hash, for the high bar's log (the others the same with their file):

```bash
cd ~/Developer/oxisle-ci && said=$(cargo xtask lane-lines /tmp/starter-e2e-high.log); while read -r ran verdict counts; do cargo xtask line "$ran" "$verdict" "$counts"; done <<<"${said:-high red did not run, the lane said no word (/tmp/starter-e2e-high.log)}"
```

- In a lane's output, before its `==` line, "booted <lane> in N s" or "did not boot <lane>: why"; `engine:` under it, what the tests ran on; `BROKEN` for a lane whose driver stopped opening sessions or whose pages stopped answering, the tests it never ran in its `not-run.txt`.
- **Flaky is not passed:** report it with its lane; a second run of that lane alone says whether it's the test or the load.
- `target/e2e/<lane>/`: `run.txt`, `server.log`, `driver.log`, `skipped.txt` (each skip with its reason), `failures/` (`<test>.txt` with the address and what failed, `.png`, `.html`, `.server.log`); a Simulator that would not boot: `boot-why.txt`.
- I read the logs and report; the maintainer gets no `tail -f` or watch command.

## A failure

- **In one browser: probe first.** A small probe test that prints what the page saw (the events, the element on top, the address, the history state); run it, name the cause with evidence, then fix the harness or the site. A guess in the islands app on this stack (2026-10-10) broke three browsers that had passed.
- **In several browsers:** suspect the site first, then the harness.
- **A site bug is fixed,** not only reported, and named in the summary with its cause.
- **A departure from the islands app's code** (`public/js/`, the harness) is tested on its lanes before it counts: passing `parseHTMLUnsafe` options broke every swap in Chrome 145 (2026-10-29).
- After any harness change (`e2e/src/`, a shared CI pin), rerun the lanes that passed before, not only the one that failed.

## Already handled, don't fix again

Chrome's slow first start (`DevToolsActivePort`, retried once, `e2e/src/session.rs`); a Simulator's lost runtime profile after a Mac restart (`code=401`, CoreSimulator restarted and the boot retried); a Simulator whose first session fails (restarted once, `boot-why.txt`); the emulators' Vulkan (off: MoltenVK crashed); Safari open on the Mac (refused, "Safari is open"); a crashed emulator (named in the summary with its report); a missing or outdated driver for Chrome, Edge, the betas or an emulator's Chrome (fetched by the lane, named only where the fetch fails); the top bar's emulator Chrome updating mid-lane (the Play Store on at boot, then off for the run).

## Known on the devices

- iOS: after an Xcode update, `sudo xcodebuild -runFirstLaunch` first (docs/prerequisites.md). Xcode 27 has no Simulator app: its window is DeviceHub. For `app-ios-27` and `app-ipad-27`, WebDriverAgent built again too (docs/prerequisites.md, the iOS app's lanes).
- Android, the low bar: the emulators' Play Store is off and their Chrome the image's 124; the lane stops a low lane whose Chrome is anything else ("the low bar's Chrome is …"). The fix is in docs/testing.md, The Low Bar, and the translate offer goes off again after it.
- Android: emulator 37.2.13 crashed every lane in its OpenGL layer; 37.3.10 runs them, the way back in docs/prerequisites.md. `E2E_EMULATOR_GPU=swiftshader_indirect` draws in software for a probe.
- Android: Chrome's "Translate page?" bubble eats the first tap outside it. A bubble in a failure's screenshot means that AVD has the offer on (Settings › Languages).

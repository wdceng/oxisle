# Development

Day-to-day commands and a few traps. First time here? Start with "Run it in
five minutes" in `README.md`.

## Where things are

| To change | Look in |
|---|---|
| A page | `src/views/` |
| Something interactive (an island) | `src/islands.rs` |
| A URL | `src/controllers/` |
| The database | `migration/`, then refresh the query cache (below) |
| A query | `sqlx::query!` on `sql::pool(&ctx)` (`src/sql.rs`) |
| Loco's users model | `src/models/` |
| The e-mails | HTML: `src/views/mail.rs`. Subject and text: `src/mailers/auth.rs` |
| Styling | Tailwind classes in the views; app-wide in `style/tailwind.css` |
| A static file | `public/` |
| Settings per environment | `config/*.yaml` |
| The app on desktops and phones | `src-tauri/` |

Adding a page or an island: "Add a page or an island", below.

## Run

The dev loop for this Mac only, after freeing an old loop's 5150 and 5159:

```bash
lsof -t -i tcp:5150 -i tcp:5159 -a -c app -c cargo-lep | xargs kill; cargo leptos watch --split -- start
```

The same, for every device on the network:

```bash
lsof -t -i tcp:5150 -i tcp:5159 -a -c app -c cargo-lep | xargs kill; BINDING=0.0.0.0 cargo leptos watch --split -- start
```

Open http://localhost:5150. Save a file and the page updates by itself, like
hot reload. Strictly it's live reload: a Rust change reloads the whole page,
a change to `style/tailwind.css` swaps in without one. Real hot reload needs
nightly Rust, so we don't use it.

Keep the `-- start`. Without it the app only prints its help.

Keep `--split` on every cargo-leptos command. Without it no island runs, and
the server refuses to start ("Lazy islands" below).

**On your phone:** use the second command, get your Mac's address with
`ipconfig getifaddr en0` and open `http://<address>:5150`. Allow `app` if
the firewall asks. The phone doesn't reload by itself, so refresh by hand.
Only do this on a network you trust.

**Server only**, without rebuilding the wasm or the CSS. Run it once:

```bash
cargo loco start
```

- **Its islands don't wake:** `cargo loco start` builds the server without
  cargo-leptos's debug `--cfg erase_components`, so its pages lack the
  hydration markers. For islands, the binary cargo-leptos built:
  `./target/debug/app start`.

Or restart it on every change (needs cargo-watch):

```bash
cargo loco watch
```

Run one loop at a time, they share port 5150, and the watch loops 5159 for
the live reload (`reload-port` in `Cargo.toml`, the block's last port). The `lsof` above stops an old loop's
`app` and `cargo-leptos` alone, never another program on those ports. Another
port: `PORT=5151 cargo leptos watch --split -- start`.

- **"Reload TCP port 127.0.0.1:5159 already in use":** another copy of
  this template keeps the same block. Give each project its own block
  (`docs/decisions.md`): `site-addr` and `reload-port` in `Cargo.toml`,
  the CSP's `connect-src` and the deploy docs' ports move together, and
  `tests/config.rs` fails on one moved alone.

Find the running app:

```bash
ps aux | grep 'app start'
```

Watch it:

```bash
top -pid <PID>
```

## Inspect

Every URL:

```bash
cargo loco routes
```

Which middleware is on:

```bash
cargo loco middleware
```

The same, with settings:

```bash
cargo loco middleware -c
```

Check config and environment:

```bash
cargo loco doctor
```

Another environment:

```bash
LOCO_ENV=staging cargo loco middleware
```

Try an edited copy of `config/`:

```bash
LOCO_CONFIG_FOLDER=/path/to/copy cargo loco start
```

## Lint and Format

The checks a task passes before its commit, at once, as far as its
change reaches; prints `green:` and what ran, or the first that failed
and its output's file:

```bash
cargo xtask check
```

- **What it runs:** fmt's check and both halves' clippy always; the
  browser tests' crate's fmt and clippy where `e2e/` changed; the app's
  (`src-tauri/`, its whole workspace) where it changed; `npm run lint`
  where JS, a `jsconfig`, `package.json` or a stylesheet changed.
  Changed since the branch left main, committed or not. A hand-written
  script, tracked or new, is refused first, and a shortcut in the app's
  Swift or Kotlin (below).
- **Its builds go to `target/claude`,** whatever `CARGO_TARGET_DIR`
  says, apart from the watch loop's `target/`. The runs and the lanes
  (`cargo xtask run`, its watcher, `cargo xtask lane`, `cargo xtask
  full`) drop a
  `CARGO_TARGET_DIR` they are given and build in the checkout's own
  `target/`.
- **The values,** in `xtask/src/main.rs`: the folder
  (`check_target`), the browser half's crates where they are crates
  of their own (`wasm_packages`, one `-p` a name; none here: the
  root's), the browser tests' crate (`e2e`), the lint's paths
  (`lint_paths`).

Each one alone:

Format:

```bash
cargo fmt
```

- `cargo fmt` and `cargo sqlx prepare` may rewrite files; a `cargo fmt`
  goes in a commit of its own.

Clippy on the server half, every crate of the workspace (`migration`
too), as `cargo xtask check` runs it:

```bash
cargo clippy --workspace --all-targets -- -D warnings
```

Clippy on the browser half:

```bash
cargo clippy --lib --target wasm32-unknown-unknown --no-default-features --features hydrate -- -D warnings
```

The stylesheet, the JS and the JSON by ESLint (`eslint.config.mjs`), the
two helpers in `public/js/` by TypeScript (`jsconfig.json`, the page's
globals), the JS unit tests too (`jsconfig.node.json`, Node's
globals, kept apart so a page's script can't reach them), then the JS
unit tests and Prettier's check (`npm install` once, Node 24+):

```bash
npm run lint
```

The wasm32 clippy checks the browser half. It's the only one that sees
island code, and it fails if a server-only dependency leaks out of the
`ssr` gate: the normal build and tests compile the server alone.

- **A Baseline finding on a feature a browser can do without** gets
  `/* eslint-disable css/use-baseline */` … `/* eslint-enable … */`
  around those lines alone, with the reason (`@property` in
  `style/tailwind.css`).
- **A global a helper reads** (from Leptos, htmx) gets its type in
  `jsconfig.types.d.ts`, never an `any`.
- **No comment switches a check off in the JS** (`public/js/`,
  `src-tauri/`, `tests/js/`): `eslint-disable` does nothing there, and
  `@ts-ignore`, its kind, the type `*` and the word `any` are errors, in a
  plain comment too. `string|*` and `*[]` still pass.
- **No shortcut in the app's Swift and Kotlin** (`src-tauri/`): a forced
  unwrap (`x!`, `as!`, `try!`, a `T!`, Kotlin's `!!`) is refused outside
  tests; a silenced warning or an unsafe word needs
  `// shortcut kept: <why>` on the line right above it, in tests too
  (`cargo xtask check`, `shortcuts`; the words in `ci/shared/README.md`).
- **A mistyped class** (`text-primay`) is caught by nothing: Tailwind
  writes no CSS for it and says nothing. Look at the page.

## Database and Tasks

Which migrations ran:

```bash
cargo loco db status
```

Run new ones:

```bash
cargo loco db migrate
```

Wipe and rebuild (development only):

```bash
cargo loco db reset
```

Regenerate `src/models/_entities/` (needs sea-orm-cli):

```bash
cargo loco db entities
```

Run a task; `cargo loco task` lists them:

```bash
cargo loco task
```

The first admin, from the command line alone (`src/models/roles.rs`); no
password typed, so none lands in the shell's history: it prints a link
that sets one, valid 30 minutes, once (a lost one: a new one from
`/forgot`). An admin's alone: a member needs `password:`, its address
checked by the welcome mail:

```bash
cargo loco task user:create email:admin@example.com name:Admin role:admin
```

A member with a password, the welcome mail sent and its address to verify:

```bash
cargo loco task user:create email:user@example.com name:User password:a-long-password
```

Migrations also run on every start, so you rarely need `migrate`. The
database is `app_development.sqlite`: delete it any time, the next start
makes a new one.

### After a migration, or a new or changed query

The app's own queries are SQLx `query!` macros, checked at compile time
against the schema (`architecture.md`, "Sea-ORM and SQLx"). Every build
reads that schema from the committed `.sqlx/` cache, never a database:
`SQLX_OFFLINE = "true"` in `.cargo/config.toml` makes sure of it, on every
machine and in the server build. The one step that touches the database is
`cargo sqlx prepare`, so after a schema or query change, refresh the cache.

The schema first:

```bash
cargo loco db migrate
```

Then the cache, from a copy of the database; it prints the migration it
read:

```bash
cargo xtask prepare
```

Commit `.sqlx/` with the change: a build whose query is missing from the
cache fails, every build being offline.

- **Never the database itself:** shared CI's `prepare` copies it with its `-wal` and
  `-shm` (a migration just applied can sit in the WAL alone) to a scratch
  folder, runs `cargo sqlx prepare` over every target there, and removes
  the copy. A running server holds the file.
- **Refused where the copy lacks the newest migration:** apply it first.
  A failed prepare says how `.sqlx/` comes back.
- **The values,** the settings' `prepare` (`xtask/src/main.rs`): the
  database and the migrations' folder; it builds in `check_target`.
- **Never `export DATABASE_URL`.** Every server's config reads it. Set it
  on the one command. The tests read `TEST_DATABASE_URL` alone, never it,
  so `cargo test` can't wipe that database (guarded in `tests/config.rs`).
- **Checking against the live database** while you write a query: put
  `SQLX_OFFLINE=false DATABASE_URL=sqlite://app_development.sqlite` in front
  of `cargo check --all-targets`. A wrong column then fails the build with
  `no such column`.

## Tests

All, the usual way: faster than `cargo test`, the same tests:

```bash
time cargo nextest run
```

Those whose name holds a word:

```bash
cargo nextest run reset
```

All, the plain way:

```bash
cargo test
```

All, with each file's coverage, only on the maintainer's word:

```bash
cargo llvm-cov nextest --summary-only
```

No server or browser needed. The browser tests and more: `testing.md`.

## Release Builds

Built and served on http://localhost:5153 until Ctrl-C, on a database of
its own (`target/release-try.sqlite`); a deploy's own build is
`cargo xtask dist <deploy>` (the deploy docs):

```bash
cargo xtask release-try
```

Both build with `LEPTOS_HASH_FILES=true`. It puts a hash in the file names
(`app.<hash>.css`) and writes `hash.txt` next to the binary, so production
can cache files for a year. Without it, visitors get stale files.

Both build into `target/site-release` too (`Release.site_root`,
`xtask/src/main.rs`). The watch loop owns `target/site`; a release build
there would replace its files with hashed ones. Kept apart, both can run
at once.

You get `target/release/app`, `target/release/hash.txt` and
`target/site-release/`.

### WASM size

Each file's size, raw and gzipped (Caddy sends gzip or zstd), from a
release build of the browser half alone; never while a watch loop runs:

```bash
cargo xtask wasm-size
```

The budget, today's sizes (2026-12-02, gzipped): the main `app.<hash>.wasm`
60 KB, its JS glue 6.4 KB, the lazy `IslandsCheck` chunk 9.4 KB, the split
loader 0.9 KB. A change that grows the main file past it says why in its
plan, and the budget moves with a dated line in `docs/decisions.md`.

- **A lazy chunk's browser calls stay in the main file:** Leptos's split keeps every `web-sys` import in the main WASM, so a `web-sys` feature costs every page.
- With no island the WASM is about 28 KB gzipped; the first brings in the Leptos runtime, about 52 KB. More islands cost much less, and a lazy one only on the pages that render it.

### For a Linux server

The server part is built natively with `cargo zigbuild`: Zig links it for
Linux, no container.

The site files and `hash.txt`:

```bash
LEPTOS_HASH_FILES=true LEPTOS_SITE_ROOT=target/site-release cargo leptos build --release --split --frontend-only
```

The server, into `target/zig/x86_64-unknown-linux-gnu/release/app`:

```bash
CARGO_TARGET_DIR=target/zig cargo zigbuild --release --target x86_64-unknown-linux-gnu.2.31
```

- `.2.31` is the oldest glibc the binary needs (Step 0 in `production.md`).
- `target/zig` keeps this build apart from the Mac's own, so neither
  rebuilds the other.
- For the dev server, `--profile dev-server` instead of `--release`: it
  builds faster. Staging and production build `--release`, both lines and
  `dist/` in one: `cargo xtask dist staging|production`.
- Full steps in `dev-server.md`, `staging.md` and `production.md`.

**Keep `strip = true` on every profile you deploy.** Zig's linker doesn't
merge debug strings: line tables made a sister app's binary 2 GB.

**`ignoring deprecated linker optimization setting "1"` is harmless.**
rustc passes `-O1`, Zig's linker ignores it.

## Lazy islands

`#[island(lazy)]` moves an island out of the main wasm into a chunk of its
own, fetched only by a page that renders it. `IslandsCheck` on the home page
is one (`src/islands.rs`).

Which cargo-leptos this machine has (0.3.13, the pin):

```bash
cargo leptos --version
```

- **`--split` on every cargo-leptos command:** the watch loop, local
  builds, deploys, CI. Without it the main script imports a module that
  doesn't exist, so no island runs on any page. The server checks at boot
  and refuses that build (`src/assets.rs`).
- **Lazy when only some pages use it.** An island on every page saves
  nothing as lazy. Render an island only where it's needed: rendered means
  fetched.
- **`hash.txt` gains `split:` and `manifest:` lines.** It travels with the
  binary as before.

**Why 0.3.13.** The pin, the same in every project; 0.3.12 was the first
release past cargo-leptos 0.3.11's two bugs with `--split` and hashed
names (`--locked` takes its lock): the
main `.js`/`.wasm` kept their old names after the loader's name was
written into them ([#690](https://github.com/leptos-rs/cargo-leptos/issues/690)),
and the loader's imports came out in random order, new names on every
build ([wasm-split #79](https://github.com/WorldSEnder/wasm-split-prototype/issues/79)).
The watch loop doesn't hash, so they showed only in release builds.
`.github/workflows/ci.yaml` checks that two hashed builds give the same
names and that the main script names a loader that exists; GitHub
Actions is off here, so nothing runs that check today.

## Environments

`LOCO_ENV` picks the file in `config/`. There's no `.env` file, secrets come
from environment variables.

| Environment | For | Files from | Browser cache | Host |
|---|---|---|---|---|
| `development` | your machine (default) | `target/site` | rechecks every time | `http://localhost:5150` |
| `test` | `cargo test` | none | none | `http://localhost:5150` |
| `e2e` | the browser tests (`cargo xtask lane`) | `target/e2e/site` | rechecks every time | `http://localhost:5160`, a lane each from there |
| `dev-server` | development copy online, debug logs, mail placeholders | `site/` | 60 s | `server.host` in the config |
| `staging` | test copy online, production's shape | `site/` | 60 s | `server.host` in the config |
| `production` | live site | `site/` | one year | `server.host` in the config |

The host is where links in e-mails point. It's used exactly as written, no
port added, so if you run locally on another port, change it in
`config/development.yaml` too.

With a one-year cache, a changed file needs a new URL:

- **CSS, JS, wasm:** release builds put a hash in the name.
- **Everything in `public/`:** `build.rs` hashes each file and generates a
  constant for it in `paths::assets`, in modules that follow the folders
  (`paths::assets::favicon::APPLE_TOUCH_ICON_PNG`). Drop a file anywhere in
  `public/`, link it through its constant, done. Replacing it changes only
  its own `?v=`. A page that links a `public/` file as a plain string fails
  the links test.
- **A file named in `style/tailwind.css`** (a self-hosted font, say)
  carries the `?v=` written out. Replace it and `cargo test` fails with the
  exact value to paste.

### On the server

Deploying, the server layout and the systemd unit: `dev-server.md`,
`staging.md` and `production.md`. Each one is a single file you follow top
to bottom.

## Add a page or an island

A page, `/about` from the home page:

1. Copy `src/views/home.rs` to `src/views/about.rs`, rename the component,
   add `pub mod about;` to `src/views/mod.rs`.
2. Copy `src/controllers/home.rs` to `src/controllers/about.rs`, point it
   at the component, set its `PageMeta` title and the URL in `routes()`,
   add `pub mod about;` to `src/controllers/mod.rs`.
3. In `src/app.rs`, `fn routes`: add `.add_route(controllers::about::routes())`.
4. A public page gets a line in `PUBLIC_PAGES`
   (`src/controllers/public_pages.rs`), which `/llms.txt` and
   `/sitemap.xml` read, and names its own `canonical`.

`cargo loco routes` lists every URL.

An island, for what htmx and Alpine can't do:

- **In `src/islands.rs`,** the only file also compiled for the browser: an
  island anywhere else renders but never runs.
- **Its window listeners removed in `on_cleanup`,** which runs when htmx
  swaps it out (`$$dispose`, `htmx-islands.js`).
- **Something scheduled again and again through a `Job`,** never Leptos's
  `set_timeout`, `set_interval` or `request_animation_frame`, whose
  callbacks the tab would keep. A test fails on them.
- **`#[island(lazy)]` when only some pages use it,** as `IslandsCheck`
  (with the plain `island` for tests).
- **Content comes in as `children`:** it renders on the server and never
  goes to the browser. **Props are plain data:** a `String`, a number, a
  struct with `Serialize` and `Deserialize`. **Nothing server-only,** like
  the database: the page's handler passes it in as props, or htmx asks
  the server for HTML.

Then clippy on both halves (Lint and Format, above).

## Generators

- **Generators are welcome, but never in the repo itself.** Run
  `cargo loco generate …`, `sea-orm-cli` and the like in a scratch
  `git worktree` of the current branch, then bring each new file and each
  change to an existing file (`src/app.rs`, `mod.rs`, migrations) over with
  your editing tools. Say what the generator wrote and what you changed
  after. Delete the worktree. A generated mailer's Tera templates are not
  brought over (the mailers row of `CLAUDE.md`, "Where this project
  differs from Loco's guide").

## The app

macOS: the `.app` in `src-tauri/target/release/bundle/macos/`:

```bash
cd src-tauri && cargo tauri build --bundles app
```

Windows: the `.exe` in `src-tauri/target/x86_64-pc-windows-msvc/release/`:

```bash
export PATH="/opt/homebrew/opt/llvm/bin:$PATH" && cd src-tauri && cargo tauri build --no-bundle --runner cargo-xwin --target x86_64-pc-windows-msvc
```

Linux: the AppImage in `src-tauri/target/linux/x86_64/`, built in a Docker
box of Ubuntu 22.04 (Docker running; about 15 min the first time, 3 after);
`LINUX_ARCH=aarch64` for arm64:

```bash
cargo xtask linux
```

An iPhone or iPad Simulator, picked from the list:

```bash
cd src-tauri && cargo tauri ios dev
```

The Android emulator (start one first) or a phone on USB:

```bash
cd src-tauri && cargo tauri android dev
```

The app on the eight devices and this Mac against the dev loop, booted
where not up, photographed; `--https://<site>` for another (`testing.md`,
"The app on the phones"):

```bash
cargo xtask screens
```

The build for TestFlight and the App Store, `version` raised first
(below), signed for App Store Connect, the first one making the Apple
Distribution certificate and its profile; it ends with the `.ipa`'s path,
which Apple's Transporter app uploads, dragged in. Needs your Apple team
(below):

```bash
cd src-tauri && cargo tauri ios build --export-method app-store-connect
```

The upload key for Google Play, once, on the Mac that uploads; it asks
for a password, kept in a password manager, and the file is backed up:

```bash
keytool -genkey -v -keystore ~/upload-keystore.jks -keyalg RSA -keysize 2048 -validity 10000 -alias upload
```

`src-tauri/gen/android/keystore.properties`, written by hand and never
committed (`gen/android/.gitignore`); the release is signed only where it
exists:

```properties
password=<the upload key's password>
keyAlias=upload
storeFile=/Users/<you>/upload-keystore.jks
```

The Play Store bundle, the phones' two architectures, in
`src-tauri/gen/android/app/build/outputs/bundle/universalRelease/`:

```bash
cd src-tauri && JAVA_HOME=$(/usr/libexec/java_home -v 21) cargo tauri android build --aab --target aarch64 --target armv7
```

The bundle signed, "jar verified.":

```bash
jarsigner -verify src-tauri/gen/android/app/build/outputs/bundle/universalRelease/app-universal-release.aab
```

The bundle's library stripped, "stripped" at the line's end (Cargo's
release profile does it, `strip = true`; Tauri's Gradle template strips
nothing itself, tauri#15884 and #16173):

```bash
unzip -p src-tauri/gen/android/app/build/outputs/bundle/universalRelease/app-universal-release.aab base/lib/arm64-v8a/libapp_native_lib.so | file -
```

The bundle uploaded in Play Console (Test and release, Testing, Internal
testing, Create new release). Before it goes to the testers, read Play's
pre-launch report (Test and release, Testing, Pre-launch report,
Overview, Stability): Play runs it by itself on every upload, installing
the bundle on its lab's devices and crawling the app. A crash there is
fixed before the release is rolled out. It sees the site as a visitor:
an islands app on this stack found it can't sign in through the webview.

This Mac's debug key's SHA-256, one line, for the dev-server's and
staging's asset links only (below):

```bash
keytool -list -v -keystore ~/.android/debug.keystore -alias androiddebugkey -storepass android | awk '/SHA256:/ {print $2}'
```

Every app icon again, after a drawing in `src-tauri/icons/source/`
changes (Icons, below), a line a set with its number of files:

```bash
cargo xtask icons
```

The desktops and the phones run the same app: `run` in `src-tauri/src/lib.rs`.

- One window showing the live site, so every deploy shows at once. The app
  is rebuilt only when `src-tauri/tauri.conf.json`, the start page or the
  icon changes.
- The window opens the start page built into the app,
  `src-tauri/offline/index.html`: "Connecting…", then the site once its
  `/up` answers `ok`. Until then it says whether the internet or the site
  is down, with "Try again" and a check every 5 s.
- **The address is in two places:** `SITE` in the start page's script
  (`src-tauri/offline/start.js`, linted and unit-tested by `npm run lint`) and
  `connect-src` in `tauri.conf.json`. `tests/config.rs` fails when they
  differ.
- **A gated host lets `/up` past its challenge** (`dev-server.md`,
  `staging.md`), or the start page waits for good.
- **A connection lost later is the webview's:** on a Mac the page stays
  until it's back, on Windows F5 reloads, on Android a page that failed to
  load gives way to the start page (`RenderGuard.kt`), which goes on to
  the home page. A move in the page says it
  didn't load and stays where it was. A server down later shows the
  proxy's error page, not the start page.
- A crate and lock of its own: the site's builds never compile Tauri. No
  capabilities file, so the site gets no access to the computer.
- **Unsigned:** the first start asks once. Windows: "Windows protected
  your PC", _More info_, _Run anyway_. macOS: right-click the app, _Open_.
- **A downloaded Mac app is "damaged":** macOS's quarantine on an
  unsigned app. This lifts it:
  `xattr -dr com.apple.quarantine "/Applications/TODO App.app"`, the
  name being `productName`'s
- Each build is the program alone, nothing to install. Windows gets no
  installer: the `.exe` is the app, a few MB that open the site.
- **Keep only the icons the builds read:** `icon.ico`, `icon.icns`,
  `icon.png` and the three PNGs in `tauri.conf.json`. `cargo xtask icons`
  writes no other; `cargo tauri icon` by hand adds the Store's too.
- **macOS 26 shrinks a square icon into a gray tile.** A Mac icon of its
  own follows Apple's template: a 1024 canvas, an 824 rounded square.
- **Finder can keep showing an old icon** from its cache: move the app, or
  `touch` it.
- **Linker warnings `LNK4099` on the Windows build are harmless.**
- **Linux builds only on Linux:** Tauri's `.deb`, `.rpm` and AppImage
  bundlers exist in a CLI running there, and the app links against
  Linux's WebKitGTK and GTK. So `cargo xtask linux` builds inside Docker
  (`src-tauri/linux/Dockerfile`), on Ubuntu 22.04, the oldest base
  Tauri's docs name: the AppImage runs there, on Debian 12 and on anything
  newer (the binary asks for glibc 2.34 or newer). x86_64 is emulated on
  an Apple-silicon Mac, hence the minutes; arm64 builds at full speed. The
  box is about 3 GB. The AppImage carries WebKitGTK and GTK themselves
  (169 libraries, 81 MB packed), so nothing is installed first.
- **The Linux binary is the product name in kebab-case** (`todo-app`
  until the name is in): Tauri writes it so into the AppImage. The file
  keeps the name with its space.
- **A link to a new tab opens a second window of the app** on the
  desktops, the site's own page in it; another site's goes to the browser
  (`new_window`, `src-tauri/src/lib.rs`). Windows' webview did nothing
  with such a link before. Untested here on Windows and on a Linux
  desktop.
- **Tauri warns that `com.example.app` ends in `.app`,** the Mac's bundle
  extension. A project's identifier shouldn't ("Start a new project",
  below).

The phones:

- **`gen/apple` and `gen/android` are Tauri's,** written by `cargo tauri
  ios init` and `android init` in a scratch worktree and kept as
  generated. Their names and ids come from `tauri.conf.json` at that
  moment: after a rename, generate them again.
- **Android files not as generated:** `MainActivity.kt` (the status
  bar's colour, Back, the cookies, the process's end); `RenderGuard.kt`,
  ours, moved to the new package; `app/build.gradle.kts` (the libraries,
  `lifecycle-process` among them and the template's test ones left out,
  the release signing, the app lanes' build); `app/proguard-rules.pro`
  (`pageLoaded` kept); the Android and Kotlin plugins in
  `build.gradle.kts` and `buildSrc/build.gradle.kts`; the Gradle
  wrapper's version; `AndroidManifest.xml` (`taskAffinity`, backups off,
  `ACCESS_NETWORK_STATE` for the webview's `navigator.onLine`); the launch
  colour in `res/values/colors.xml` and both `themes.xml`; and
  `res/xml/data_extraction_rules.xml`. After a new `android init`, read
  `git diff` over `gen/android` and bring them back. The tests
  in `src-tauri/src/lib.rs` hold the manifest's.
- **The identifier: letters, digits and dots only.** Tauri turns a `-`
  into `_` for Android and a `_` into `-` for iOS, so either gives the app
  two ids. It's permanent once the app is installed anywhere.
- **A build leaves the tree clean:** each iOS build rewrites
  `gen/apple/app-native_iOS/Info.plist`, committed as it writes it,
  without a final newline; the build output is ignored by `gen/`'s own
  `.gitignore` files.
- **The phones' icons live in `gen/`:** the iPhone's in
  `gen/apple/Assets.xcassets/AppIcon.appiconset/`, Android's in
  `gen/android/app/src/main/res/mipmap-*/`, each from its own drawing
  (Icons, below).
- **The Simulator and the emulator need no account.** A real iPhone or
  iPad needs Developer Mode on (Settings, Privacy & Security) and your
  Apple team: `APPLE_DEVELOPMENT_TEAM=<team id>` on the command or
  `bundle.iOS.developmentTeam` in `tauri.conf.json`, or the build warns "No
  code signing certificates found". The stores need Apple's developer
  program and a Google Play listing, each with its signing.
- **Your own iPhone with a free Apple ID** (Xcode's Personal Team), as an
  islands app on this stack did it:
  - a test bundle id, never the store's;
  - the device registered once:
    `xcodebuild -destination id=<udid> -allowProvisioningUpdates`;
  - where Tauri's export fails, install the built app with
    `xcrun devicectl device install app`;
  - Apple's **WWDR G3** intermediate certificate in the keychain, or the
    signing certificate isn't trusted;
  - the app stops opening after 7 days: install it again;
  - no associated domains on a free team, so no passkeys, autofill or push
    in the app.
- **Android hands a recreated activity its first intent again:** an app
  that acts on the intent it was started with (a link, a push's tap, a
  quick action) does it a second time when Android restores it from
  Recents after ending it in the background; an islands app on this stack
  dialed twice. Act only on a first start: `savedInstanceState` null and
  no `FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY` on the intent, in
  `MainActivity.kt`. The template's acts on none.
- **Android's `adb install` puts the app in the drawer only,** not on the
  home screen.
- **Android builds with Java 21,** the one tested here: Gradle before 9.8
  failed on Java 27 ("Unsupported class file major version 71").
  `cargo xtask screens` and the app lanes set it (`cargo xtask app-for`); without the profile line
  (`prerequisites.md`), put
  `JAVA_HOME=$(/usr/libexec/java_home -v 21)` on `cargo tauri android`.
- **Play signs what it hands out with its own key** (Play App Signing):
  the upload key only proves the upload is yours. An app installed from
  Play carries Play's key, its SHA-256 on Play Console's Play app signing
  page (Protected with Play, Play Store protection, Manage Play app
  signing; Google's help, opened 2026-12-02), for the passkeys.
- **Production's `/.well-known/assetlinks.json` names Play's key
  alone.** The Macs' debug keys go only into the dev-server's and
  staging's. A debug keystore's password is the public `android`, so with
  its key in production's file any build signed on that Mac could use the
  site's passkeys. The template serves no `assetlinks.json` yet: it comes
  with the Android app's passkeys (`security.md`, "A second factor").
- **A lost upload key is reset through Play,** never the end of the app:
  a new key made with the `keytool` line above, its certificate exported
  (`keytool -export -rfc -keystore ~/upload-keystore.jks -alias upload
  -file upload_certificate.pem`), then Play app signing's page (above),
  Upload key certificate, _Request upload key reset_, the `.pem`
  attached.
- **A new build for Play or TestFlight raises `version`** in
  `src-tauri/tauri.conf.json`: Tauri makes Android's `versionCode` from it
  (major × 1 000 000 + minor × 1 000 + patch) and the iPhone's
  `CFBundleVersion` the same string; Play refuses a code it has seen, App
  Store Connect a build number it has seen for the version.
- **Test installs through TestFlight,** not an unlisted App Store app:
  Apple keeps that for an app ready for final distribution (guideline 2.2
  sends betas to TestFlight). Up to 100 internal testers, users of your
  App Store Connect account, with no review; a build lasts 90 days.
- **App Store Connect checks an upload before it takes it:** the app's
  privacy manifest (`gen/apple/app-native_iOS/PrivacyInfo.xcprivacy`, the
  reason for each API its binary uses that Apple asks one for), icons
  without an alpha channel (Icons, below), and `ITSAppUsesNonExemptEncryption`
  false (`src-tauri/Info.ios.plist`, which Tauri merges into `Info.plist`
  at every build); tests in `src-tauri/src/lib.rs` hold the three. A new
  API in the binary's symbols and selectors (`nm -u` and `strings -` on
  the built app's binary) needs its reason in the manifest, or Apple mails
  an ITMS error. Read on this app's debug build on 2026-12-26: the
  manifest's three (`stat`, `systemUptime`, `activeInputModes`) and no
  fourth. Read again before each upload. A plugin's own manifests ship
  beside it.
- **The site's links opening in the app,** a mail's link signed in rather
  than in the browser, as an islands app on this stack does it: Android's
  App Links (a `VIEW` filter with `autoVerify` and the site's host in
  `AndroidManifest.xml`, verified against `assetlinks.json`'s
  `handle_all_urls`) and the iPhone's universal links (`applinks:<host>`
  in the entitlements, `applinks` in `apple-app-site-association`). No
  `deep-link` plugin: Tauri hands the iPhone's link to Rust
  (`RunEvent::Opened`), Android's is the main activity's intent. A link
  opens the browser until the phone trusts the site (Android verifies at
  install, the iPhone reads Apple's CDN's copy, fetched within 24 hours of
  a deploy), and one that starts the iPhone app from cold is lost (tao
  #1248, its fix #1376 approved, not merged): that app runs tao 0.37.2
  with the PR's two commits, a fork pinned by its commit in
  `src-tauri/Cargo.toml`'s `[patch.crates-io]`, dropped once a tao release
  has the fix.
- **A Play install and a USB debug build share the id, not the key:**
  Android installs one over the other only after the first is
  uninstalled, its data with it.
- **The start page waits with the site up?** Read the webview's console:
  "No 'Access-Control-Allow-Origin' header" means `/up` got something
  other than the site's own answer, a challenge or an error page. Safari,
  Develop, the Simulator, for iOS; `chrome://inspect` for Android.
- **The iPhone app's name in ASCII:** with a letter such as "Š" in it,
  iOS could not match the app and refused it notifications ("UNErrorDomain
  error 1", an islands app on this stack). An ASCII `productName` in
  `tauri.conf.json`, or one for the iPhone alone in a
  `tauri.ios.conf.json` beside it, the Xcode project's `PRODUCT_NAME` the
  same; the desktops may keep the full name.
- **Apple may turn down an app that only shows a website** (its review
  guideline 4.2): a store app should do something the site can't, such as
  push.
- **Built with the iOS 27 SDK, an app may need `UIApplicationSceneManifest`
  in its `Info.plist` to launch** (Tauri #15719, cargo-mobile2 #519, both
  open). Ours has none and starts on the Simulator with Xcode 27.3; a real
  device or an App Store build is unchecked.
- **The app's webview lies under the status bar** on iOS, iPadOS and
  Android (`viewport-fit=cover`; `enableEdgeToEdge` in `MainActivity.kt`):
  the page's top adds `--safe-area-top` ("Phones: safe areas and browser
  bars"). The app lanes test the top (`the_page_stays_clear_of_the_bars`);
  the foot is untested.
- **The iPhone's app on its side has the upright insets** (found
  2026-12-26 on the Simulator, iOS 27.3; no real iPhone tried): the status
  bar still there, no room at the camera's side, the screen's angle 0,
  though the page has turned. Likely tao's window, made with
  `initWithFrame:` and given its scene after (0.38.0, `view.rs`), which
  other apps found keeps its first insets. Not fixed yet; Android's lane
  checks the camera's side, the iPhone's can't.

Icons, one look on every home screen: the mark at about 73% of its tile.
Each platform shows an icon its own way, so one logo takes four drawings
in `src-tauri/icons/source/`, as an islands app on this stack found on a
Galaxy S22 and an iPhone:

| Drawing | The mark | For |
|---|---|---|
| `app.svg` | as in the site's icon (`android-chrome-512x512.png`) | Windows and Linux: `icon.ico` and the PNGs in `src-tauri/icons/` |
| `phones.svg` | 73%, the colour to every edge | the iPhone's and iPad's, `gen/apple/Assets.xcassets/AppIcon.appiconset/` |
| `android.svg` | **48%**, the colour to every edge | the adaptive foreground and the older icons in `gen/android/.../mipmap-*/` |
| `macos.svg` | 73% of the square in Apple's template | `icon.icns` |

- **Real drawings, never a PNG inside an SVG:** the small icons come out
  jagged.
- **The site's own icons are not drawn here:** they stay in
  `public/favicon/`.
- **`icon.icns` shows as changed after every run:** Tauri's tool writes the
  same pictures in another order. Commit it only when `macos.svg` changed.
- **Never the site's icon for the phones:** generated from it, Android cut
  the mark's edges and the iPhone showed it larger than the site's.
  Android shows only the middle two thirds of an adaptive foreground: a
  mark of 48 to 66 dp on its 108 dp canvas; 48% shows at 73%.
- **No `maskable` icon in the manifest.** Chrome uses one two ways: Install
  pads it smaller, "Create shortcut" lays it whole and larger. With `any`
  icons alone, Chrome puts them on its own white tile both times.
- **Never `cargo tauri icon` in place:** it writes into `icons/` and `gen/`
  itself. `cargo xtask icons` runs each drawing into
  `src-tauri/target/<kind>-icons` and copies only that kind's files over.
- **The iPhone's icons without an alpha channel,** which App Store Connect
  asks of the App Store icon: `cargo xtask icons` takes it out (a test
  holds it); `cargo xtask opaque <files>` does it for icons made by hand.
- **An installed Chrome site keeps its icon,** baked in at install:
  uninstall it, then Install again, to see a change.
- **A gated host lets the icon and the manifest past its challenge**
  (`dev-server.md`, `staging.md`): an iPhone whose fetch was challenged
  drew a letter for the icon.

### Before the stores

What the template already carries for a review: the iPhone's privacy
manifest, icons without an alpha channel and the encryption declared
(above), the Play bundle signed with an upload key, `targetSdk` current,
the account deleted from the account page, TestFlight and Play's internal
testing for test installs. What each app adds itself, as an islands app
on this stack found its way to the stores:

- **More than its website** (Apple's guideline 4.2, the likeliest
  refusal): native parts a site can't have, push, the phone's own
  gestures, native navigation, a first-launch screen, quick actions on the
  icon's long press (the iPhone's `UIApplicationShortcutItems` in
  `src-tauri/Info.ios.plist`, Android's `res/xml/shortcuts.xml`, the same
  ones on both, each opening its page). The template's app is the site in
  a window.
- **A privacy policy page,** its address in both stores' listings. The
  template has none. Its cookies, all the site's own and needed for what
  was asked: `session` (the sign-in, 12 hours), `signin` (an admin's code
  step) and `return` (the page a sign-in leads back to, 15 minutes).
- **The privacy answers:** Apple's App Privacy label and Google's Data
  safety form, filled in the stores' consoles, what the site collects
  through the webview included.
- **The release build on the app lanes,** before each upload, and the hand
  steps 6 to 8 of `testing.md`, "The app on the phones". Only a release
  shows what R8 strips; the lanes otherwise run a debug build:

  ```bash
  E2E_APP_RELEASE=1 cargo xtask lane apps
  ```

- **The reviewer kit** (below), and the screenshots.
- **The account that submits:** a health app comes from the provider's
  organization, not a developer (Apple's guideline 5.1.1(ix)).

From the stores' rules, not yet checked against their pages: a new
personal Play account runs a closed test, about 12 testers for 14 days,
before production; Sign in with Apple is due wherever Google or Facebook
sign-in is offered (guideline 4.8), which the template's email and
password are not.

### The reviewer kit

What Apple's reviewers need for TestFlight's external testers and for the
App Store alike (guideline 2.1(a): a demo account where the app has a
sign-in). Internal testers need none of it. Ported from an islands app on
this stack.

1. **A reviewer's account** on the site the build opens (the dev-server's
   for a test build, production's at go-live): signed up on the site with
   an address you read, a plain person's account, no second step (an
   admin's mailed code reaches no reviewer).
2. **A fresh password before every review,** through _Forgot your
   password?_, straight from the password manager into App Store Connect: TestFlight,
   Test Information, "Sign-in required", or the version's App Review
   Information. Never into a file or a chat. An app with roles or a
   second step writes a task that resets the account instead: its
   password the only way in, its passkeys and sessions gone, and an
   account it didn't make refused, so a typo never resets a real one.
3. **TestFlight's fields:** Beta App Description (what the app does, its
   language), Feedback Email, the sign-in from step 2, a contact.
4. **Review notes,** in English, pasted into Review Notes (below).
5. **Before the build goes:** the hand checks of "The app on the phones"
   (`testing.md`) on a real iPhone, and on an iPad in iPhone compatibility
   mode where the app is iPhone-only.
6. **No deploy to that site while a review runs:** a restart shows the
   proxy's error page in the app.

The review notes, filled in:

```text
<What the app is and who makes it, one sentence.>

<The app's language; for another than English, its key words: <word> = Home, <word> = Sign in, ...>

Sign in first: <where the sign-in is>, with the demo account below. No second step is asked.

Native parts to try:
1. <a native part, and where to find it>
2. <the next one>

<What the demo account doesn't see, such as a staff side, and why.>
```

### End dates to watch

| What | Lasts | When it ends |
|---|---|---|
| A TestFlight build | 90 days from its upload | Testers can't open it: upload a new build |
| The Apple Distribution certificate | A year | Apps already on the App Store keep working, no new upload is taken (Apple's certificates help, opened 2026-12-02). The next App Store build makes a new one |
| The App Store profile | A year, and no longer than its certificate | The next App Store build makes a new one |
| The APNs key (`.p8`) | No end date on Apple's page | Comes with push (`push.md`). Apple lets you download it once: keep it in the password manager, backed up |
| The Play upload key | 10 000 days (`-validity` above) | Lost: reset through Play (above) |

- **A year for the certificate and the profile** is from Apple's retired
  guide and its forums: Apple's current help gives no length. Read each
  date in Certificates, Identifiers & Profiles.

The Apple Distribution certificate's end date on this Mac, `notAfter=…`;
where there are two, Keychain Access shows each one's:

```bash
security find-certificate -c "Apple Distribution" -p | openssl x509 -noout -enddate
```

## Start a new project

Replace the template's placeholders before your first deploy: every value
reading `TODO` is one. The tab shows "TODO App" until the name is in.
Production's boot and its deploy chain (`production.md`) stop on what's
left; `tests/config.rs` keeps every `TODO` value in a file this table
names.

| What | Where |
|---|---|
| The app's name in titles, header, footer and on home screens | `APP_NAME` in `src/views/layout.rs` |
| A short name, where a home screen has room for a word or two | `SHORT_NAME` in `src/views/layout.rs` (the site's, Android's home screen); the iPhone app's `CFBundleDisplayName` in `src-tauri/gen/apple/app-native_iOS/Info.plist`, which `tauri ios build` keeps; the Android app's `app_name` and `main_activity_title` in `src-tauri/gen/android/app/src/main/res/values/strings.xml`, both, the home screen showing the second |
| Why the iPhone app opens the camera, in the site's language | `NSCameraUsageDescription` in `src-tauri/Info.ios.plist` and `src-tauri/gen/apple/app-native_iOS/Info.plist`, the same sentence in both |
| The description, for search, link previews and `/llms.txt` | `DESCRIPTION` in `src/controllers/home.rs` |
| The link preview's picture, 1200×630 (optional) | `OG_IMAGE` in `src/views/layout.rs` |
| The site's language, if not English | `LANG` and `OG_LOCALE` in `src/views/layout.rs`; `<html lang>` in `src-tauri/offline/index.html`, its words in `start.js` |
| The mail sender | `config/development.yaml`, `config/test.yaml`, `config/e2e.yaml`, `config/dev-server.yaml`, `config/staging.yaml`; production reads `MAILER_FROM` |
| The security contact | `contact:` under `security:` in `config/production.yaml`; production won't boot on `example.com` |
| The domain | `host:` under `server:` in `config/production.yaml`; production won't boot on `example.com` |
| The tagline, under the home page's heading and before the app's name in its title | `TAGLINE` in `src/views/home.rs` |
| Favicon and the apps' icons | `public/favicon/` for the site, its `favicon.ico` once more at `public/favicon.ico`; for the apps the four drawings in `src-tauri/icons/source/`, then `cargo xtask icons` ("The app", Icons) |
| Colours | `style/tailwind.css`: `primary`, `surface`, `ink`, `ink-muted`, `danger`; `surface` and `primary` as hex too, in `SURFACE_HEX` and `BRAND_HEX` (`src/views/layout.rs`) and their pairs in `tests/one_job.rs`; all four but `danger` as hex in the app's start page, `src-tauri/offline/index.html`, held by `the_start_pages_colours_are_the_sites` |
| The app's name, id and address | `src-tauri/tauri.conf.json` (`productName`, `mainBinaryName`, `title`, `identifier`, `connect-src`; the identifier letters, digits and dots only, not ending in `.app`); `<title>` in `src-tauri/offline/index.html` and `SITE` in its `start.js`; then the phones' projects again ("The app") |

The template's own text, which reads no `TODO`:

| What | Where |
|---|---|
| What the project is, how to run it | `README.md`, the template's own: rewrite it |
| What the project is, in one sentence | `CLAUDE.md`'s first line: replace it |
| Who holds the copyright, and the licence itself | `LICENSE-MIT`, `LICENSE-APACHE`: the template's author |
| Where a weakness is reported | `SECURITY.md` |
| The template's own history | `docs/decisions.md`, `docs/tried-and-dropped.md`, `docs/epics.md`: empty them down to their headings, keeping the entries the new project still lives by; the audits' records in `.claude/*.md` (each list's last audit, its decided and dated lines) |
| The names no tracked file may hold | The word lists of `no_tracked_file_names_the_maintainer` and `no_tracked_file_names_another_project_or_a_machine` in `tests/one_job.rs`: the template's maintainer's; the new project's own, or the two tests removed |

Before an app goes to a store, its privacy policy page and the rest of
"Before the stores" above: none of them is a `TODO` in the code.

Keep `CLAUDE.md`'s rules. Grow `docs/one-job.md` from the first component.

Renaming `app` is optional: "Rename the app" below. So is every part of
the template you won't use: "Leave out what you don't need", next.

## Leave out what you don't need

Two parts come out whole: the apps, and the browser tests. Each was taken
out in a copy of the template (2026-12-24), its check and its tests green
after the steps here. Do it before the first feature, a commit of its own
for each part.

### Without the apps

The site alone: no Tauri, no Xcode, no Android SDK.

```bash
git rm -r src-tauri xtask/src/linux.rs e2e/tests/app.rs e2e/tests/app_ios.rs tests/js/in-page.test.mjs tests/js/start.test.mjs .claude/native.md .claude/skills/native-audit .claude/skills/tauri-deps-check
```

| Then, in | Take out |
|---|---|
| `xtask/src/main.rs` | `mod linux` and its word; `APPS` and the `…RELEASE` lists; the three `app-…` lanes from `table` and `devices`; the bar `apps`, in `bars` and in `full`; `src-tauri/Cargo.lock` from `locks`; `app::` and `app_ios::` from `tests_filter` |
| the same file, set | `app: None`, `tauri: None`; `app_sources`, `alone`, `beside`, `appium`, `apps` and `scripts.allowed` to `&[]` |
| `e2e/tests/main.rs` | `mod app;`, `mod app_ios;` |
| `e2e/.config/nextest.toml` | The three `app-…` profiles |
| `docs/skills.md` | The two skills' rows |
| `tests/config.rs` | `src-tauri` from the folders of `every_todo_value_is_on_the_new_projects_checklist` and `every_file_that_draws_is_a_tailwind_source`; whole, `the_iphones_app_speaks_the_sites_language` and `the_apps_start_page_may_ask_its_site` |
| `tests/scripts.rs` | Whole, `the_apps_sources_are_what_its_tests_read` |
| `tests/one_job.rs` | `src-tauri` from `RUST_ROOTS`, `ID_ROOTS`, `every_crate_takes_the_one_list_of_lints` and `every_page_address_in_the_head_is_the_page_address`; `rust_roots`, its one caller reading `RUST_ROOTS`; the end of `bold_text_steps_every_weight_the_views_use`, from the Kotlin file on; whole, `the_start_pages_colours_are_the_sites` and `the_start_pages_button_moves_as_the_sites` |

What stays does no harm: `/up` (an uptime monitor asks it), the
stylesheet's `data-app` and `data-bold-text` rules, and the user agent's
words, which no browser sends. The home-screen app is the site's own and
stays.

### Without the browser tests

No lanes, no Simulators, no chromedriver. **Nothing then tests htmx,
Alpine and the islands together in a browser**, so this suits a site with
little of its own beyond the template's pages.

```bash
git rm -r e2e .claude/skills/e2e
```

| Then, in | Take out |
|---|---|
| `xtask/src/main.rs` | Every list above `main` but the scan's; `e2e/Cargo.lock` from `locks`; the two `cargo test` lines from the site's `build` |
| the same file, set | `lane: None`, `e2e: None`, `lanes: None`; `lane_command` and `browser_paths` to `&[]` |
| `docs/skills.md` | The `e2e` row |
| `.github/workflows/ci.yaml` | The job "Browser tests (Chrome)" |
| `CLAUDE.md` | "A browser change's own tests run on Chrome" |
| `tests/scripts.rs` | Whole, `the_scans_ports_are_none_of_the_lanes` |
| `tests/one_job.rs` | `e2e` from `RUST_ROOTS`, `ID_ROOTS`, `every_crate_takes_the_one_list_of_lints` and `no_rstest_case_is_named_test`; whole, `every_browser_lane_has_its_own_profile`, `every_browser_tests_centring_is_to_middle` and `every_browser_tests_reload_is_page_reload` |

`config/e2e.yaml` stays: the security scan's site runs on it.

### Gotchas

- **An array's length is in its type:** `ID_ROOTS: [&str; 18]` counts its
  names, so taking one out changes the number.
- **Clippy refuses a loop over one name, and a `match` with one arm:**
  where one is left, write it as a plain line, or an `if let`. An import
  nothing uses any more goes too.
- **The two together:** take the apps out first, then the browser tests.
  Tried one at a time, not both in one copy.
- **The docs still name what is gone:** "The app", "Before the stores" and
  "The reviewer kit" here, the lanes in `testing.md`, the phones' tools in
  `prerequisites.md`, and `src-tauri/` in the table above and in
  `.claude/*.md`. No test reads them.

The proof, after each part:

```bash
cargo xtask check && cargo test
```

## Rename the app

Optional: the project is called `app`, and keeping that breaks nothing.
To rename it, change `app` in:

- `Cargo.toml`, `.cargo/config.toml`, `src/bin/main.rs`,
  `examples/playground.rs`, `tests/`
- the `app_<env>.sqlite` lines in `config/*.yaml`
- every `app` naming the binary in `development.md`, `testing.md`,
  `dev-server.md`, `staging.md` and `production.md` (`target/release/app`,
  `dist/app`, `/srv/app/stg/app`, `LEPTOS_OUTPUT_NAME=app`). The `/srv/app/`
  folders and the `app-dev`, `app-stg`, `app-prod` units can stay

**Name the binary exactly like the package.** cargo-leptos trips over Loco's
`-cli` suffix.

**`LEPTOS_OUTPUT_NAME` must match.** Otherwise production links to asset
files that don't exist.

## Phones: safe areas and browser bars

The page reaches the glass (`viewport-fit=cover`), so its background runs
to every edge. What stands at a side keeps clear of the camera itself:

| Part | Job |
|---|---|
| `--safe-area-left`, `--safe-area-right` (`style/tailwind.css`) | the screen's insets, the one pair every side gap reads |
| `max(1.5rem, var(--safe-area-left))` | a side gap: the design's, or the inset where that's wider (`COLUMN`) |
| `--safe-area-top` | the status bar over the app's webview, 0 in a browser |
| `calc(1.5rem + var(--safe-area-top))` | a top gap: the design's plus the bar (the header, the skip link, the 429 page) |
| `--safe-area-bottom` | the home indicator or gesture bar under a page that reaches the glass, 0 under a browser's bar |
| `calc(0.75rem + var(--safe-area-bottom))` | a foot gap: 12px over the inset, for anything floating at the foot |
| `public/js/safe-area.js` | marks the camera's side on `<html>` before the first paint (`data-safe-area`), so the other side gets the design's gap back |
| `md:`, `lg:` with a height of 480px too | a phone on its side keeps the phone's layout |

- **iOS reports the inset on both sides** of a turned phone, not only the
  camera's: hence the mark.
- **Chrome on an iPhone keeps its own view clear** (724 of 852 px) and
  still reports the inset: the mark says `none`, or the page would be
  indented twice (Chromium issue 465922618). It's set from the window's
  shape at the turn's first resize, before the angle comes.
- **A turn glides the sides over 500ms** (`@property` on the pair): the
  camera's side waits for the angle, and at 200ms it still read as a jump.
- **After a reload on its side, Chrome on an iPhone** lays the page out
  narrower than `innerWidth` until the first scroll. Nothing to fix from
  the page.
- **The top** keeps the `standalone:` variant's fixed gap. A top with both
  adds them: `standalone:` is room beside iOS's blur, the inset room for a
  bar over the page.
- **The foot reads the inset, never `standalone:`.** The app's webview
  reaches the glass too but isn't a `standalone` display, so a button
  placed by `standalone:` sat in the rounded corner there.
- **Whatever sets its own top adds the inset:** a padding on `body` doesn't
  reach a fixed, absolute or sticky element. A browser that reports a top
  inset it already keeps clear would add a gap: unchecked on a phone.
- **Measured** in an islands app on this stack, iPhone, iOS 27.2,
  2026-10-27. The angle-to-side map (90 is left) was seen on that phone in
  Safari, Chrome, Firefox and Edge, 2026-10-28.

### A background to the screen's foot

The template paints none. An app's glow, gradient or bottom bar meets
this on day one: a `fixed` box is cut at the height the browser reports,
while the screen shows more (Firefox on iOS with its bar hidden: 733 of
852 px; Safari and Chrome while their bars slide back in).

- **The way:** a `sticky` box a quarter screen taller than the view,
  `height: calc(100dvh + 25vh)` with a negative bottom margin of the same,
  so it takes no room. Its bottom edge carries on into that quarter.
- **Never `fixed`.** `lvh`, `dvh` and `-webkit-fill-available` alone don't
  fix it.
- **`<body>` stays transparent,** the page colour on `<html>`.
- **In a flex `<body>`, the box needs `width: 100%`.**
- **A variable built from others resolves where it's declared.** Turning
  it off means overriding both variables where they're used.
- **Six background layers need six values** in every list.
- **Unverified:** the end of a long page (a sticky box can't leave
  `<body>`), and iOS 26 or older. One phone on iOS 27.2 so far.

No driver can slide a browser's bars, so check by hand on an iPhone:
Firefox scrolling down, Safari and Chrome scrolling up, each to the footer,
and the home-screen app.

### Check a phone

Safari's Web Inspector (Chrome on iOS too: Settings, Content Settings, Web
Inspector), then this line in its console:

```js
(() => { const p = document.createElement('div'); p.style.cssText = 'position:fixed;padding-left:env(safe-area-inset-left);padding-right:env(safe-area-inset-right)'; document.body.append(p); const s = getComputedStyle(p); const r = { insetL: s.paddingLeft, insetR: s.paddingRight, iw: innerWidth, scroll: document.documentElement.scrollWidth, angle: screen.orientation?.angle, mark: document.documentElement.dataset.safeArea }; p.remove(); return r; })()
```

## Gotchas

- **Won't start after a release build?** It was built without
  `LEPTOS_SITE_ROOT=target/site-release`, so `target/site` has hashed names
  the debug build can't find. Run `cargo leptos build --split` or the watch
  loop.
- **Keep `LEPTOS_OUTPUT_NAME` in `.cargo/config.toml`.** Leptos needs it to
  name the wasm file the same way cargo-leptos does.
- **Some crates recompile** when you switch between `cargo leptos` and plain
  `cargo`. It only costs a few seconds.
- **`target/site` and `target/site-release` are wiped on every build.** Put
  static files in `public/`.
- **One site folder.** `static.folder.path` in the config and
  `LEPTOS_SITE_ROOT` name the same folder; the boot refuses two
  (`assets::one_site_folder`).
- **No `<Suspense>` in a page.** Without it the handler renders the whole
  page before the answer starts, so a failure still becomes the error page
  with its status. Inside one, a failure comes after the 200 went out
  (unchecked here, Leptos's streaming).
- **Two `Error` types.** Loco and Leptos both export one. In files that use
  both, import Leptos items by name, not `leptos::prelude::*`.
- **`as` and `type` are keywords.** In `view!`, write `r#as` and `r#type`.
- **Islands go in `src/islands.rs`.** One in `src/views/` renders, but never
  runs in the browser.
- **A grid column is `minmax(0, 1fr)`, never a plain `1fr`.** A plain
  `1fr` is at least as wide as its content, and Chrome on an iPhone kept a
  turned phone's columns that wide. Tailwind's `grid-cols-N` is already
  right; `tests/one_job.rs` stops a `1fr` in `src/`.
- **Keep `overflow-anchor: none` on `<html>`** (`style/tailwind.css`). With
  a toast or a loading bar after the page's region, Chrome and Firefox
  anchor on it and a move flashes the new page's footer.
- **With `scroll-behavior: smooth` a move's jump to the top glides.**
  Scroll it from the `Navigation` island, instantly, not by `show:top`.
- **`class={CONST} {..spread}` in `view!`, braces on the constant.**
  `class=CONST {..spread}` parses as a struct literal.
- **Leptos writes `&` as `&amp;` in an attribute.** A test asserts
  `[&amp;_option]`, not `[&_option]`.
- **A substring test hits class names.** `contains("checked")` passes on
  `checked:bg-…`; test the attribute (` checked` then a space, `>` or `=`).
- **Alpine's `.outside` does nothing on a `display: contents` element.**
  It skips an element with no size, and islands are `contents`: listen on
  the window and test `$el.contains($event.target)` yourself.
- **A popover counts as outside its opener.** It lives in the top layer:
  leave a tap inside `[popover]` out of a close-on-outside.
- **A morph keeps Alpine's state; a changed `x-data` resets it.** State the
  server writes into `x-data` is thrown away on every swap.
- **Safari's autofill grabs a field named `name` or holding "address".**
  Name it for what it is.
- **A value a script sets never counts as `tooShort`.** A test that types by
  script checks no `minlength`.
- **An empty live region is truly empty,** no space, or some readers
  announce it.
- **Leptos is pinned exactly at 0.9's release candidate** (`=0.9.0-rc2`
  in `Cargo.toml`): a newer rc is a choice, not a `cargo update`.
  `the_islands_loader_waits_for_idle_two_seconds_at_most` checks the
  loader's idle timeout on every upgrade.
- **Staging and production restart every night.** Development never does,
  so a watch loop left on overnight is still running in the morning.
- **The home-screen app reaches the glass.** Opened from a phone's home
  screen, the page has no Safari bars around it: give controls at the top
  room with `standalone:max-md:…`, and those at the foot
  `var(--safe-area-bottom)` (`style/tailwind.css`).
- **A part with its own side padding ignores the insets.** Anything at a
  side reads `max(gap, var(--safe-area-left))`, as `COLUMN` does, or it
  sits under the camera of a phone on its side.
- **Anchors under a sticky header: `scroll-margin-top` on the targets.**
  `scroll-padding-top` on `<html>` made desktop Safari glide to the top
  whenever a field inside the sticky header took the focus.
- **No test sees the home-screen app.** WebDriver can't open one, and
  DevTools doesn't truly emulate `display-mode` (`matchMedia` stays false).
  Check it by hand on a phone.
- **Swipe the home-screen app away after a deploy, then reopen it.** A
  backgrounded app keeps its old CSS.

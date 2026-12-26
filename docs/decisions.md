# Decisions

One entry per choice: its date, the choice, its reason. Read before
changing one. By topic, each newest first; what no longer holds is in the
table at the end, what was tried and failed in `tried-and-dropped.md`.
How a thing works is in its own doc, the longer story in git.

Most were proven first in an islands app on this stack ("the sister
app"). "The maintainer's" marks a call not reopened without a new reason.

## Stack

- 2026-12-26: **Alpine patched by one name,** the maintainer's: `fence` on
  the list of globals its CSP build leaves unread, so Chrome reports no
  deprecated API on our pages. Alpine's own fix is open, no release has it;
  a test ends the patch (`.claude/deps.md`, Workarounds).
- 2026-12-19: **A refused field is marked one way** (`RefusedForm`,
  `refused_field`), the maintainer's: only after a refused post, cleared
  with its line once it passes as it's left. The cleared line keeps its
  place (`invisible`): hidden, it moved the form up under a mouse pressing
  its button, and the click was lost.
- 2026-12-19: **A post's outcome page is named by its heading** ("Check
  your mail"), its title from the same `pages` constant
  (`PageMeta::named`). Seven typed their heading and kept the form's
  title; a guard refuses a typed one.
- 2026-12-18: **Leptos 0.9.0-rc2, no vendored copy:** it carries our fix
  (#5027), so `vendor/` and its `[patch.crates-io]` went.
- 2026-12-14: **Loco 1.4.0.** Its new middlewares (`spa`, `respond_to`,
  `forgery_protection`) stay off: `cross_site` does the last one's job,
  never both. It still asks for tower-http 0.6, so 0.6.11 sits in the lock
  beside ours (loco-rs #1902).
- 2026-12-14: **cargo-leptos 0.3.13 and the Tauri CLI 2.13.0 pinned,** the
  same in every project, the maintainer's. `cargo install-update -a` is
  held on both and on sqlx-cli 0.9.1 (`prerequisites.md`, 2.4).
- 2026-12-14: **The pool waits 10 s for a connection and keeps an idle one
  ten minutes** (`connect_timeout` 5000, which Loco adds the 5 s busy
  timeout to; `idle_timeout` 600000; no `acquire_timeout`): a burst waits
  past a writer's hold, under the request's 15 s, instead of a 500.
- 2026-12-08: **The template is named OxIsle,** the maintainer's: Rust
  (ox-) and the islands are what stays; the rest may change.
- 2026-12-07: **A hypermedia-driven application, a boosted MPA,** the
  maintainer's name for it: the server draws whole pages, htmx moves
  between them and swaps parts, Alpine keeps small state, an island does
  only what neither can.
- 2026-12-02: **Async work has one reference,** `docs/async.md`. A join
  earns its place on a page measured slow.
- 2026-12-01: **sqlx 0.9.1, and `close_stuck` gone:** 0.9.1 fixes a
  connection left counting a transaction SQLite ended itself after a full
  disk (#4434), so `sql::write` is a plain `BEGIN IMMEDIATE`. Its test
  stays.
- 2026-11-30: **Search reads one list of public pages** (`PUBLIC_PAGES`):
  `/sitemap.xml` and `/llms.txt` build from it, each page its own
  canonical. No `<lastmod>`: Google reads it only where accurate. The home
  page's `WebSite` JSON-LD is the shell's one block (`json_ld`).
- 2026-11-30: **One way to write an absolute address** (`absolute`), and
  **production refuses to boot on the template's domain:** the canonicals,
  the sitemap and the mails would name `example.com`.
- 2026-11-30: **The head's address follows a move by htmx's partials:**
  htmx keeps only a swapped page's `<title>`, so a phone's Share sent the
  first page. Every GET's answer deletes the old tags and adds the new,
  from one writer (`page_address`); `og:url` is the server's value, so a
  token stays out.
- 2026-11-30: **One file, one job:** a Rust file past 800 lines before its
  tests fails `tests/one_job.rs`; one that is long on purpose is named in
  `LONG_ON_PURPOSE` with its reason.
- 2026-11-10: **Leptos 0.9, pinned exactly (`=`),** the maintainer's: it
  has the fixes the template waited for (#4978, #4953), so the fork and the
  island collector went; `htmx-islands.js` calls `$$dispose` for each
  island a swap takes out. A timer helper's callback is kept by the root
  owner for the tab's life, so no island calls one: a job makes its
  callback once (`Job`), and a test refuses the helpers. `leptos/lazy`
  stays off, `#[island(lazy)]` works without it.
- 2026-11-09: **SQLite alone compiled** (Loco 1.3.1's features listed, no
  `db-postgres`, no `compression`): a `postgres://` URL refuses to boot.
  An account's rows go by the database's cascade alone.
- 2026-10-28: **A refused form says so one way:** the title starts with
  "Error: " (`PageMeta::refused`), the field is red from its own
  `aria-invalid` and points at its line. A fifth colour token, `danger`,
  is Tailwind's red-600.
- 2026-10-21: **One Reduce Motion rule, the scrollbar's room kept, no
  scroll anchoring, controls 44px tall** (Apple's size): how pages behave,
  not a look. Each went wrong in the sister app; browser tests check all
  four.
- 2026-10-21: **The shell writes the app's name into every title**
  (`full_title`), and a page that only tells something is one `Notice`.
- 2026-10-17: **Tailwind scans `src/` only** (`source("../src")`): the
  docs' prose made a quarter of the CSS.
- 2026-10-04: **Tailwind's default look.** The template is public, so no
  brand colour, no self-hosted font, no shape roles. An app adds its own.
- 2026-10-02: **SQLx `query!` for the app's own queries,** on Sea-ORM's
  pool, checked at compile time. Loco's models stay on Sea-ORM.
- 2026-10-02: **Mails, error answers and the 429 page are Leptos,** not
  Tera: compile-checked and escaped. Tera stays in Loco's YAML configs.
- 2026-09-28: **Loco's Rest API starter as the base,** not its server-side
  SaaS app: Leptos makes the pages, so its Tera views would only be
  removed.

## Environments and builds

- 2026-12-24: **Root copies nothing in the app's folder,** the
  maintainer's: `db.prev/`, a rollback and a restore are made as the app's
  user, root only stopping the unit and deleting. Root's `cp` followed a
  link planted there, so a taken app became root (reproduced in a
  container). A restore waits in root's folder until the unit is stopped.
  Rollback and restore close every session, waiting sign-in and mailed
  link the older copy brings back.
- 2026-12-24: **A backup is restored by a command of its own,** from
  `db.restore/`. By Rollback's line it stayed root's, which the app can't
  open, could meet an older database's `-wal`, and took the last deploy's
  way back.
- 2026-12-24: **The off-box pull asks for one night's file by name,** with
  a key that reads the backups' folder alone. With `rsync -a` and a prune
  by the files' times, a taken box could have every real copy deleted in
  one night. The first of each month is kept a year; each database has a
  backup run of its own, so one broken file stops no other's.
- 2026-12-20: **A deploy's Mac half is shared CI's** (`green`, `dist`,
  `release-try`, `wasm-size`), the maintainer's: one recipe, not a pasted
  chain in each doc. Production's placeholder grep stays a line before
  `dist`, since it skips comments.
- 2026-12-02: **The deploy docs carry the box's checks, not only its
  setup:** the copy at each deploy and a rehearsed rollback, the
  database's integrity and size, encrypted nightly backups pulled off the
  box, certificates' dates, the journal, an uptime monitor, the disk, the
  updates. The backup's target and the monitor are the project's choice.
- 2026-12-02: **The WASM has a budget** (`development.md`, WASM size): the
  main file 60 KB gzip, its glue 6.4 KB, the lazy `IslandsCheck` 9.4 KB. A
  change that grows the main file says why and moves the budget here.
- 2026-11-17: **A block of ten ports a project, the last digit the
  environment:** production X0, staging X1, the dev-server X2, a release
  tried locally X3, the watch loop's live reload X9. Here 5150 to 5159;
  the browser lanes start at 5160, on the Mac alone. Apps share a box, so
  a block keeps them apart and one loopback rule names them all. A new
  project takes a block of its own.
- 2026-10-21: **The Linux server binary is built with `cargo zigbuild`,**
  natively on the Mac: 2m 48s against cross's 9m 39s in a sister app. The
  target names glibc 2.31, so Debian 11 and Ubuntu 20.04 or newer run it.
- 2026-10-21: **Staging and production build `--release`,** the same
  binary; the dev server alone uses the fast profile, `dev-server`. Every
  deployed profile is fully stripped: with Zig's linker, line tables made
  a 2 GB binary.
- 2026-10-15: **Lazy islands with `--split` on every cargo-leptos
  command:** a lazy island's wasm is fetched only by the pages that draw
  it. `IslandsCheck` on the home page keeps the path in use; the server
  refuses a build without `--split` (`src/assets.rs`).
- 2026-10-08: **Release builds go to `target/site-release`**
  (`LEPTOS_SITE_ROOT`), so none replaces the watch loop's `target/site`.
- 2026-10-08: **Deploys start with a check that their secrets file
  exists:** a missing one would fail the upload with the service stopped.
- 2026-10-07: **The local environment is Loco's `development`,** its
  default. A rename needed an export in every shell for a name alone.
- 2026-10-06: **Five environments:** development, test, dev-server,
  staging, production. Since 2026-12-09, the maintainer's, staging has
  production's shape (`staging_is_shaped_like_production`), and the dev
  server keeps its debug logs and mail placeholders.

## Islands

- 2026-12-24: **Back has a link's 60 s to answer,** the maintainer's, then
  its page is loaded plainly, as with no answer. htmx 4.0.2's own wait
  can't end Back's request: `ajax()` replaces the request it made, its
  `abort` lost (htmx #4274), so a Back that hung showed the old page
  forever. A `Job` of `Navigation` (`back_asked`,
  src/islands/waiting.rs). **Way back:** once the vendored htmx has
  #4276's fix, `htmx:error` ends it and the job goes.
- 2026-12-24: **Any method to an address that isn't there is the not-found
  page,** a POST too (it was a bare 405); an address no file can have (a
  null byte) is the same miss, not a 500.
- 2026-12-23: **Of several moves at once, the last one asked for wins,**
  Back among them (`src/islands/latest.rs`): htmx puts in whichever
  answers first.
- 2026-12-14: **Alpine's states made before the region stay out** until a
  heap snapshot here shows the leak they cured in the sister app.
- 2026-12-07: **A dialog whose form was refused opens again by itself,**
  its line in it and the refused field focused: marked `data-reopen`,
  opened by `Navigation`'s `dialogs`, never by Alpine, so dialogs keep one
  opener.
- 2026-12-05: **A password's length is counted two ways, accepted:** the
  server counts characters (NIST), the browser's `minlength` UTF-16 units.
  The server decides. No `maxlength` (2026-12-23): it cut a longer pasted
  password silently.
- 2026-12-05: **A picture's shrink holds its form in the busy look**
  (`data-shrinking`), the latest run releasing it. Its buttons are
  `aria-disabled` (2026-12-11), since a `disabled` one left the Tab order;
  htmx's request from the marked form is called off.
- 2026-12-02: **A move whose page never arrives stays and says so:** no
  network, or htmx's 60 s run out, shows a line under the header, hidden at
  the next move (`no_answer`, `src/islands/waiting.rs`). In the app's
  webview a plain load offline opens the system's error page. A post keeps
  its own line; Back with no answer reloads.
- 2026-12-02: **A loading bar while a move waits:** `#page-loading`, drawn
  by the stylesheet alone on htmx's request class, 200 ms in, for links,
  forms and Back with no look of their own (`OWN_REQUEST`). On a slow
  phone a tap looked ignored. No island, no htmx indicator styles.
- 2026-12-01: **htmx 4.0.2,** vendored byte for byte from npm with its two
  extensions. `keep_scroll` and the `parseHTMLUnsafe` line stay (below).
- 2026-11-17: **A dialog is a modal `<dialog>`, opened by its button's
  command,** not a popover, which left the page under it reachable by Tab.
  `Navigation` takes the command over in every browser: the focus on
  Cancel, a press outside closing it. The cost: below Chrome 135, Firefox
  144 and Safari 26.2 a dialog opens only once the WASM runs.
- 2026-11-17: **The islands script hands htmx every link and form put in
  later** (`public/js/htmx-islands.js`): htmx 4 watches nothing, so one an
  island draws would load the whole page.
- 2026-11-12: **No "didn't load" line while the page is being left.**
  Firefox and Safari call requests off as no-network. `beforeunload`
  marks the leaving, listened for only while requests are on their way;
  since 2026-12-08, the maintainer's, the line also waits 250 ms and
  `pagehide` calls it off, as iOS's Safari fires no `beforeunload`
  (WebKit 219102). Back's plain load waits the same (`restore_lost`).
- 2026-11-12: **A form that didn't go through stays as it was and says
  so:** a 408, 429, 5xx or no answer keeps the form, what was typed and
  the address, with `NOT_SENT` under its button. Before, a 502 showed
  nothing and a 500 replaced the form.
- 2026-11-03: **`keep_scroll` writes htmx's mark with the scroll**
  (`HTMX_KEY`, `src/islands/scroll.rs`): htmx marks a loaded page's
  history entry at its first swap by replacing the whole state, so Back
  came to the top in Firefox and Safari. **Way back:** once a release has
  htmx #4198, the mark goes; `e2e/tests/moves.rs` proves it.
- 2026-10-29: **The script deletes `Document.parseHTMLUnsafe`**
  (`public/js/htmx-islands.js`), so htmx parses with DOMParser: Chrome 150
  to 156 drops the comments Leptos hydrates by (htmx #4147), and htmx
  4.0.1's call failed every swap in Chrome 124 to 145 (#4182). Checked on
  every page (`e2e/tests/health.rs`). **Way back:** once Chrome 156 is
  below the low bar (`testing.md`), drop it.
- 2026-10-28: **htmx and Alpine loaded as their authors document them**
  (htmx #4170): htmx, its extensions and the glue as plain tags in
  `<head>`, Alpine `defer`. With `defer`, htmx could set up the first page
  before `hx-preload` came. The cost: the first visit waits for four files,
  16 KB gzip, cached a year.
- 2026-10-20: **A form drops a second press and looks busy while sent:**
  `hx-sync="this:drop"` on the form (a second link press should win, so not
  on the region), the `busy:` look after 200 ms. No `disabled`, which drops
  the button's name and value from the post.
- 2026-10-19: **No htmx settle** (`"defaultSettleDelay":0`): it gives a
  new element the old one's attributes for a frame, so an app's menu
  arrived open and faded shut after each move.
- 2026-10-18: **The `Navigation` island** does the moves' four chores:
  focus and announcement, Back's scroll, a newer build and a gateway's
  error loading plainly. The announcement is read a tick after the swap,
  as htmx sets the title after `htmx:after:swap`.
- 2026-10-18: **Moves in place with htmx 4 and Alpine's CSP build:** one
  tested version here instead of one per app. Vendored byte for byte from
  npm, each checked against its package (Alpine but for one name since
  2026-12-26).

## The app

- 2026-12-26: **The iPhone app declares one scene,**
  `UIApplicationSupportsMultipleScenes` false: the iOS 27 SDK asks for the
  manifest, and with more than one an iPad offers a second window, which
  nothing here would fill. No patch of tao: the manifest alone fixed the
  turned iPhone's insets.
- 2026-12-23: **The icons are drawn from four SVGs**
  (`src-tauri/icons/source/`) by `cargo xtask icons`, the maintainer's:
  from the site's PNG, Android cut the mark's edges, the iPhone showed it
  too large, and the Mac's square is not Apple's shape.
- 2026-12-23: **Back in an activity Android remade is the app's own**
  (`MainActivity.pageBack`): Tauri's callback is made once, for the first
  activity, and Back then left the app from any page.
- 2026-12-23: **On Android a page that fails to load gives way to the
  start page,** which says why and tries again: Android's own error page
  has no way on. It goes on to the home page, not the page that failed.
- 2026-12-14: **The iPhone app's data stays off its backups too:** the
  plugin marks `Library/Preferences`, `WebKit` and `Cookies` excluded at
  every start; folders, since a file written anew drops its flag.
- 2026-12-09: **The app declares no TV launcher,** the maintainer's:
  Tauri's template's leanback lines taken out, guarded.
- 2026-12-09: **The site knows it is in the app,** the maintainer's: both
  apps add ` oxisle-app` to the user agent, `render_page` draws `data-app`
  on `<html>`, a viewport with no pinch and, on iOS, text following
  Dynamic Type. Every page says `Vary: User-Agent`. A browser keeps its
  pinch.
- 2026-12-08: **The app installs from iOS 26, Android 15 and macOS 14.5,**
  the maintainer's: Android 15's webview is Chrome 124 and macOS 14.5's
  WebKit is Safari 17.5's, both the low bar's. An older phone keeps the
  site in its browser. Tests in `src-tauri/src/lib.rs` hold the projects
  alike.
- 2026-12-07: **A display-size change remakes Android's activity, and its
  old webview goes with it** (`onDestroy`): followed in place, the webview
  kept the old width; Tauri leaves the old one running (tauri #16668).
- 2026-12-07: **Android's text size and Bold text are followed in place**
  (`configChanges`; `onConfigurationChanged` sets the text zoom, which
  Chromium reads only once): remade, the page lost its scroll.
- 2026-12-07: **Bold text is drawn by the site, from the app's word:**
  Android's `MainActivity` puts `BOLD_TEXT_AGENT` on the user agent, the
  page is marked `data-bold-text`, and the stylesheet steps every weight
  up. The iPhone needs none of it while the site's text is the system font,
  which WebKit draws bolder by itself; a font of its own needs the app's
  word there too.
- 2026-12-02: **The stores' steps are written out** (`development.md`, "The
  app"). Production's `assetlinks.json` names Play's key alone: a debug
  keystore's password is public, so its key there would let any build use
  the site's passkeys.
- 2026-11-30: **The Android app asks for `ACCESS_NETWORK_STATE`:** without
  it the webview's `navigator.onLine` stays true offline, and the start
  page said the wrong thing. A normal permission, shown to no one.
- 2026-11-30: **Java 21 alone on the Macs** for the Android builds, a
  long-term release (to 2031). A move to 25 comes later, on its own.
- 2026-11-25: **Android's activity takes what Tauri's template leaves to
  the system, `gen/` edited by hand for it:** Back with no page left sends
  the app to the background, the cookies written on `onStop`, the process
  ended in `onDestroy`, the JNI methods kept from R8, the launch in the
  start page's white. Tests in `src-tauri/src/lib.rs` keep them through a
  `tauri android init`.
- 2026-11-17: **The Android app's data stays off backups and new phones:**
  `allowBackup` off, plus `data_extraction_rules.xml`, as Android 12's
  phone-to-phone transfer ignores the flag. The webview keeps the
  session's cookie.
- 2026-11-02: **The foot follows the bottom inset, not `standalone:`,**
  12px over `--safe-area-bottom`: the app's webview reaches the glass too,
  and its button sat in the rounded corner.
- 2026-10-29: **The page's top adds the top inset, CSS first**
  (`--safe-area-top`, 0 in a browser): the app's webview fills the screen,
  so the status bar lies over the header.
- 2026-10-29: **Android's status bar takes the page's colour,** fading
  down (Google's `GradientProtection`), read from the page's
  `theme-color`, so the app holds no copy.
- 2026-10-29: **The app hands calls, mails and texts to the system**
  (`tauri-plugin-opener`, from Rust alone, so no capabilities file): the
  webview opened a phone number itself and showed an error page.
- 2026-10-29: **The pictures come from a command, iOS's top only, one
  device at a time,** on emulators of their own at full density: `simctl`
  can't swipe or turn, so a Simulator's foot and side stay hand checks;
  all devices at once took a Mac's load to 115.
- 2026-10-29: **The Linux app is an AppImage built in a Docker box of
  Ubuntu 22.04** (`cargo xtask linux`): Tauri's Linux bundlers run only on
  Linux, and its glibc (2.35) reaches one more long-term release than
  Debian 12's.
- 2026-10-28: **The same app on iOS, iPadOS and Android**
  (`src-tauri/gen/`), the maintainer's: every app built from the template
  can go to the stores and reach the device. A second way to put the site
  on a phone, beside the home-screen app, agreed for that reason: the same
  window, start page and live site. The home-screen app stays for visitors
  who don't install.
- 2026-10-28: **A desktop app in the template** (`src-tauri/`): a Tauri 2
  window on the live site, a start page that waits for `/up`, a crate and
  lock of its own so the site's builds never compile Tauri, no
  capabilities, unsigned.
- 2026-10-28: **No Windows installer:** the `.exe` alone is enough.
- 2026-10-28: **A turn glides the page's sides over 500ms** (`@property`):
  the angle that names the camera's side comes after the turn, so the side
  jumped, and 200ms still read as a jump.
- 2026-10-27: **The page reaches the glass (`viewport-fit=cover`):** an
  app's coloured header should run to a phone's edges from day one. The
  sides read the safe-area insets through one pair of variables;
  `public/js/safe-area.js` marks the camera's side, as iOS reports the
  inset on both. `md` and `lg` ask for 480px of height too, so a phone on
  its side keeps the phone's layout.

## Security

- 2026-12-24: **A new password gives this browser a new session secret,**
  and "Sign out every other browser" too (`Session::renew`): a copy of the
  browser's own cookie lived on up to 12 hours, on no list (ASVS 5.0,
  7.2.4). The button is always there. A right password typed again no
  longer proves the session, as it would prove the copy too.
- 2026-12-24: **A PNG's parts beside its pixels are held to 16 MB**
  (`uploads::MAX_BESIDE`): a 650 KB file's colour profile took 1.2 GB
  (measured), 165 MB since. A larger profile is left out, the picture
  taken.
- 2026-12-23: **A link whose mail failed is taken back**
  (`Model::take_back_link`): it held every new link for 30 minutes while
  the page said one was on its way. Since 2026-12-24 a mail cut at 5 s
  keeps its link 10 minutes (`Model::shorten_link`) and a new one waits as
  long, or a slow mail service let anyone fill an inbox with dead links.
- 2026-12-23: **A reset link verifies the address:** its token proves the
  mailbox as the welcome mail's does.
- 2026-12-11: **The mailed links' tokens are indexed,** partial (`IS NOT
  NULL`), so a link's page reads no whole table.
- 2026-12-10: **lettre 0.11.26 taken at once** for RUSTSEC-2026-0665 to
  -0669. Only -0666 was reached, and a visitor chooses 100 characters of a
  mail at most (`NAME_MAX`).
- 2026-12-09: **The second step's code has its own bucket**
  (`rate_limit.second_step`: ten, then one a minute), so a guessed code
  spends none of the password's tries. **Every way in closes in one place**
  (`Session::close_ways_in`): the sessions and the sign-ins waiting for a
  code.
- 2026-12-09: **A password asked again counts in the wrong codes' streak**
  (`Signed::confirm_password`): a session taken from an unlocked computer
  guessed on with no count. Each try is written as wrong before the slow
  hash.
- 2026-12-08: **A typed password is a `Password`, and no secret prints in
  a `Debug`** (`src/hashing.rs`, `tests/printed.rs`). No `PasswordHash`
  type: the hash lives in Loco's generated entity as a `String`.
- 2026-12-08: **A stop waits for the work after the answer**
  (`src/after.rs`): the mails and the uploads' turn on one `TaskTracker`,
  15 s, a mail 5 s. The units stop within 135 s (`TimeoutStopSec`), above
  the longest upload and that wait.
- 2026-12-08: **A sign-in leads back to the page that sent it**
  (`src/return_to.rs`), kept in a cookie, never a `next=` (OWASP): the
  site's own path alone, 15 minutes, once.
- 2026-12-08: **A guest's pages send a signed-in person to the account**
  (`Guest`), not home, whose header links the sign-in. The sign-in's post
  stays open for a stale tab; the reset, the verification and the code's
  page stay open to a link.
- 2026-12-07: **Caddy passes `CF-Connecting-IP` on only from Cloudflare's
  addresses** (`cloudflare_peer`): a process on the box holding the origin
  key named a fresh address each request, 200 of 200 let through.
- 2026-12-05: **A password is set in one write, with what it ends**
  (`Session::set_password`): the link's token, the sessions, the sign-ins
  and the event, on every page alike. Loco's `reset_password` stays,
  called by none (guarded). The code step's wait, try and record are one
  write too.
- 2026-12-05: **Reset and verification tokens are kept as their digests,**
  as sessions are. A link is mailed at most once in 30 minutes an account
  (`LINK_MAIL_MINUTES`), so nobody can replace a live one or fill the
  inbox.
- 2026-12-05: **Indexes for the lookups that scanned a table:**
  `users.avatar`, `sessions.user_id`, `sign_ins.user_id`. The account page
  lists 20 browsers and says how many more.
- 2026-12-05: **An upload has its own time limit,** 110 s on the server
  (`TimeLimit`) and 115 s in the browser, every other request Loco's 15 s:
  a phone's picture was cut. Under Cloudflare's 125 s.
- 2026-12-05: **A sign-up's insert decides a taken address** by the
  email's unique index, no read before it. Any other error is a 500, never
  "check your mail" for a mail that won't come.
- 2026-12-02: **The first admin's password is never typed on the command
  line:** `user:create` prints a one-time link to the reset page (30
  minutes). The page signs nobody in, so the mailed code stays.
- 2026-12-02: **Names in one Unicode form (NFC), addresses' domains in
  ASCII** when saved and looked up (`users::composed`,
  `users::normalized_email`): one mailbox, one account. Passwords stay as
  typed, the maintainer's. A project with a non-ASCII address stored
  before this recomposes its `users.email` once.
- 2026-12-01: **A cross-site post is refused by tower-http's `CsrfLayer`
  on every route** (`CrossSite`), the maintainer's: one layer no handler
  can forget, with the `Origin` fallback OWASP calls mandatory. A post
  with neither header passes, as no browser sent it. tower-http is 0.7.1
  for it, beside Loco's 0.6.
- 2026-11-17: **One avatar is saved at a time, in a task of its own**
  (`uploads::in_turn`), and an account's deletion with its file: a save
  could lose its file to another's clean-up.
- 2026-11-17: **An upload's memory is bounded:** a picture past 144 MB
  decoded is refused from its header (`uploads::MAX_DECODED`), four at
  most made at once (`uploads::Place`), the place going into the blocking
  work. The peak is about 1.7 GB; four slow senders can hold every place
  until the timeout.
- 2026-11-17: **Only root and Caddy open the app's ports,** by an nftables
  table of its own (`app_loopback`): any other process on the box could
  name its own address to the rate limiter. A drop-in for
  `nftables.service` loads it again after each flush (2026-12-07).
- 2026-11-17: **A name is one line.** The welcome mail repeats it to any
  address, so a line break would write the sender's own lines into the
  app's mail. Control characters are refused, the marks that turn text
  around dropped.
- 2026-11-17: **A new password is mailed to the person,** with the browser
  named and a link to choose another (ASVS 4.0.3, 2.2.3).
- 2026-11-04: **An account page,** `/account`: the browsers signed in, a
  new password, the deletion (GDPR's erasure). A sensitive step asks for
  the password only once the session's last proof is older than 15 minutes
  (`proven_at`). A session's last use is written once in five minutes.
- 2026-11-04: **An admin signs in with a second step,** six digits by
  mail; a member with the password alone, unless they add an authenticator
  app. The pending sign-in is no session.
- 2026-11-04: **Wrong codes are counted per account** (`auth_events`):
  after five the account waits, a second doubling to five minutes, and the
  person is mailed. Wrong passwords at the sign-in are not, since a
  stranger could hold up the person's own sign-in. The trail is kept half
  a year.
- 2026-11-04: **Uploads:** the browser shrinks a photo, the server decodes
  it as its check and keeps only what it made, named by its hash, outside
  the site's folder (`settings.uploads.path`). The template's one use is an
  avatar, a 256-pixel JPEG.
- 2026-11-04: **Two roles, `member` and `admin`** (`Role`, in
  `users.role`, read with SQLx, so Loco's entity stays as generated). The
  first admin comes from the command line, never a page.
- 2026-11-02: **Sign-in is a session in the database, not Loco's JWT:** a
  row per sign-in, its secret in an `HttpOnly` cookie, the row keeping its
  SHA-256. 12 hours. Signing out and a reset close it at once.
- 2026-11-02: **Loco's auth API is unmounted, and no config has a JWT
  key.** No magic link: its GET handed a mail scanner the token
  (security.md, #2). `controllers/auth.rs` stays compiled; an app whose
  client wants tokens mounts it with an `auth:` block, its key 64 bytes
  (`openssl rand -base64 64`, RFC 7518 §3.2), never one from git.
- 2026-11-02: **The limiter shows no state before a 429:** a bot could
  pace itself just under the limit.
- 2026-10-31: **The request log names a route, never an address:** a reset
  token in the query stayed valid in the journal for half an hour.
- 2026-10-31: **An email address is lowercase,** stored and looked up.
- 2026-10-31: **The welcome mail links to a page whose button verifies**
  (`/verify`): a mail scanner opening a GET verified the account. No new
  password there, which every new user would type twice.
- 2026-10-31: **The three units keep the service to what it needs:** their
  database their own user's alone, no capabilities, an ordinary service's
  system calls and sockets.
- 2026-10-31: **Caddy's admin API is a unix socket,**
  `/run/caddy/admin.sock`: on `127.0.0.1:2019` any process on the box could
  read the origin key and load a config. Not `admin off`, which makes
  reloads impossible.
- 2026-10-31: **Caddy's unit is hardened by an override file,** so a
  package upgrade keeps it: the package alone scores 8.8.
- 2026-10-31: **Caddy's log drops `X-Origin-Key`:** its error lines
  carried the request's headers into the journal.
- 2026-10-31: **The deployed configs listen on loopback by default:** a
  run without `BINDING` no longer bypasses Caddy. A container sets
  `BINDING=0.0.0.0`.
- 2026-10-30: **A new account's name and email rules are refused with
  their reason** (400), not Loco's silent 200: checked before the account
  is looked up, so the answer says nothing about who exists.
- 2026-10-18: **Passwords: length only, 8 to 128 characters** (NIST SP
  800-63B). A breached-password check is an app's choice.
- 2026-10-18: **The reset link carries its token in the query,** not
  Loco's `#token`: the page is drawn with no JavaScript. Its answers send
  `no-referrer` and `no-store`.
- 2026-10-18: **The security contact lives in the config:** it isn't a
  secret. Production refuses to boot on `example.com`.
- 2026-10-18: **Every review's findings and their status are in
  `docs/security.md`,** updated with every change to auth, sessions,
  headers or the CSP.

## Tests and CI

- 2026-12-26: **A page's own errors fail a test in Chrome, Edge and
  Firefox alone:** Safari's driver, the emulators' Chrome and the apps'
  webviews pass none on. No recorder put into the page there: it would
  start after the page's own scripts, the errors at load, the likeliest,
  already gone, and be lost at every full load. A page breaking in one of
  those browsers alone shows as a test's missed wait.
- 2026-12-26: **The Android phone's app lane stands for the tablet:** the
  app has no code of its own for one. A tablet's look is `cargo xtask
  screens`'s; a lane comes with the first tablet-only native code.
- 2026-12-26: **The runs at a hash on the test machine, not the
  development Mac,** the maintainer's, their log and watcher with them: the
  Mac the work is done on is free while a commit is tested. A branch goes
  there by `cargo xtask push` alone. The scan stays where it was.
- 2026-12-23: **No hand-written script in the repo,** the maintainer's.
  The project's tools are `cargo xtask` words; the check refuses a script
  in any language but `scripts.allowed` (Gradle's wrapper), and no
  `# shell kept:` line keeps one. Recipes that run on a server stay shell:
  Rust isn't there.
- 2026-12-20: **The lanes, the bars, the full run, the site, the app's
  builds and its pictures are shared CI's,** the maintainer's, for every
  project: the same shell runner had drifted in three. A project keeps its
  settings (`xtask/src/main.rs`) alone. A full run's halves are `m1` and
  `m5`.
- 2026-12-20: **`cargo xtask check` and `cargo xtask merge` are the one
  way in,** the maintainer's: their two scripts only called them.
- 2026-12-20: **The app lanes run side by side in one checkout**
  (`beside`), the maintainer's: Android's beside the iPhone's, then the
  iPad's, one app build at a time.
- 2026-12-19: **The Android emulators on API 37.2, the 16 KB page size
  image,** the maintainer's: the only 37.2 image with Play.
- 2026-12-17: **Shared CI is a Rust crate, built by `xtask/`,** its copy
  in `ci/shared/` at `xtask/pin` (2026-12-16, the maintainer's): its repo
  is private, so the copy lets a project made from this one run without
  access. A test holds it to the pin; it is never edited here.
- 2026-12-15: **The iOS lanes on iOS 27.3 a day after its release,** the
  maintainer's exception to the two weeks: the lanes run on the newest
  system.
- 2026-12-15: **The results log is on the Mac the runs are on,** the
  maintainer's: on the other a line was lost whenever that Mac was off.
- 2026-12-10: **An advisory blocks the merge until it is fixed,** the
  maintainer's.
- 2026-12-09: **The app lanes are named by their system**
  (`app-android-17`, `app-ios-27`, `app-ipad-27`), the maintainer's: each
  platform's newest alone; a new major renames its lane.
- 2026-12-09: **The app lanes on a release build, opt-in**
  (`E2E_APP_RELEASE=1`), the maintainer's: only a release shows what R8
  strips.
- 2026-12-09: **The advisories line is green while only accepted ones
  remain,** the maintainer's: a line red every day hid a new one. The ids
  are `.claude/deps.md`'s, audited afresh at every hash.
- 2026-12-09: **One results log, one line shape,** the maintainer's
  (`testing.md`): date, hash, branch, run, the Mac (`M1` or `M5`, read
  from the chip), green or red, the count. A hand check's line is
  `hand <check>`.
- 2026-12-09: **A run tests a hash, from the hash's own copy,** no lane
  unasked; a line is carried only from a hash whose suite is green, with
  its reason.
- 2026-12-09: **A refused form is tested one way**
  (`assert_field_refused`, `assert_none_refused`): the refused field alone
  marked, focused and pointing at its shown line, read from the tags.
- 2026-12-09: **The scan attacks the signed-out forms signed out,** by a
  second name (`visitor.internal`) that never carries the admin's cookie.
  A form with no post from the scan fails the run, and so does Nuclei past
  10 lost requests.
- 2026-12-09: **No hot-reload check of the views,** the maintainer's: no
  project runs `--hot-reload`.
- 2026-12-09: **GitHub Actions stays off,** the maintainer's: the checks
  run on the Macs. `.github/workflows/ci.yaml` stays for a project that
  turns Actions on.
- 2026-12-08: **Every address constant is a mounted route, and every
  redirect goes to one** (`tests/requests/links.rs`).
- 2026-12-08: **The low bar's desktop Chrome is 124,** Android 15's, the
  maintainer's: 114 drew no focus ring nor backdrop. Firefox 128, iOS
  17.5 and Android 15 are the rest (`architecture.md`, "Browsers").
- 2026-12-08: **One iPad web lane, the Air upright,** the maintainer's:
  the 13-inch drew the desktop layout, which other lanes draw. Eighteen
  lanes: eight on the top bar, six on the low, four on the beta.
- 2026-12-07: **The scan gives a verdict:** its forms' bucket is raised
  for the run (`E2E_AUTH_BURST`), since a 429 answered 1,149 of ZAP's
  attacks; Nuclei drops a host after 100 network errors, not 30.
- 2026-12-02: **The top bar is `high`.** A full run is three rounds over
  two Macs, the maintainer's call alone.
- 2026-12-02: **The iOS app has two lanes,** an iPhone and an iPad, through
  Appium: safaridriver drives Safari alone. The site is paused, not cut, as
  a Simulator shares the Mac's network; `window.isTauri` proves a page is
  in the app.
- 2026-12-02: **The scan signs in and attacks:** ZAP's own plan
  (`security/zap.yaml`) as an admin, half an hour at most; a High, a 5xx or
  a lost session fails the run. Docker for the scanners alone, pinned by
  digest, against a throwaway site (2026-12-01).
- 2026-12-02: **The helpers have unit tests of their own** (`tests/js/`,
  Node's runner), and Prettier keeps the JS, JSON and CSS in one style.
- 2026-12-02: **Every Alpine expression is parsed by the CSP build's own
  parser** in the suite, so the suite needs `npm ci`: a refused one showed
  only in a browser.
- 2026-12-01: **The advisories at every suite run,** over the locks and
  npm, so one is seen the day the suite runs.
- 2026-11-19: **The two helpers in `public/js/` are type-checked**
  (`jsconfig.json`, `strict`); the JS tests by `jsconfig.node.json`
  (2026-12-09), since Node's globals would reach the page's scripts.
- 2026-10-29: **The browser tests run in lanes,** each with its own site,
  driver and folder, families side by side, a failure retried once and
  called flaky. What needs DevTools stays Chrome's and Edge's, skipped
  elsewhere with its reason.
- 2026-10-29: **A browser test changes an answer in the page itself**
  (`Page::answer_with`), not through DevTools, so it runs in every lane.
- 2026-10-28: **The stylesheet is checked twice:** in the editor by the
  Tailwind extension, in the checks by ESLint with a Tailwind-aware
  parser, for unknown properties and features too new for Baseline. The
  build needs no Node.
- 2026-10-21: **A browser test presses as a person does,** held 300 ms so
  the press preloads: an instant click hides the race between htmx's swap
  and Alpine's click.
- 2026-10-21: **Health tests on every page kind**
  (`e2e/tests/health.rs`): sideways scroll, 44px targets, the
  accessibility audit (axe-core, vendored), Reduce Motion, twenty loads in
  one tab.
- 2026-10-18: **Browser tests in a crate of their own** (`e2e/`,
  thirtyfour), against a real `--split` build in an environment of its own
  (`e2e`, port 5160), so a run never touches the watch loop.
- 2026-10-18: **The memory tests turn DevTools' log off** while they
  measure: it keeps every element an entry names.

## Working

- 2026-12-26: **No shortcut gets round the checks in the app's Swift and
  Kotlin,** the maintainer's, as the Rust and the JS below: forced unwraps
  refused outside tests, a silenced warning kept only with its reason above
  it (`cargo xtask check`, `shortcuts`).
- 2026-12-25: **No comment switches a check off in the JS,** its tests' too, the
  maintainer's, as `[workspace.lints]` holds the Rust: ESLint's
  `noInlineConfig`, and `@ts-ignore`, its kind, `any` and `*` refused
  (`eslint.config.mjs`). A type cast still passes: it needs a reason.
- 2026-12-25: **No attribute gets round the Rust rules,** the maintainer's,
  the list of 2026-12-10 made stricter: `unwrap_used` and
  `allow_attributes` are `forbid`, so no `#[expect]` silences them, and an
  `#[expect]` without its reason fails. `expect_used` stays `deny`:
  `#[tokio::main]` writes an `#[allow]` of it, which `forbid` refuses.
- 2026-12-10: **This file stays by topic,** each newest first, the
  maintainer's: a choice is looked up by its subject.
- 2026-12-10: **A workaround's release is watched in one place,**
  `.claude/deps.md`'s Workarounds, read by `/deps-check`, the
  maintainer's. It goes when its fix is released and two weeks old.
- 2026-12-10: **The compiler holds CLAUDE.md's Rust rules,** the
  maintainer's: `[workspace.lints]` forbids `unsafe_code` and denies
  `unwrap_used`, `expect_used` and `allow_attributes`, a test free to
  unwrap. The other workspaces copy the list (guarded). A warning silenced
  on purpose is an `#[expect]` with its reason.
- 2026-12-09: **npm's two weeks held by npm** (`.npmrc`,
  `min-release-age=14`), a fix lifting it on its one command. **One Rust
  floor, 1.100. rustc's crash reports go into `target/`** (`RUSTC_ICE`).
- 2026-11-26: **Cargo holds the two weeks for the crates**
  (`global-min-publish-age`, `.cargo/config.toml`), in every workspace. A
  security fix lifts it on its one command; a full `cargo update` fails
  until that fix is two weeks old.
- 2026-11-19: **The maintainer's skills live here too, generic:** the
  method in `.claude/skills/`, what is the starter's own in a list beside
  them (`.claude/review.md` and the rest; `docs/skills.md`), which a new
  project rewrites. Copied both ways, and a guard keeps other projects'
  names, machines and addresses out.
- 2026-11-17: **A page's name is written once, in `views/pages.rs`:** its
  title, its heading and a link that names it.
- 2026-11-02: **One command a block, a hint above it, no `#` comment on
  it:** the copy button should copy the command alone. A pipeline split
  over lines by `&&` stays one block.
- 2026-10-31: **Updates once a month, of releases two weeks old**
  (`prerequisites.md`, Updates): an emulator two days old crashed every
  Android lane. Security fixes don't wait.
- 2026-10-27: **Two small helpers are the only project JavaScript:** the
  htmx and islands glue, and the safe-area mark (`src/paths.rs`).
- 2026-10-22: **No linter runs on its own in the editor:** `cargo check` on
  save fought the watch loop for `target/`.
- 2026-10-21: **One job, one implementation is Rule no. 1,** and a break
  that could come back gets a guard in `tests/one_job.rs`: a sister app
  drifted into three folds and two sending states.
- 2026-10-15: **CLAUDE.md holds rules only, under 8 KB.** Knowledge lives
  in `docs/`; a rule a test can check becomes a test.
- 2026-10-05: **Commit messages name no tool or AI.**
- 2026-10-03: **Generators run in a scratch `git worktree`,** their files
  brought over with editing tools, so every change shows as a diff.

## Ended

Choices that held once, kept so nobody finds them in git and thinks they
still do.

| From | What | Ended |
|---|---|---|
| 2026-12-09 | The runner as `ci/run.sh` with `ci/lib.sh` copied into each project | 2026-12-17, shared CI's crate |
| 2026-11-29 | npm's young packages held by `overrides` | 2026-12-09, npm's own age rule |
| 2026-11-25 | `leptos` and `leptos_macro` vendored with the lazy loader's fix (#5024) | 2026-12-18, Leptos 0.9.0-rc2 |
| 2026-11-17 | A cross-site post refused by an extractor (`SameSite`), before it by a check of `Sec-Fetch-Site` in each handler (2026-11-02) | 2026-12-01, a layer on every route: the `Origin` was never looked at |
| 2026-11-17 | Android's `enableEdgeToEdge` called again at a day-night switch | 2026-11-30, androidx does it |
| 2026-11-11 | RUSTSEC-2026-0459 (SQLite before 3.54) accepted | 2026-12-02, sqlx 0.9.1 |
| 2026-10-31 | No deployed copy signs with a JWT secret from git | 2026-11-02, no JWT |
| 2026-10-30 | Who may ask for a magic link a setting | 2026-11-04, the auth API unmounted |
| 2026-10-19 | Leptos from a fork, for the islands loader's idle timeout (#4978) | 2026-11-10, Leptos 0.9 |
| 2026-10-18 | JWTs live one day | 2026-11-02, no JWT |
| 2026-10-15 | cargo-leptos patched, then from a commit (2026-10-30), for the split build's stale names (#691, wasm-split #79) | 2026-11-10, cargo-leptos 0.3.12 |

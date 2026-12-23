//! Rule no. 1, one job, one implementation (CLAUDE.md, docs/one-job.md),
//! read as source where a one-job break could come back: each test names
//! a pattern that belongs to one job's one implementation, and the files it
//! may stand in, its home. A code line anywhere else under `src/` that
//! holds it fails, with the file and line and the row to build from.
//! Comments are not read: a comment may name what the code may not do.
//!
//! A new guard is one `assert_one_home` call, its doc saying which break it
//! keeps out and when it was found. Some read wider and by their own rule:
//! the long files' guard, the Rust under `migration/src` and
//! `src-tauri/src` too; the epics' ids, the repo's text; the hex colours,
//! the stylesheet; htmx's request attributes, the island's list against
//! the stylesheet's and htmx's own; the browser lanes, the settings' table
//! against nextest's profiles; the skills, `.claude/skills/` against
//! docs/skills.md; the test files, tests/ against its `mod` lines and
//! nextest's one-thread group.

use std::{
    fs,
    path::{Path, PathBuf},
};

use app::views::{
    layout::{APP_AGENT, BOLD_TEXT_AGENT},
    pages,
};

/// The project's `src/`.
fn src() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src")
}

/// Every `.rs` file under `dir`, in a stable order.
fn sources(dir: &Path) -> Vec<PathBuf> {
    let mut entries: Vec<PathBuf> = fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .collect();
    entries.sort();
    let mut found = Vec::new();
    for path in entries {
        if path.is_dir() {
            found.extend(sources(&path));
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            found.push(path);
        }
    }
    found
}

/// `text`'s code lines, numbered from 1: a line that is a comment is not
/// code.
fn code_lines(text: &str) -> impl Iterator<Item = (usize, &str)> {
    text.lines()
        .enumerate()
        .filter(|(_, line)| !line.trim_start().starts_with("//"))
        .map(|(index, line)| (index + 1, line))
}

/// Each `.rs` file under `src/` with its path from there and its text.
fn files() -> Vec<(String, String)> {
    let src = src();
    sources(&src)
        .into_iter()
        .map(|path| {
            let relative = path
                .strip_prefix(&src)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            let text =
                fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            (relative, text)
        })
        .collect()
}

/// The code lines under `src/` holding `pattern`, as `src/path:line`,
/// outside the files of `home` (paths from `src/`).
fn outside_home(pattern: &str, home: &[&str]) -> Vec<String> {
    outside_home_by(home, |line| line.contains(pattern))
}

/// [`outside_home`] in any case, for a name read in any case: a header's
/// (`Sec-Fetch-Site` and `sec-fetch-site` alike).
fn outside_home_any_case(pattern: &str, home: &[&str]) -> Vec<String> {
    let pattern = pattern.to_lowercase();
    outside_home_by(home, |line| line.to_lowercase().contains(&pattern))
}

/// The code lines under `src/` that `holds` picks, outside the files of
/// `home`.
fn outside_home_by(home: &[&str], holds: impl Fn(&str) -> bool) -> Vec<String> {
    files()
        .into_iter()
        .filter(|(relative, _)| !home.contains(&relative.as_str()))
        .flat_map(|(relative, text)| {
            code_lines(&text)
                .filter(|(_, line)| holds(line))
                .map(|(number, line)| format!("src/{relative}:{number}: {}", line.trim()))
                .collect::<Vec<_>>()
        })
        .collect()
}

/// Fails with every line holding `pattern` outside `home`, and the row to
/// build from instead.
fn assert_one_home(pattern: &str, home: &[&str], row: &str) {
    assert_none_outside(pattern, &outside_home(pattern, home), row);
}

/// [`assert_one_home`] in any case ([`outside_home_any_case`]).
fn assert_one_home_any_case(pattern: &str, home: &[&str], row: &str) {
    assert_none_outside(pattern, &outside_home_any_case(pattern, home), row);
}

/// The one failure message of both.
fn assert_none_outside(pattern: &str, found: &[String], row: &str) {
    assert!(
        found.is_empty(),
        "`{pattern}` outside its one implementation; build it from {row} (docs/one-job.md):\n{}",
        found.join("\n")
    );
}

/// Every migration says it runs in one transaction: sea-orm-migration
/// 2.0.4 runs SQLite's outside one by default (sea-orm #3136), so a start
/// stopped between two statements leaves a migration's tables without its
/// record, and the next start fails on "table already exists" (an islands
/// app on this stack, 2026-12-03; here five of nine lacked it until
/// 2026-12-14, and a new project inherits them). `Some(false)` only on the
/// list, where a migration turns the foreign keys off, which a transaction
/// ignores; none here.
#[test]
fn every_migration_runs_in_one_transaction() {
    const OUTSIDE: [&str; 0] = [];
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("migration/src");
    let mut found = Vec::new();
    for path in sources(&folder) {
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        if !name.starts_with('m') {
            continue;
        }
        let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let declared = text.contains("fn use_transaction(&self) -> Option<bool> {");
        let outside = text.contains("Some(false)");
        let expected_outside = OUTSIDE.contains(&name.as_str());
        if !declared {
            found.push(format!("migration/src/{name}: no `use_transaction`"));
        } else if outside != expected_outside {
            found.push(format!(
                "migration/src/{name}: `Some(false)` {}",
                if outside {
                    "outside the list"
                } else {
                    "missing"
                }
            ));
        }
    }
    assert!(
        found.is_empty(),
        "each migration takes `fn use_transaction(&self) -> Option<bool> {{ Some(true) }}` (the migration skill):\n{}",
        found.join("\n")
    );
}

/// Every query is a checked macro, its values bound (`query!`, src/sql.rs):
/// no SQL built from text, the ways a `format!` reaches SQLite past sqlx's
/// `SqlSafeStr` and Sea-ORM's builder, and no unchecked `sqlx::query(…)`.
/// The migrations' raw SQL is `migration/`'s, outside the scan (a sister
/// project's, `/alignment` guards 152, 2026-12-14).
#[test]
fn every_query_is_bound_and_checked() {
    for pattern in [
        "AssertSqlSafe",
        "QueryBuilder",
        ".push_unseparated(",
        "Statement::from_string(",
        "Statement::from_sql_and_values(",
        "execute_unprepared(",
        "raw_sql(",
        "sqlx::query(",
        "sqlx::query_as(",
        "sqlx::query_scalar(",
        "sqlx::query_with(",
        "sqlx::query_as_with(",
        "sqlx::query_scalar_with(",
    ] {
        assert_one_home(pattern, &[], "`sqlx::query!` on `sql::pool` (src/sql.rs)");
    }
}

/// No SQL of SQLite's own for case or accents (`lower`, `upper`, `LIKE`,
/// `COLLATE`, `NOCASE`), which know A to Z alone: text is compared as it
/// is stored, normalized once (`normalized_email`, `composed`) (a sister
/// project's, `/alignment` guards 11, 2026-12-14). ` LIKE ` stays as
/// written, the word in Rust's prose.
#[test]
fn no_sql_folds_or_sorts_text_by_case() {
    assert_one_home(
        " LIKE ",
        &[],
        "the text as stored, normalized once (docs/one-job.md)",
    );
    for pattern in ["lower(", "upper(", "collate ", "nocase"] {
        assert_one_home_any_case(
            pattern,
            &[],
            "the text as stored, normalized once (docs/one-job.md)",
        );
    }
}

/// Reduce Motion is the one rule in the stylesheet: never `motion-reduce:`
/// on a class, nor a second media query for it (a sister project's,
/// `/alignment` guards 47, 2026-12-14).
#[test]
fn reduce_motion_is_one_rule() {
    let row = "the one Reduce Motion rule in style/tailwind.css";
    assert_one_home("motion-reduce:", &[], row);
    let css = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("style/tailwind.css"))
        .unwrap_or_else(|e| panic!("style/tailwind.css: {e}"));
    assert_eq!(
        css.matches("@media (prefers-reduced-motion").count(),
        1,
        "{row}, docs/one-job.md"
    );
}

/// An arrow is an icon, never a typed sign (a sister project's paging said
/// "‹ Prethodna" until 2026-10-21; `/alignment` guards 73, 2026-12-14).
#[test]
fn every_arrow_is_an_icon() {
    for sign in ["‹", "›", "←", "→", "↑", "↓", "«", "»"] {
        assert_one_home(sign, &[], "an icon, never a typed sign (docs/one-job.md)");
    }
}

/// A fill under the pointer eases one way: none in the template yet, so
/// `hover:bg-` and `transition-colors` are refused until the first brings
/// its one easing to style/tailwind.css (a sister project's, `/alignment`
/// guards 157, 2026-12-14).
#[test]
fn a_hover_fill_eases_one_way() {
    for pattern in ["hover:bg-", "transition-colors"] {
        assert_one_home(
            pattern,
            &[],
            "a hover fill's one easing, first written in style/tailwind.css (docs/one-job.md)",
        );
    }
}

/// A browser test's reload is `Page::reload` (e2e/src/page.rs), never the
/// driver's own `refresh` nor a `location.reload` of its own: a driver's
/// refresh can answer before the load begins, and a check after it read
/// the old page (a sister project's, 2026-12-11; `/alignment` guards 154,
/// 2026-12-14).
#[test]
fn every_browser_tests_reload_is_page_reload() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let home = root.join("e2e/src/page.rs");
    let found: Vec<String> = ["e2e/src", "e2e/tests"]
        .iter()
        .flat_map(|dir| sources(&root.join(dir)))
        .filter(|path| *path != home)
        .flat_map(|path| {
            let text =
                fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            code_lines(&text)
                .filter(|(_, line)| line.contains(".refresh()") || line.contains("location.reload"))
                .map(|(number, line)| format!("{}:{number}: {}", path.display(), line.trim()))
                .collect::<Vec<_>>()
        })
        .collect();
    assert!(
        found.is_empty(),
        "a page reloaded outside `Page::reload` (e2e/src/page.rs):\n{}",
        found.join("\n")
    );
}

/// An island lives in `src/islands.rs` or its folder, the one module both
/// halves compile: one marked anywhere else renders but never runs
/// (CLAUDE.md, Islands, htmx and Alpine; a guard since 2026-12-10).
#[test]
fn every_island_lives_in_the_islands_module() {
    let found: Vec<String> = outside_home_by(&[], |line| line.contains("#[island"))
        .into_iter()
        .filter(|line| !line.starts_with("src/islands.rs:") && !line.starts_with("src/islands/"))
        .collect();
    assert_none_outside(
        "#[island",
        &found,
        "`src/islands.rs` and `src/islands/`, the module both halves compile",
    );
}

/// A link is a 44px tap target from one place, `tap_target!`
/// (views/classes.rs): its shape on one code line of `src/`, the macro's,
/// so even the shell's own links build on it. By the job, not by a sister
/// project's value: there, the target is a padding cancelled by a margin
/// (2026-12-10).
#[test]
fn every_small_link_is_a_tap_target() {
    let pattern = "inline-flex min-h-11";
    let found = outside_home(pattern, &[]);
    assert!(
        found.len() == 1 && found[0].starts_with("src/views/classes.rs:"),
        "`{pattern}` written outside `tap_target!` (views/classes.rs), the one tap target of a link (docs/one-job.md):\n{}",
        found.join("\n")
    );
}

/// A mail is a view (`src/views/mail.rs`), never a generator's Tera
/// template (CLAUDE.md, Where this project differs), which escapes nothing
/// a visitor typed: `mail_template` and `mail_template_now` in no code line
/// of the workspace, the app's and its migrations' and examples' (an
/// islands app on this stack's guard, 2026-12-10). Loco's generated auth
/// mailer sends its views too, so it needs no exception.
#[test]
fn a_mail_is_a_view() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut found = outside_home("mail_template", &[]);
    for dir in ["migration/src", "examples"] {
        for path in sources(&root.join(dir)) {
            let text =
                fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            let relative = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .display()
                .to_string();
            found.extend(
                code_lines(&text)
                    .filter(|(_, line)| line.contains("mail_template"))
                    .map(|(number, line)| format!("{relative}:{number}: {}", line.trim())),
            );
        }
    }
    assert_none_outside(
        "mail_template",
        &found,
        "a view in src/views/mail.rs, sent as `AuthMailer` sends (src/mailers/auth.rs)",
    );
}

/// The compiler's rules are one list (Cargo.toml's `[workspace.lints]`):
/// src-tauri's, e2e's and xtask's workspaces cannot inherit it, so they
/// copy it, the same (xtask's on its package), and every crate of the
/// repo takes it, the vendored
/// Leptos and shared CI's copy (ci/shared/, its own repo's) apart
/// (2026-12-10).
#[test]
fn every_crate_takes_the_one_list_of_lints() {
    fn manifests(dir: &Path, found: &mut Vec<PathBuf>) {
        let mut entries: Vec<PathBuf> = fs::read_dir(dir)
            .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .collect();
        entries.sort();
        for path in entries {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            if path.is_dir() {
                let skipped = ["target", "vendor", "node_modules", "gen"];
                if !name.starts_with('.') && !skipped.contains(&name.as_ref()) {
                    manifests(&path, found);
                }
            } else if name == "Cargo.toml" {
                found.push(path);
            }
        }
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let read = |manifest: &str| {
        fs::read_to_string(root.join(manifest)).unwrap_or_else(|e| panic!("{manifest}: {e}"))
    };
    let lints = |manifest: &str| {
        read(manifest)
            .lines()
            .skip_while(|line| *line != "[workspace.lints.rust]")
            .take_while(|line| *line != "[lints]")
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
            .collect::<Vec<_>>()
            .join("\n")
    };
    let site = lints("Cargo.toml");
    assert!(site.contains("unsafe_code = \"forbid\""), "{site}");
    for workspace in ["src-tauri/Cargo.toml", "e2e/Cargo.toml"] {
        assert_eq!(lints(workspace), site, "{workspace}'s lints");
    }
    // xtask's on its package: shared CI's copy beside it takes none.
    let xtask = read("xtask/Cargo.toml")
        .lines()
        .skip_while(|line| *line != "[lints.rust]")
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .collect::<Vec<_>>()
        .join("\n");
    assert_eq!(
        xtask,
        site.replace("[workspace.lints.", "[lints."),
        "xtask's lints"
    );
    let mut found = Vec::new();
    manifests(root, &mut found);
    for path in &found {
        let member = path.strip_prefix(root).unwrap_or(path).to_string_lossy();
        if member == "ci/shared/Cargo.toml" || member == "xtask/Cargo.toml" {
            continue;
        }
        assert!(
            read(&member).contains("\n[lints]\nworkspace = true\n"),
            "{member} does not take the workspace's lints"
        );
    }
    // The site, its migrations, the app, its plugin, the browser tests.
    assert!(found.len() >= 5, "only {found:?}");
}

/// A page's title is its own name, the shell adding the app's after it:
/// three pages wrote it themselves, two ways and once not at all, until
/// 2026-10-21.
#[test]
fn every_title_gets_the_apps_name_from_the_shell() {
    for pattern in ["| {APP_NAME}", "· {APP_NAME}", "- {APP_NAME}"] {
        assert_one_home(
            pattern,
            &["views/layout.rs"],
            "`full_title` (views/layout.rs), the title the page's name alone",
        );
    }
}

/// The mails name the app by `APP_NAME`: the welcome and reset mails said
/// "Welcome to Loco!" and "The Loco Team", Loco's starter wording, until
/// 2026-12-05. No code line of the mails' views or the mailers says Loco.
#[test]
fn no_mail_names_loco() {
    let found: Vec<String> = files()
        .into_iter()
        .filter(|(relative, _)| relative == "views/mail.rs" || relative.starts_with("mailers/"))
        .flat_map(|(relative, text)| {
            code_lines(&text)
                .filter(|(_, line)| line.contains("Loco"))
                .map(|(number, line)| format!("src/{relative}:{number}: {}", line.trim()))
                .collect::<Vec<_>>()
        })
        .collect();
    assert!(
        found.is_empty(),
        "a mail names Loco, not APP_NAME:\n{}",
        found.join("\n")
    );
}

/// The boot says whether cookies go by their `__Host-` names: without the
/// call a site served over HTTPS writes `__Host-session` and reads
/// `session`, and nobody stays signed in. Every test runs on plain HTTP,
/// so only this line catches the call gone (the review of 2026-12-05).
#[test]
fn the_boot_says_whether_cookies_go_by_their_host_names() {
    let app = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/app.rs"))
        .expect("src/app.rs");
    let boot = app
        .split_once("async fn after_context")
        .and_then(|(_, rest)| rest.split_once("\n    }\n"))
        .map(|(body, _)| body)
        .expect("src/app.rs: no `after_context`");
    assert!(
        code_lines(boot).any(|(_, line)| line.trim() == "cookies::serve_over_https(&ctx);"),
        "`after_context` (src/app.rs) no longer calls `cookies::serve_over_https`"
    );
}

/// A request's line in the log names its route by `logged_path`: the
/// cross-site layer read the pattern itself until 2026-12-05.
#[test]
fn a_route_is_logged_one_way() {
    assert_one_home(
        "MatchedPath",
        &["middleware/request_log.rs"],
        "`logged_path` (src/middleware/request_log.rs)",
    );
}

/// The site's public origin is read in one place, `site_address`: seven
/// files read `server.host` themselves until 2026-12-14 (a sister
/// project's guard, `/alignment` guards 28).
#[test]
fn every_address_the_site_gives_out_starts_from_one_base() {
    assert_one_home(
        "config.server.host",
        &["settings.rs"],
        "`settings::site_address` (src/settings.rs)",
    );
}

/// An upload's body limit is set in one place, `upload_route`, beside
/// `MAX_BYTES` (a sister project's guard, `/alignment` guards 68,
/// 2026-12-14).
#[test]
fn every_upload_route_is_upload_route() {
    assert_one_home(
        "DefaultBodyLimit",
        &["uploads.rs"],
        "`uploads::upload_route` (src/uploads.rs)",
    );
}

/// A page's request made again from the parts a handler kept is
/// `RequestHead`'s, and `no-store` is `no_store`'s (render.rs): two
/// handlers and five answers wrote them by hand until 2026-12-14 (a sister
/// project's guard, `/alignment` guards 155). The files' fallback
/// (controllers/not_found.rs) keeps a body-less copy of a request it still
/// sends on whole. The error page built one field by field from an empty
/// request until 2026-12-19.
#[test]
fn a_requests_head_and_no_store_are_written_once() {
    let rebuilt = outside_home_by(&["render.rs", "controllers/not_found.rs"], |line| {
        (line.contains("Request::from_parts(") || line.contains("Request::new("))
            && line.contains("Body::empty()")
    });
    assert!(
        rebuilt.is_empty(),
        "a request's head built by hand; build it from `RequestHead` (src/render.rs):\n{}",
        rebuilt.join("\n")
    );
    let no_store = outside_home_by(&["render.rs"], |line| {
        line.contains("\"no-store\"") && !line.contains("assert")
    });
    assert!(
        no_store.is_empty(),
        "`no-store` written by hand; build it from `no_store` (src/render.rs):\n{}",
        no_store.join("\n")
    );
}

/// Where `pattern` stands in `text`'s code lines, read with no white space,
/// so a call split over lines is read whole: each finding's line number,
/// in any case.
fn found_across_lines(text: &str, pattern: &str) -> Vec<usize> {
    let pattern: String = pattern
        .chars()
        .filter(|c| !c.is_whitespace())
        .flat_map(char::to_lowercase)
        .collect();
    let (code, lines): (String, Vec<usize>) = code_lines(text)
        .flat_map(|(number, line)| {
            line.chars()
                .filter(|c| !c.is_whitespace())
                .flat_map(char::to_lowercase)
                .map(move |c| (c, number))
        })
        .unzip();
    code.match_indices(&pattern)
        .map(|(at, _)| lines[code[..at].chars().count()])
        .collect()
}

/// The check's own reading: a literal on the line after its call is found.
#[test]
fn the_redirect_check_reads_across_lines() {
    assert_eq!(found_across_lines("(LOCATION, \"/\")", "LOCATION, \""), [1]);
    assert_eq!(
        found_across_lines("x;\nRedirect::to(\n    \"/a\",\n)", "Redirect::to(\""),
        [2]
    );
    assert_eq!(
        found_across_lines(
            "// Redirect::to(\"/\")\nRedirect::to(PATH)",
            "Redirect::to(\""
        ),
        Vec::<usize>::new()
    );
}

/// A redirect goes to an address constant, which `links.rs` checks is a
/// mounted route: the sign-in landed on a bare `"/"` until 2026-12-08.
/// Read across lines, so a literal on the line after its call is seen
/// too; axum's `Redirect` as Loco's (`/alignment` guards 69, 2026-12-14).
#[test]
fn a_redirect_goes_to_an_address_constant() {
    let row = "an address constant (`PATH` and its siblings in the controllers)";
    let found: Vec<String> = files()
        .into_iter()
        .flat_map(|(relative, text)| {
            [
                "LOCATION, \"",
                "redirect(\"",
                "Redirect::to(\"",
                "Redirect::permanent(\"",
                "Redirect::temporary(\"",
                "\"hx-redirect\", \"",
                "\"hx-location\", \"",
            ]
            .iter()
            .flat_map(|pattern| found_across_lines(&text, pattern))
            .map(|line| format!("src/{relative}:{line}"))
            .collect::<Vec<_>>()
        })
        .collect();
    assert!(
        found.is_empty(),
        "a redirect to a literal; build it from {row}:\n{}",
        found.join("\n")
    );
}

/// A field's label is `LABEL`: its look was written out in thirteen labels
/// until 2026-12-05. No code line outside views/classes.rs spells it.
#[test]
fn a_label_looks_one_way() {
    let found: Vec<String> = files()
        .into_iter()
        .filter(|(relative, _)| relative != "views/classes.rs")
        .flat_map(|(relative, text)| {
            code_lines(&text)
                .filter(|(_, line)| line.contains("block font-semibold"))
                .map(|(number, line)| format!("src/{relative}:{number}: {}", line.trim()))
                .collect::<Vec<_>>()
        })
        .collect();
    assert!(
        found.is_empty(),
        "a label's look outside LABEL:\n{}",
        found.join("\n")
    );
}

/// Colours by role alone (style/tailwind.css, docs/look.md): the buttons'
/// `text-white`, the dialog's `gray-950/40` and the page's missing
/// background were outside the roles until 2026-12-05. No code line in
/// src/ names Tailwind's white, black or a palette step.
#[test]
fn colours_are_roles() {
    const PALETTE: [&str; 22] = [
        "slate", "gray", "zinc", "neutral", "stone", "red", "orange", "amber", "yellow", "lime",
        "green", "emerald", "teal", "cyan", "sky", "blue", "indigo", "violet", "purple", "fuchsia",
        "pink", "rose",
    ];
    let off_role = |line: &str| {
        line.split(|c: char| c.is_whitespace() || c == '"')
            // An opacity read with its colour: `bg-black/50` is black.
            .map(|class| class.split('/').next().unwrap_or(class))
            .any(|class| {
                class.ends_with("-white")
                    || class.ends_with("-black")
                    || PALETTE.iter().any(|name| {
                        class
                            .split_once(&format!("-{name}-"))
                            .is_some_and(|(_, step)| step.starts_with(|c: char| c.is_ascii_digit()))
                    })
            })
    };
    let found: Vec<String> = files()
        .into_iter()
        .flat_map(|(relative, text)| {
            code_lines(&text)
                .filter(|(_, line)| off_role(line))
                .map(|(number, line)| format!("src/{relative}:{number}: {}", line.trim()))
                .collect::<Vec<_>>()
        })
        .collect();
    assert!(
        found.is_empty(),
        "a colour outside the roles:\n{}",
        found.join("\n")
    );
}

/// A password is set by `Session::set_password` alone, in one write with
/// the sessions it ends: the reset page, the account page and the API each
/// called Loco's `reset_password` and ended the sessions in a second write,
/// the API not at all, until 2026-12-05. The method stays as Loco made it;
/// no code line outside the users model calls it.
#[test]
fn a_password_is_set_in_one_place() {
    let found: Vec<String> = files()
        .into_iter()
        .filter(|(relative, _)| relative != "models/users.rs")
        .flat_map(|(relative, text)| {
            code_lines(&text)
                .filter(|(_, line)| line.contains(".reset_password("))
                .map(|(number, line)| format!("src/{relative}:{number}: {}", line.trim()))
                .collect::<Vec<_>>()
        })
        .collect();
    assert!(
        found.is_empty(),
        "a password set outside Session::set_password:\n{}",
        found.join("\n")
    );
}

/// The site's language is `LANG`: eleven pages, the mails, the 429 page
/// and the manifest each wrote `"en"` until 2026-12-01, so a site in
/// another language had to find them all; `security.txt`'s
/// `Preferred-Languages` until 2026-12-02.
#[test]
fn the_sites_language_is_written_once() {
    for pattern in ["lang: \"", "lang=\"", "\"lang\": \"", "Languages: en"] {
        assert_one_home(pattern, &["views/layout.rs"], "`LANG` (views/layout.rs)");
    }
}

/// A name is composed (NFC) and an address's domain made ASCII in one
/// place each, `users::composed` and `users::normalized_email`
/// (2026-12-02): a second normalizing somewhere would let one field drift
/// from the other. The crates' names are the pattern, whatever call.
#[test]
fn text_is_normalized_in_one_place() {
    for pattern in ["icu_normalizer", "unicode_normalization", "idna::"] {
        assert_one_home(
            pattern,
            &["models/users.rs"],
            "`composed` (models/users.rs)",
        );
    }
}

/// `SURFACE_HEX` and `BRAND_HEX` repeat two of the stylesheet's role
/// colours where CSS can't reach (2026-12-01). Each pair below is the
/// stylesheet's line and the hex of its Tailwind colour: a new colour
/// changes the line, its constant and the pair here together.
#[test]
fn the_hex_colours_are_the_stylesheets() {
    use app::views::layout::{BRAND_HEX, SURFACE_HEX};
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("style/tailwind.css");
    let css = fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    for (line, hex, constant) in [
        (
            "--color-surface: var(--color-white);",
            "#ffffff",
            SURFACE_HEX,
        ),
        (
            "--color-primary: var(--color-blue-600);",
            "#155dfc",
            BRAND_HEX,
        ),
    ] {
        assert!(
            css.contains(line),
            "style/tailwind.css no longer holds `{line}`: give its new colour's hex to its constant in src/views/layout.rs and here"
        );
        assert_eq!(constant, hex, "`{line}` is {hex}");
    }
}

/// The app's start page (src-tauri/offline/index.html) copies four role
/// colours as hex, since it loads no stylesheet of the site's: each is its
/// constant's, or its stylesheet line's Tailwind hex, so a new colour can't
/// leave the start page, and the launch tested against its `--surface`,
/// behind (2026-12-11).
#[test]
fn the_start_pages_colours_are_the_sites() {
    use app::views::layout::{BRAND_HEX, SURFACE_HEX};
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let read = |path: &str| {
        let path = root.join(path);
        fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
    };
    let page = read("src-tauri/offline/index.html");
    let css = read("style/tailwind.css");
    for (role, hex, line) in [
        ("--surface", SURFACE_HEX, None),
        ("--primary", BRAND_HEX, None),
        (
            "--ink",
            "#101828",
            Some("--color-ink: var(--color-gray-900);"),
        ),
        (
            "--ink-muted",
            "#4a5565",
            Some("--color-ink-muted: var(--color-gray-600);"),
        ),
    ] {
        let wanted = format!("{role}: {hex};");
        assert!(
            page.contains(&wanted),
            "src-tauri/offline/index.html: `{wanted}`, the site's colour"
        );
        if let Some(line) = line {
            assert!(
                css.contains(line),
                "style/tailwind.css no longer holds `{line}`: give its new hex to the start page and here"
            );
        }
    }
}

/// The start page's Try again moves as the site's buttons do: the site
/// has no press, so the start page draws none either, no `:active`, no
/// scale, no tap highlight, its label not selectable (`/alignment` apps 5,
/// 2026-12-14). A press given to the site fails here, to be given to the
/// start page too.
#[test]
fn the_start_pages_button_moves_as_the_sites() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let page = fs::read_to_string(root.join("src-tauri/offline/index.html"))
        .unwrap_or_else(|e| panic!("the start page: {e}"));
    let pressed = outside_home_by(&[], |line| line.contains("active:"));
    assert!(
        pressed.is_empty(),
        "the site has a press now: give the start page the same, and change this test:\n{}",
        pressed.join("\n")
    );
    for drawn in [":active", "scale(", "scale:"] {
        assert!(
            !page.contains(drawn),
            "src-tauri/offline/index.html: `{drawn}`, a press the site has not"
        );
    }
    for wanted in [
        "-webkit-tap-highlight-color: transparent;",
        "-webkit-user-select: none;",
        "user-select: none;",
    ] {
        assert!(
            page.contains(wanted),
            "src-tauri/offline/index.html: `{wanted}` missing"
        );
    }
}

/// The names in `list`'s brackets (`[hx-get], [hx-post]`), sorted.
fn bracketed(list: &str) -> Vec<String> {
    let mut names: Vec<String> = list
        .split('[')
        .skip(1)
        .filter_map(|rest| rest.split(']').next())
        .map(|name| name.trim().to_owned())
        .collect();
    names.sort();
    names
}

/// A busy button is one list of selectors: `busy:`'s own and Reduce
/// Motion's reset of its delay (style/tailwind.css), where CSS can't share
/// a list. The loading bar's pair drifted (2026-12-02); this pair has no
/// other guard.
#[test]
fn a_busy_button_is_one_list_of_selectors() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("style/tailwind.css");
    let css = fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let selectors = |list: &str| -> Vec<String> {
        list.split(',')
            .map(|selector| selector.split_whitespace().collect::<Vec<_>>().join(" "))
            .filter(|selector| !selector.is_empty())
            .collect()
    };
    let variant = css
        .split_once("@custom-variant busy {")
        .and_then(|(_, rest)| rest.split_once("&:is("))
        .and_then(|(_, rest)| rest.split_once(") {"))
        .map(|(list, _)| selectors(list))
        .unwrap_or_else(|| panic!("style/tailwind.css: no `busy:` variant"));
    let reduced = css
        .split("}\n")
        .filter_map(|rule| rule.split_once('{'))
        .filter(|(_, body)| body.contains("transition: opacity 0s 200ms"))
        .map(|(list, _)| {
            let list = list.rsplit_once("*/").map_or(list, |(_, after)| after);
            selectors(list)
        })
        .find(|list| {
            list.iter()
                .all(|selector| selector.ends_with(r#"[type="submit"]"#))
        })
        .unwrap_or_else(|| panic!("style/tailwind.css: no Reduce Motion rule for a busy button"));
    assert!(!variant.is_empty(), "`busy:` names no selector");
    assert_eq!(
        variant, reduced,
        "style/tailwind.css: `busy:` and its Reduce Motion rule name other buttons"
    );
}

/// "A move" is a request from an element with none of htmx's request
/// attributes, named once in `OWN_REQUEST` (src/islands.rs) and again in
/// the loading bar's selectors (style/tailwind.css), where CSS can't read
/// Rust; both are htmx's own list (its vendored file). The bar's list had
/// two of htmx's seven while the island's check had one (2026-12-02).
#[test]
fn a_move_is_one_list_of_htmxs_request_attributes() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let read = |path: &Path| {
        fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
    };
    let islands = read(&root.join("src/islands.rs"));
    let rust = islands
        .split_once("const OWN_REQUEST")
        .and_then(|(_, rest)| rest.split_once("];"))
        .map(|(list, _)| list.split_once('=').map_or(list, |(_, items)| items))
        .unwrap_or_else(|| panic!("src/islands.rs: no `OWN_REQUEST` list"));
    let mut ours: Vec<String> = rust
        .split('"')
        .skip(1)
        .step_by(2)
        .map(str::to_owned)
        .collect();
    ours.sort();
    assert!(!ours.is_empty(), "`OWN_REQUEST` names no attribute");
    let css = read(&root.join("style/tailwind.css"));
    let bars: Vec<Vec<String>> = css
        .split(":not(")
        .skip(1)
        .filter_map(|rest| rest.split_once(')').map(|(list, _)| list))
        .filter(|list| list.contains("[hx-"))
        .map(bracketed)
        .collect();
    assert_eq!(
        bars.len(),
        2,
        "style/tailwind.css: the loading bar's two selectors, its own and Reduce Motion's"
    );
    for bar in bars {
        assert_eq!(
            bar, ours,
            "style/tailwind.css's loading bar and `OWN_REQUEST` (src/islands.rs) name other attributes"
        );
    }
    let vendor = root.join("public/vendor");
    let htmx = fs::read_dir(&vendor)
        .unwrap_or_else(|e| panic!("{}: {e}", vendor.display()))
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .find(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("htmx-") && name.ends_with(".min.js"))
        })
        .unwrap_or_else(|| panic!("no htmx under {}", vendor.display()));
    let source = read(&htmx);
    let theirs = source
        .split_once("\"[hx-action]")
        .and_then(|(_, rest)| rest.split_once('"'))
        .map(|(rest, _)| bracketed(&format!("[hx-action]{rest}")))
        .unwrap_or_else(|| panic!("{}: no request attributes' selector", htmx.display()));
    assert_eq!(
        theirs,
        ours,
        "{}'s request attributes and `OWN_REQUEST` (src/islands.rs)",
        htmx.display()
    );
    // The glue's `HX`, what it processes when added later: the request
    // attributes, plus a trigger, links (`a[href]`) and forms. It lacked
    // `hx-query` until 2026-12-05.
    let glue = read(&root.join("public/js/htmx-islands.js"));
    let mut hx = glue
        .split_once("const HX =")
        .and_then(|(_, rest)| rest.split_once(';'))
        .map(|(list, _)| bracketed(list))
        .unwrap_or_else(|| panic!("public/js/htmx-islands.js: no `HX` list"));
    hx.retain(|name| name != "hx-trigger" && name != "href");
    assert_eq!(
        hx, ours,
        "public/js/htmx-islands.js's `HX` and `OWN_REQUEST` (src/islands.rs)"
    );
}

/// A move in place is the region's: `hx-boost` and `hx-target` stand on the
/// region and the shell's head partials (views/layout.rs), `hx-push-url`
/// is the answer's header (render.rs); a page's own boost, target or push
/// would be a second way to move (as a sister project guards it,
/// 2026-12-09). The request's `hx-boosted` header is another name.
#[test]
fn every_move_in_place_is_the_regions() {
    for name in ["hx-boost", "hx-target", "hx-push-url"] {
        let found = outside_home_by(&["views/layout.rs", "render.rs"], |line| {
            names_attribute(line, name)
        });
        assert_none_outside(name, &found, "the region (`TO_REGION`, views/layout.rs)");
    }
}

/// Whether `line` holds `name` whole: no letter, digit or `-` after it.
fn names_attribute(line: &str, name: &str) -> bool {
    line.match_indices(name).any(|(at, _)| {
        !line[at + name.len()..].starts_with(|c: char| c.is_ascii_alphanumeric() || c == '-')
    })
}

/// The attribute reader's own test: `hx-boosted` is another name.
#[test]
fn an_attribute_is_told_from_a_longer_name() {
    assert!(names_attribute(
        r#"custom_attribute("hx-boost:inherited", x)"#,
        "hx-boost"
    ));
    assert!(names_attribute(r#"<div hx-boost="true">"#, "hx-boost"));
    assert!(!names_attribute(
        r#"["hx-boosted", "hx-history"]"#,
        "hx-boost"
    ));
    assert!(!names_attribute("hx-target-error", "hx-target"));
}

/// Structured data is the shell's one block (`PageMeta::structured`), its
/// text made by `json_ld`, never a page's own `<script>` (2026-11-30).
#[test]
fn every_structured_data_block_is_the_shells() {
    assert_one_home(
        "application/ld+json",
        &["views/layout.rs"],
        "`PageMeta::structured` and `json_ld` (views/layout.rs)",
    );
}

/// The page's address in the `<head>`, its canonical and `og:url`, has one
/// writer, `page_address`, which a move carries too (`moved_head`): an
/// islands app on this stack wrote them a second time in a script for its
/// moves before htmx's partials (2026-11-30). Nor does a script of ours
/// touch them, a comment aside: the site's, the app's in-page scripts and
/// its start page's, every folder of hand-written JS (as a sister project
/// reads them, 2026-12-09).
#[test]
fn every_page_address_in_the_head_is_the_page_address() {
    for pattern in [r#""og:url""#, r#""canonical""#] {
        assert_one_home(
            pattern,
            &["views/layout.rs"],
            "`page_address` (views/layout.rs)",
        );
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut scripts = Vec::new();
    for dir in ["public/js", "src-tauri/in-page", "src-tauri/offline"] {
        let mut read = Vec::new();
        texts(&root.join(dir), &mut read);
        read.retain(|(path, _)| path.extension().is_some_and(|ext| ext == "js"));
        assert!(!read.is_empty(), "{dir}: no script read");
        scripts.extend(read);
    }
    let mut found = Vec::new();
    for (path, text) in &scripts {
        for (at, line) in text.lines().enumerate() {
            let code = line.trim_start();
            let comment = code.starts_with("//") || code.starts_with('*') || code.starts_with("/*");
            if !comment && (line.contains("canonical") || line.contains("og:url")) {
                found.push(format!("{}:{}", path.display(), at + 1));
            }
        }
    }
    assert!(
        found.is_empty(),
        "a script of ours writes the head's address; `page_address` and htmx's partials do (views/layout.rs):\n{}",
        found.join("\n")
    );
}

/// Every skill folder has its row in docs/skills.md and every row its
/// folder, but a row marked "not copied", which has none: until 2026-12-08
/// the skills were listed nowhere.
#[test]
fn every_skill_has_its_row_in_the_skills_list() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut folders: Vec<String> = fs::read_dir(root.join(".claude/skills"))
        .expect(".claude/skills")
        .map(|entry| entry.expect("an entry").path())
        .filter(|path| path.join("SKILL.md").is_file())
        .filter_map(|path| path.file_name()?.to_str().map(str::to_owned))
        .collect();
    let list = fs::read_to_string(root.join("docs/skills.md")).expect("docs/skills.md");
    let mut rows: Vec<String> = list
        .lines()
        .filter(|line| !line.ends_with("| not copied |"))
        .filter_map(|line| line.strip_prefix("| `")?.split_once('`'))
        .map(|(name, _)| name.to_owned())
        .collect();
    folders.sort();
    rows.sort();
    assert_eq!(
        rows, folders,
        "docs/skills.md's rows and the folders in .claude/skills/ differ: add or drop the row"
    );
}

/// An address on this site is `absolute`'s: the mails and `security.txt`
/// trimmed `server.host` their own way until 2026-11-30. Loco's
/// `full_url()` adds the bind port, never the public one.
#[test]
fn every_absolute_address_is_absolutes() {
    for pattern in [
        "trim_end_matches('/')",
        "trim_end_matches(\"/\")",
        "full_url(",
    ] {
        assert_one_home(
            pattern,
            &["views/layout.rs"],
            "`absolute` (views/layout.rs)",
        );
    }
}

/// A page's heading and a page that only tells something: four pages wrote
/// the heading's classes, the line under it and the way home themselves
/// until 2026-10-21.
#[test]
fn every_heading_is_the_title_and_every_notice_the_notice() {
    for pattern in ["text-4xl", "Back to the home page"] {
        assert_one_home(
            pattern,
            &["views/layout.rs", "views/classes.rs"],
            "`TITLE` and `LEAD` (views/classes.rs), or `Notice` (views/layout.rs)",
        );
    }
    // Every other heading's size its constant too: a section's, a
    // dialog's (`/alignment` guards 38, 2026-12-14).
    for (pattern, home) in [
        ("text-2xl", "views/classes.rs"),
        ("text-xl", "views/parts.rs"),
    ] {
        assert_one_home(
            pattern,
            &[home],
            "`SECTION_TITLE` (views/classes.rs) or `DIALOG_TITLE` (views/parts.rs)",
        );
    }
}

/// One look a constant (views/classes.rs, `/alignment` guards 40, 41, 45,
/// 2026-12-14): a small grey note `NOTE`, a filled button `BUTTON`, a
/// link's look `LINK`. The island's note keeps its own: an island cannot
/// reach the views' constants, which the server half alone compiles. A
/// corner stays Tailwind's own `rounded-*`: the template keeps Tailwind's
/// default look, no shape roles (decisions.md, 2026-10-04).
#[test]
fn every_look_is_its_constant() {
    assert_one_home(
        "text-sm text-ink-muted",
        &["views/classes.rs", "islands.rs"],
        "`NOTE` (views/classes.rs)",
    );
    assert_one_home(
        "bg-primary text-on-primary",
        &["views/classes.rs"],
        "`BUTTON` (views/classes.rs)",
    );
    for pattern in ["underline", "hover:text-primary"] {
        assert_one_home(pattern, &["views/classes.rs"], "`LINK` (views/classes.rs)");
    }
}

/// Whether `line` gives an element an `autofocus` with no condition, bare
/// or a literal (`autofocus=true`, `autofocus=""`, a raw string): not a
/// Rust `let`, not a component's prop (its tag a capital's), which carries
/// its own condition.
fn bare_autofocus(line: &str) -> bool {
    let trimmed = line.trim();
    let alone = trimmed == "autofocus" || trimmed == "autofocus=true";
    alone
        || line.match_indices(" autofocus").any(|(at, word)| {
            let after = &line[at + word.len()..];
            let element = line[..at].rfind('<').is_none_or(|tag| {
                line[tag + 1..]
                    .chars()
                    .next()
                    .is_some_and(char::is_lowercase)
            });
            let bare = matches!(after.chars().next(), None | Some(' ' | '>' | '/'))
                && !after.trim_start().starts_with('=');
            let literal = after.strip_prefix('=').is_some_and(|value| {
                value.starts_with('"')
                    || value.starts_with("r#\"")
                    || value.starts_with('{') && value[1..].trim_start().starts_with("true")
                    || value.starts_with("true")
                        && !value[4..].starts_with(|c: char| c.is_alphanumeric() || c == '_')
            });
            element && (bare || literal)
        })
}

/// A view focuses a field as its page opens only on a condition
/// (`autofocus=refused`), never always: htmx focuses the first
/// `[autofocus]` a swap brings, and a bare one would take the focus from
/// the field a refused form opens with (a sister project's review of
/// 2026-11-14; `/alignment` guards 32, 2026-12-14). The code page's one
/// field alone is always focused: the page is there to take the code.
#[test]
fn every_autofocus_is_on_a_condition() {
    let found: Vec<String> = outside_home_by(&[], bare_autofocus)
        .into_iter()
        .filter(|line| !line.starts_with("src/views/login.rs:"))
        .collect();
    assert!(
        found.is_empty(),
        "an `autofocus` with no condition, which htmx would take over a page's own:\n{}",
        found.join("\n")
    );
    let code_page = outside_home_by(&[], bare_autofocus)
        .into_iter()
        .filter(|line| line.starts_with("src/views/login.rs:"))
        .count();
    assert_eq!(code_page, 1, "the code page's field alone always focused");
}

/// The autofocus check's own reading.
#[test]
fn the_autofocus_check_finds_a_bare_one() {
    assert!(bare_autofocus("<input id=name autofocus class=FIELD/>"));
    assert!(bare_autofocus("<input autofocus/>"));
    assert!(bare_autofocus("<input autofocus=true/>"));
    assert!(bare_autofocus("<input autofocus=\"\"/>"));
    assert!(bare_autofocus("<input autofocus={true}/>"));
    assert!(bare_autofocus("                autofocus"));
    assert!(!bare_autofocus("<input autofocus=name.focus/>"));
    assert!(!bare_autofocus("                autofocus=refused"));
    assert!(!bare_autofocus("<input autofocus=true_when_refused/>"));
    assert!(!bare_autofocus("<Field autofocus />"));
}

/// The lines in `text` where a `scrollIntoView(` call asks for the
/// centre, the call read to its closing `)` however many lines it takes,
/// its quotes plain or escaped.
fn centred_by_hand(text: &str) -> Vec<usize> {
    text.match_indices("scrollIntoView(")
        .filter(|(at, _)| {
            let call = &text[at + "scrollIntoView(".len()..];
            let call = &call[..call.find(')').unwrap_or(call.len())];
            call.split("block").skip(1).any(|rest| {
                rest.trim_start_matches([':', ' ', '\n', '\t', '\'', '"', '\\'])
                    .starts_with("center")
            })
        })
        .map(|(at, _)| text[..at].matches('\n').count() + 1)
        .collect()
}

/// The centring check's own reading.
#[test]
fn the_centring_check_reads_the_whole_call() {
    assert_eq!(centred_by_hand("el.scrollIntoView({block: 'center'})"), [1]);
    assert_eq!(
        centred_by_hand(r#"page.eval("el.scrollIntoView({ block: \"center\" })")"#),
        [1]
    );
    assert_eq!(
        centred_by_hand("x;\nel.scrollIntoView({\n  block: 'center',\n})"),
        [2]
    );
    assert!(centred_by_hand("el.scrollIntoView({ block: 'start' })").is_empty());
    assert!(centred_by_hand("toMiddle(a)").is_empty());
}

/// A browser test's element centred at once is `TO_MIDDLE`
/// (e2e/src/page.rs), never its own `scrollIntoView`: one centring for
/// every test (a sister project's, `/alignment` guards 37, 2026-12-14).
#[test]
fn every_browser_tests_centring_is_to_middle() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let home = root.join("e2e/src/page.rs");
    let found: Vec<String> = ["e2e/src", "e2e/tests"]
        .iter()
        .flat_map(|dir| sources(&root.join(dir)))
        .filter(|path| *path != home)
        .flat_map(|path| {
            let text =
                fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            centred_by_hand(&text)
                .into_iter()
                .map(|line| format!("{}:{line}", path.display()))
                .collect::<Vec<_>>()
        })
        .collect();
    assert!(
        found.is_empty(),
        "an element centred by its own scrollIntoView; build it from `TO_MIDDLE` (e2e/src/page.rs):\n{}",
        found.join("\n")
    );
}

/// A form while it is sent is `aria-busy`, its button's look the `busy:`
/// variant, never `disabled`, which drops the button's name and value from
/// the post. An islands app's plain forms went `disabled` beside the busy
/// ones until 2026-10-21.
#[test]
fn every_form_is_sent_in_the_one_sending_state() {
    assert_one_home(
        "x-bind:disabled=\"sending\"",
        &[],
        "the form's `aria-busy` and the `busy:` variant, `BusyForm` (views/layout.rs)",
    );
    // A shrinking picture's hold marks its form for the same `busy:` look,
    // its buttons `aria-disabled`, never `disabled` (2026-12-11).
    assert_one_home(
        "set_disabled(",
        &[],
        "the form's `busy:` look; a shrink's hold sets `aria-disabled` (islands/shrink.rs)",
    );
}

/// Every form is sent through `BusyForm`, and every refusal said by
/// `RefusedForm` (views/layout.rs): the sending state was written out in
/// ten forms and the refusal's line in five, the account page's own pair
/// private beside them, until 2026-11-04.
#[test]
fn every_form_is_sent_and_refused_through_the_one_component() {
    assert_one_home(
        "sending = true",
        &["views/layout.rs"],
        "`BusyForm` (views/layout.rs)",
    );
    assert_one_home(
        "role=\"alert\"",
        &["views/layout.rs"],
        "`RefusedForm` (views/layout.rs)",
    );
}

/// A panel closes on a tap outside at the tap's end, never at its start,
/// which also begins every scroll on a touch screen: an islands app's menu
/// closed at `pointerdown`, its search at `pointerup`, until 2026-10-21.
/// Never by Alpine's `.outside` in any form, which skips an element with
/// no size (an islands app's phone menu never closed so, 2026-10-22).
#[test]
fn every_tap_outside_closes_at_its_end() {
    assert_one_home(
        ".outside",
        &[],
        "a close at `pointerup` on the window, `$el.contains($event.target)` tested (docs/development.md, Gotchas)",
    );
}

/// A gap at a side, the top or the foot reads the inset variables
/// (`--safe-area-left/right/top/bottom`, style/tailwind.css), never the screen's
/// inset itself: the helper's mark changes the variables alone, so a part
/// reading `env()` would keep the inset on both sides of a turned phone, or
/// twice in Chrome on an iPhone, and snap where the variables glide.
#[test]
fn every_side_gap_reads_the_inset_variables() {
    assert_one_home(
        "safe-area-inset",
        &[],
        "`var(--safe-area-left)`, `var(--safe-area-right)`, `var(--safe-area-top)` and `var(--safe-area-bottom)`, as `COLUMN` and the header (views/layout.rs)",
    );
}

/// A refused form says so in one way: "Error: " first in the title
/// (`PageMeta::refused`), the field red from its own `aria-invalid`
/// (`FIELD`), its line `PROBLEM`, the field marked and cleared by
/// `refused_field` inside a `RefusedForm`. An islands app drew a refused
/// field per form until `aria-invalid` became its one look; the starter
/// marked one three ways until 2026-12-19.
#[test]
fn every_refused_form_says_so_one_way() {
    for pattern in ["\"Error: ", "aria-invalid:", "aria-invalid=", "{ invalid"] {
        assert_one_home(
            pattern,
            &["views/layout.rs", "views/classes.rs"],
            "`PageMeta::refused`, `refused_field` and `RefusedForm` (views/layout.rs), `FIELD` and `PROBLEM` (views/classes.rs)",
        );
    }
}

/// A grid's column is `minmax(0, 1fr)`, Tailwind's own `grid-cols-N`,
/// never a plain `1fr`: its least width is its content's, and Chrome on an
/// iPhone kept a turned phone's columns that wide, off the screen (an
/// islands app, moonglade-athenaeum #75, 2026-10-28). Read in `src/`,
/// where every class is.
#[test]
fn every_grid_column_can_shrink() {
    let found: Vec<String> = files()
        .into_iter()
        .flat_map(|(relative, text)| {
            code_lines(&text)
                .filter(|(_, line)| {
                    line.replace("minmax(0,1fr)", "")
                        .replace("minmax(0,_1fr)", "")
                        .replace("minmax(0, 1fr)", "")
                        .contains("1fr")
                })
                .map(|(number, line)| format!("src/{relative}:{number}: {}", line.trim()))
                .collect::<Vec<_>>()
        })
        .collect();
    assert!(
        found.is_empty(),
        "a plain `1fr` column; use `grid-cols-N` or `minmax(0,1fr)` (docs/development.md, Gotchas):\n{}",
        found.join("\n")
    );
}

/// Every form names its `hx-sync`, as `BusyForm` does (`this:drop`). The
/// shell's region sends every form through htmx, and htmx 4's default
/// queues a second submit, which Enter in a field sends whatever the button
/// shows: a second post, with a reset token the first one used up. A
/// search as you type names `replace` instead. Every other element htmx
/// sends with too (`hx-get`, `hx-post`…), and none set by `.attr(…)`,
/// outside its tag, where this reading would miss it (a sister project's,
/// `/alignment` guards 52, 2026-12-14).
#[test]
fn every_form_names_its_hx_sync() {
    const SENDERS: [&str; 5] = ["hx-get=", "hx-post=", "hx-put=", "hx-patch=", "hx-delete="];
    let mut forms = 0;
    for (relative, text) in files() {
        let code: Vec<&str> = code_lines(&text).map(|(_, line)| line).collect();
        let code = code.join("\n");
        let senders = SENDERS.iter().flat_map(|sender| {
            code.match_indices(sender)
                .filter_map(|(at, _)| code[..at].rfind('<'))
        });
        for at in code.match_indices("<form").map(|(at, _)| at).chain(senders) {
            let tag = &code[at..code[at..].find('>').map_or(code.len(), |end| at + end)];
            assert!(
                tag.contains("hx-sync="),
                "src/{relative}: a <form> or an htmx sender without hx-sync:\n{tag}"
            );
            forms += 1;
        }
        for sender in SENDERS {
            let name = sender.trim_end_matches('=');
            assert!(
                !code.contains(&format!(".attr(\"{name}\"")),
                "src/{relative}: `{name}` set with .attr(…): write it in its tag, beside its hx-sync"
            );
        }
    }
    assert!(forms > 0, "no <form> found: has BusyForm moved?");
}

/// Every post is `BusyForm`'s: its `hx-sync`, its sending state and its
/// failure said; never a plain `<form method="post">` beside it (a sister
/// project's, `/alignment` guards 51, 2026-12-14). The parts page's dialog
/// held one until then, with nothing to send.
#[test]
fn every_post_is_the_busy_form() {
    assert_one_home(
        "method=\"post\"",
        &["views/layout.rs"],
        "`BusyForm` (views/layout.rs)",
    );
}

/// The one file field, the account's picture: a second would need the
/// upload's limits, its shrinking island and its time limit again (a
/// sister project's, `/alignment` guards 67, 2026-12-14).
#[test]
fn the_file_field_is_the_pictures() {
    assert_one_home(
        "type=\"file\"",
        &["views/account.rs"],
        "the account's picture field (views/account.rs), its limits in src/uploads.rs",
    );
}

/// A field's length limit is its constant, beside the rule that checks it:
/// a number in a `maxlength` or a `minlength` fails, as the code field's
/// `"6"` did beside the codes' `DIGITS` until 2026-12-14 (a sister
/// project's, `/alignment` guards 63). The `#[validate]` limits are
/// `NAME_MIN`, `NAME_MAX` already.
#[test]
fn every_field_limit_is_its_constant() {
    let mut found = Vec::new();
    for digit in '0'..='9' {
        for attribute in ["maxlength=", "minlength="] {
            for value in [
                format!("\"{digit}"),
                format!("{digit}"),
                format!("{{{digit}"),
                format!("{{ {digit}"),
                format!("{{\"{digit}"),
            ] {
                found.extend(outside_home(&format!("{attribute}{value}"), &[]));
            }
        }
    }
    found.extend(outside_home_by(&[], |line| {
        let tight: String = line.split_whitespace().collect();
        tight.contains("length(")
            && ["min=", "max="].into_iter().any(|key| {
                tight.match_indices(key).any(|(at, _)| {
                    tight[at + key.len()..].starts_with(|c: char| c.is_ascii_digit())
                })
            })
    }));
    found.extend(outside_home_by(&[], |line| {
        let tight: String = line.split_whitespace().collect();
        (tight.starts_with("min=") || tight.starts_with("max="))
            && tight[4..].starts_with(|c: char| c.is_ascii_digit())
    }));
    assert!(
        found.is_empty(),
        "a field's limit written by hand; read its constant (`PASSWORD_MAX`, `NAME_MAX`, `DIGITS`):\n{}",
        found.join("\n")
    );
}

/// Whether a request asks for a page is read in one place: the not-found
/// page and the error pages each read `Accept` themselves until the review
/// of 2026-10-30.
#[test]
fn every_page_or_plain_answer_reads_accept_one_way() {
    assert_one_home(
        ".contains(\"text/html\")",
        &["render.rs"],
        "`accepts_html` (src/render.rs)",
    );
}

/// A cookie is written in one shape, `HttpOnly`, `SameSite=Lax`, `Secure`
/// and `__Host-` over HTTPS: an islands app on this stack had five readers
/// of its cookies until its review of 2026-10-23.
#[test]
fn every_cookie_is_written_and_read_one_way() {
    for pattern in ["SET_COOKIE", "\"set-cookie\"", "CookieJar"] {
        assert_one_home(
            pattern,
            &["cookies.rs"],
            "`set_cookie`, `store` and `value` (src/cookies.rs)",
        );
    }
}

/// A secret for a browser comes from one generator and is kept as one
/// digest. The magic link's line is Loco's starter code, which stays.
#[test]
fn every_secret_is_made_and_digested_one_way() {
    assert_one_home(
        "random_string(",
        &["secret.rs", "models/users.rs"],
        "`fresh` (src/secret.rs)",
    );
    // An upload's file named by its contents' hash is another job, a
    // name, not a secret (src/uploads.rs, `name_of`).
    assert_one_home(
        "Sha256",
        &["secret.rs", "uploads.rs"],
        "`digest` (src/secret.rs)",
    );
}

/// Every transaction begins in one place, `BEGIN IMMEDIATE`, whatever
/// reaches the pool: `sql::pool(ctx).begin()` slipped past a guard that
/// read `pool.begin` alone (as an islands app on this stack, 2026-12-09).
#[test]
fn every_sqlx_transaction_begins_one_way() {
    for pattern in [".begin(", ".begin_with("] {
        assert_one_home(pattern, &["sql.rs"], "`write` (src/sql.rs)");
    }
}

/// A write that hands rows back (`RETURNING`) runs in `sql::write`'s
/// transaction, its commit's error the caller's: on the pool, sqlx stops at
/// the first row and drops the statement, which commits and throws a failed
/// commit's error away, the row handed back while SQLite rolled it back
/// (sqlx #4563, open; as an islands app on this stack, 2026-12-09).
#[test]
fn a_write_that_hands_rows_back_runs_in_a_transaction() {
    let files = files();
    assert!(
        files.iter().any(|(_, text)| text.contains("RETURNING")),
        "no RETURNING under src/: the check reads nothing"
    );
    let mut found = Vec::new();
    for (relative, text) in files {
        let lines: Vec<&str> = text.lines().collect();
        for (at, line) in lines.iter().enumerate() {
            if !line.contains("RETURNING") || line.trim_start().starts_with("//") {
                continue;
            }
            let fetch = lines[at..]
                .iter()
                .take(40)
                .find(|later| later.contains(".fetch_") || later.contains(".execute("));
            if !fetch.is_some_and(|fetch| fetch.contains("tx)")) {
                found.push(format!(
                    "src/{relative}:{}: {}",
                    at + 1,
                    fetch.map_or("no fetch within 40 lines", |fetch| fetch.trim())
                ));
            }
        }
    }
    assert!(
        found.is_empty(),
        "a RETURNING write outside a transaction; open one with `sql::write` and fetch on `&mut *tx`:\n{}",
        found.join("\n")
    );
}

/// Whether another site's page sent a post is decided in one place, the
/// layer `CrossSite`, tower-http's `CsrfLayer` on every route (the
/// maintainer's call, 2026-12-01; an extractor each handler took until
/// then, and a check in a handler's body until 2026-11-17): no code of
/// ours reads the headers it decides by, so no second check grows beside
/// it. Its place in the stack: tests/requests/stack.rs; every post
/// refused: tests/requests/canaries.rs. The header in any case, as its
/// name is read: `Sec-Fetch-Site` slipped past a case-sensitive guard in
/// an islands app on this stack.
#[test]
fn every_cross_site_check_is_the_layer() {
    assert_one_home(
        "CsrfLayer",
        &["middleware/cross_site.rs"],
        "`CrossSite` (src/middleware/cross_site.rs)",
    );
    assert_one_home_any_case(
        "sec-fetch-site",
        &[],
        "`CrossSite` (src/middleware/cross_site.rs), which decides it",
    );
}

/// A dialog opens and closes by its button's command, written one way
/// (`opens`, `closes`, views/parts.rs) and taken over in every browser by
/// `Navigation` (islands/dialogs.rs): an islands app on this stack had its
/// openers write their attribute themselves until its dialogs went modal.
#[test]
fn every_dialog_opens_by_the_one_command() {
    assert_one_home(
        "commandfor",
        &["views/parts.rs", "islands/dialogs.rs"],
        "`opens` and `closes` (src/views/parts.rs)",
    );
}

/// No page of the site's own opens a new tab: a second window in the desktop
/// app (src-tauri's `new_window` denies it) and nothing at all in the
/// phones' apps. Adding from where one stands is a `Dialog` over the form
/// (views/parts.rs). The template links to no other site; the first app
/// that does gives those links one home with their `rel` and names it here
/// (an islands app on this stack, 2026-11-04).
#[test]
fn no_page_opens_a_new_tab() {
    assert_one_home(
        "_blank",
        &[],
        "`Dialog` (src/views/parts.rs) for a step beside the form",
    );
}

/// CPU work off the async threads goes through a capped helper, its permit
/// moved into the blocking task: the avatar's handler called
/// `spawn_blocking` itself, uncapped, until 2026-11-17.
#[test]
fn every_blocking_work_is_capped_one_way() {
    assert_one_home(
        "spawn_blocking",
        &["hashing.rs", "uploads.rs"],
        "`hashing::run` or `uploads::make_avatar`",
    );
}

/// Where a task may be spawned bare, each with its reason; everywhere else
/// `after::spawn`, which a stop waits for. Tests aside: a file's lines
/// from its `#[cfg(test)]` on are not read.
const SPAWNS: [&str; 4] = [
    // The home: the tracker's own spawn.
    "after.rs",
    // The nightly restart's loop, living with the process.
    "maintenance.rs",
    // The rate limits' sweep, living with the process.
    "middleware/rate_limit.rs",
    // The boot's SMTP login, nothing to finish at a stop.
    "deploy_checks.rs",
];

/// Work after the answer goes through `after::spawn`, waited for at a stop:
/// a mail and an avatar's save were cut off with the process until
/// 2026-12-08. A tracker's or a handle's `.spawn(` has the tracker's one
/// home.
#[test]
fn work_after_the_answer_is_waited_for_at_a_stop() {
    let bare = ["tokio::spawn(", "task::spawn(", "use tokio::spawn"];
    let mut found = Vec::new();
    for (relative, text) in files() {
        let before_tests = text.lines().take_while(|line| {
            let line = line.trim();
            line != "#[cfg(test)]" && !line.starts_with("#[cfg(all(test,")
        });
        for (index, line) in before_tests.enumerate() {
            let code = line.trim_start();
            if code.starts_with("//") {
                continue;
            }
            let spawned = bare.iter().any(|pattern| code.contains(pattern))
                && !SPAWNS.contains(&relative.as_str());
            let tracked = code.contains(".spawn(") && relative != "after.rs";
            if spawned || tracked {
                found.push(format!("src/{relative}:{}: {code}", index + 1));
            }
        }
    }
    assert!(
        found.is_empty(),
        "a task spawned outside `after::spawn` (src/after.rs), which a stop waits for; or add the file to `SPAWNS` with its reason (docs/one-job.md):\n{}",
        found.join("\n")
    );
}

/// An avatar's file is written and taken away, and an account deleted with
/// it, only in the one controller that runs them in the uploads' turn: two
/// saves took each other's file until 2026-11-17. It pins the file, not
/// the turn: a call there outside `in_turn` passes.
#[test]
fn every_avatar_file_change_is_in_the_turn() {
    for pattern in [
        "uploads::keep(",
        "uploads::forget(",
        "avatars::set(",
        "users::Entity::delete_by_id(",
    ] {
        assert_one_home(
            pattern,
            &["controllers/account.rs"],
            "`uploads::in_turn` (src/uploads.rs)",
        );
    }
}

/// A page's name, its title and its heading (and a link to it), from
/// `pages`: six pages wrote it twice and one named itself two ways until
/// 2026-11-17. "Sign in" and "Sign up" are a button's words too, so they
/// are not looked for.
#[test]
fn every_pages_name_is_its_constant() {
    for name in [
        pages::SIGN_IN_CODE,
        pages::RESEND_WELCOME,
        pages::ACCOUNT_DELETED,
        pages::CHECK_YOUR_MAIL,
        pages::PASSWORD_CHANGED,
        pages::RESET_LINK_EXPIRED,
        pages::EMAIL_VERIFIED,
        pages::VERIFY_LINK_GONE,
        pages::NOT_FOUND_SAYS,
        pages::FORGOT_PASSWORD,
        pages::VERIFY_EMAIL,
        pages::ACCOUNT,
        pages::NOT_FOUND,
        pages::TOO_MANY_REQUESTS,
        pages::PARTS,
    ] {
        assert_one_home(
            &format!("\"{name}\""),
            &["views/pages.rs"],
            "`pages` (src/views/pages.rs)",
        );
    }
    // The password-changed mail's link says the words too, to `/forgot`,
    // not this page.
    assert_one_home(
        &format!("\"{}\"", pages::NEW_PASSWORD),
        &["views/pages.rs", "views/mail.rs"],
        "`pages` (src/views/pages.rs)",
    );
    // A page's title is a `pages` constant: four pages named themselves
    // one way in the tab and another in the heading until 2026-12-05. The
    // shell's own test names a title of its own.
    assert_one_home(
        "title: \"",
        &["views/pages.rs", "views/layout.rs"],
        "`pages` (src/views/pages.rs)",
    );
    // A heading is a `pages` constant too, the title its page's
    // `PageMeta::named` gives: seven outcome pages typed theirs, titled by
    // their form, until 2026-12-19.
    assert_one_home(
        "heading=\"",
        &["views/pages.rs"],
        "`pages` (src/views/pages.rs)",
    );
}

/// The template is public and code is copied into it from other apps on
/// this stack, so no tracked file, comments included, names the
/// maintainer: they are "the maintainer" (the maintainer's call,
/// 2026-11-10). The name is kept in halves so this file doesn't hold it.
#[test]
fn no_tracked_file_names_the_maintainer() {
    let name = ["dav", "or"].concat();
    let found = tracked_lines("", |line| line.to_lowercase().contains(&name));
    assert!(found.is_empty(), "the maintainer named: {found:?}");
}

/// The template is public and copied into every new project, so no tracked
/// file names another project, a client or a machine: a sibling app is "an
/// islands app on this stack", a machine its role, its name and address in
/// the git-ignored `CLAUDE.local.md` (the maintainer's call, 2026-11-19).
/// The skills' lists under `.claude/` hold no address either; the deploy
/// docs' example addresses are the documentation ranges. No path on the
/// maintainer's disk either: the private plans' folder, or a home folder
/// but the docs' `/Users/<you>`. The names are kept in halves so this file
/// doesn't hold them.
#[test]
fn no_tracked_file_names_another_project_or_a_machine() {
    let words: Vec<String> = [["e", "cs"], ["l", "js"], ["ecq", "ta"], ["w", "dc"]]
        .iter()
        .map(|halves| halves.concat())
        .collect();
    // A machine by its short name after "the" or "ssh", never `grep -m1`.
    let parts: Vec<String> = [
        ["pharm", "ac"],
        ["ljek", "arn"],
        ["summa", "-con"],
        ["the m", "1"],
        ["the m", "5"],
        ["ssh m", "1"],
        ["~/developer/", "plans"],
    ]
    .iter()
    .map(|halves| halves.concat())
    .collect();
    let home = ["/us", "ers/"].concat();
    let named = |line: &str| {
        let line = line.to_lowercase();
        line.split(|c: char| !c.is_ascii_alphanumeric())
            .any(|word| words.iter().any(|named| named == word))
            || parts.iter().any(|part| line.contains(part))
            || line
                .match_indices(home.as_str())
                .any(|(at, _)| !line[at + home.len()..].starts_with('<'))
    };
    let mut found = tracked_lines("", named);
    found.extend(tracked_lines(".claude/", holds_an_address));
    assert!(
        found.is_empty(),
        "another project, a client, a machine or an address named: {found:?}"
    );
}

/// An IPv4 address other than the loopback's: four numbers joined by dots.
fn holds_an_address(line: &str) -> bool {
    line.split(|c: char| !(c.is_ascii_digit() || c == '.'))
        .any(|word| {
            let numbers: Vec<&str> = word.split('.').collect();
            numbers.len() == 4
                && numbers
                    .iter()
                    .all(|n| !n.is_empty() && n.len() <= 3 && n.parse::<u8>().is_ok())
                && !word.starts_with("127.")
                && word != "0.0.0.0"
        })
}

/// Every tracked file's path, from the repo's root.
fn tracked_files() -> Vec<String> {
    let listed = std::process::Command::new("git")
        .args(["ls-files", "-z"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("git ls-files");
    assert!(listed.status.success(), "git ls-files failed");
    let files: Vec<String> = String::from_utf8_lossy(&listed.stdout)
        .split('\0')
        .filter(|file| !file.is_empty())
        .map(str::to_owned)
        .collect();
    assert!(files.len() > 10, "too few files listed: {}", files.len());
    files
}

/// Every line, as `file:line`, of the tracked text files under `under`
/// (`""` for all) that `holds`. A binary file has no text to read.
fn tracked_lines(under: &str, holds: impl Fn(&str) -> bool) -> Vec<String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let files: Vec<String> = tracked_files()
        .into_iter()
        .filter(|file| file.starts_with(under))
        .collect();
    let mut found = Vec::new();
    for file in &files {
        let Ok(text) = fs::read_to_string(root.join(file)) else {
            continue;
        };
        for (at, line) in text.lines().enumerate() {
            if holds(line) {
                found.push(format!("{file}:{}", at + 1));
            }
        }
    }
    found
}

/// A script's command given its seconds is shared CI's `in-time`
/// (`ci/shared/src/words.rs`); the device scripts had none, and a
/// Simulator that never booted hung them (2026-12-11). No shell function
/// of its own.
#[test]
fn a_scripts_time_limit_has_one_home() {
    let found = tracked_lines("", |line| line.trim_start().starts_with("in_time() {"));
    assert_none_outside(
        "in_time() {",
        &found,
        "shared CI's `in-time` (`ci/shared/src/words.rs`)",
    );
}

/// No hand-written script is tracked: the project's tools are
/// `cargo xtask` words (shared CI's, `xtask/src/main.rs`'s own). Gradle's
/// wrapper, generated, is the one kept; the docs' recipes run on a server
/// or installing a tool stay shell (`docs/decisions.md`).
#[test]
fn no_script_is_tracked() {
    const GENERATED: [&str; 2] = [
        "src-tauri/gen/android/gradlew",
        "src-tauri/gen/android/gradlew.bat",
    ];
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let files = tracked_files();
    let packages: Vec<&str> = files
        .iter()
        .filter_map(|file| file.strip_suffix("Package.swift"))
        .collect();
    let found: Vec<&String> = files
        .iter()
        .filter(|file| !GENERATED.contains(&file.as_str()))
        .filter(|file| {
            let head = fs::read(root.join(file)).unwrap_or_default();
            is_a_script(file, &head, &packages)
        })
        .collect();
    assert!(
        found.is_empty(),
        "a script tracked; its job is a `cargo xtask` word: {found:?}"
    );
}

/// A script: by its extension, a `#!` on its first line, or a Swift file
/// outside every Swift package (`swift file.swift` runs it).
fn is_a_script(file: &str, head: &[u8], packages: &[&str]) -> bool {
    const SCRIPTS: [&str; 10] = [
        "sh", "bash", "zsh", "fish", "py", "rb", "pl", "ps1", "bat", "cmd",
    ];
    let extension = Path::new(file)
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or("");
    SCRIPTS.contains(&extension)
        || (head.starts_with(b"#!") && !head.starts_with(b"#!["))
        || (extension == "swift" && !packages.iter().any(|package| file.starts_with(package)))
}

/// The script check: found by its name, its first line or its place; a
/// plugin's Swift and a crate's `#![...]` left alone.
#[test]
fn a_script_is_found_by_its_name_its_first_line_or_its_place() {
    let cases: [(&str, &[u8], bool); 5] = [
        ("ci/check.sh", b"set -e", true),
        ("tools/run", b"#!/usr/bin/env bash\n", true),
        ("src-tauri/opaque.swift", b"import AppKit", true),
        ("plugin/ios/Sources/Plugin.swift", b"import Tauri", false),
        ("src/main.rs", b"#![forbid(unsafe_code)]", false),
    ];
    for (file, head, script) in cases {
        assert_eq!(is_a_script(file, head, &["plugin/ios/"]), script, "{file}");
    }
}

/// The address check: a box's address found, the loopback and a version
/// number left alone.
#[test]
fn an_address_is_found_and_a_version_is_not() {
    assert!(holds_an_address("ssh root@203.0.113.7 \"ls\""));
    assert!(!holds_an_address("http://127.0.0.1:5150"));
    assert!(!holds_an_address("sqlx 0.9.1 and tauri 2.12.7"));
    assert!(!holds_an_address("listen on 0.0.0.0"));
}

/// The check itself: a code line holding the pattern is found, a comment
/// is not, and the home is left out.
#[test]
fn the_check_finds_code_and_leaves_comments_and_the_home() {
    let text = "// a comment naming `x`\nlet x = 1;\n  /// a doc naming `x`";
    let found: Vec<(usize, &str)> = code_lines(text)
        .filter(|(_, line)| line.contains('x'))
        .collect();
    assert_eq!(found, vec![(2, "let x = 1;")]);
    assert!(
        !outside_home("pub const TITLE", &[]).is_empty(),
        "the constant's own line not found"
    );
    assert!(
        !outside_home_any_case("PUB CONST TITLE", &[]).is_empty(),
        "the constant's own line not found in any case"
    );
    assert!(
        outside_home("pub const TITLE", &["views/classes.rs"]).is_empty(),
        "its home not left out"
    );
}

/// The Rust the long files' guard reads: the server's, the migrations',
/// the app's own and the browser tests' harness; every plugin crate of the
/// app's (`src-tauri/<plugin>/src`) is found by itself (a sister project's,
/// `/alignment` guards 14, 2026-12-14).
const RUST_ROOTS: [&str; 4] = ["src", "migration/src", "src-tauri/src", "e2e/src"];

/// [`RUST_ROOTS`] and every plugin crate's `src` under `src-tauri/`.
fn rust_roots(root: &Path) -> Vec<String> {
    let mut plugins: Vec<String> = fs::read_dir(root.join("src-tauri"))
        .unwrap_or_else(|e| panic!("src-tauri: {e}"))
        .filter_map(Result::ok)
        .filter(|entry| {
            entry.path().join("Cargo.toml").is_file() && entry.path().join("src").is_dir()
        })
        .map(|entry| format!("src-tauri/{}/src", entry.file_name().to_string_lossy()))
        .collect();
    plugins.sort();
    assert!(
        !plugins.is_empty(),
        "no plugin crate under src-tauri/: has app-mark moved?"
    );
    RUST_ROOTS
        .iter()
        .map(|top| (*top).to_owned())
        .chain(plugins)
        .collect()
}

/// How many lines a file may hold before its tests.
const LINES_BEFORE_TESTS: usize = 800;

/// The files past [`LINES_BEFORE_TESTS`] that are one job, or data, with
/// the reason, as `root/path`.
const LONG_ON_PURPOSE: [(&str, &str); 0] = [];

/// One file, one job: a source file grown past [`LINES_BEFORE_TESTS`]
/// before its tests (`#[cfg(test)]`, or the server's alone,
/// `#[cfg(all(test, not(target_arch = "wasm32")))]` in `src/islands.rs`)
/// fails, to ask whether it holds two jobs, a
/// module of its own letting one's insides go private and the compiler
/// keeping the job to its one way. It forces no split: a file that is one
/// job, or data, goes on [`LONG_ON_PURPOSE`] with its reason (an islands
/// app on this stack, 2026-11-27).
#[test]
fn every_long_file_has_answered_whether_it_holds_two_jobs() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let excused: Vec<&str> = LONG_ON_PURPOSE.iter().map(|(file, _)| *file).collect();
    let mut long = Vec::new();
    for top in rust_roots(root) {
        let files = sources(&root.join(&top));
        assert!(!files.is_empty(), "no Rust read under {top}");
        for path in files {
            let shown = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            let text =
                fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            let lines = text
                .lines()
                .take_while(|line| {
                    let line = line.trim();
                    line != "#[cfg(test)]" && !line.starts_with("#[cfg(all(test,")
                })
                .count();
            if lines > LINES_BEFORE_TESTS && !excused.contains(&shown.as_str()) {
                long.push(format!("{shown}: {lines} lines before its tests"));
            }
        }
    }
    assert!(
        long.is_empty(),
        "past {LINES_BEFORE_TESTS} lines: does the file hold two jobs? What would be private behind a module of its own? Split it there, or put it on `LONG_ON_PURPOSE` with its reason (docs/one-job.md, \"One file, one job\"):\n{}",
        long.join("\n")
    );
}

/// The folders and files the epics' ids are looked for in: the repo's own
/// text, its build output and the epics' own list left out.
const ID_ROOTS: [&str; 18] = [
    "security",
    "src",
    "tests",
    "migration",
    "e2e/src",
    "e2e/tests",
    "xtask/src",
    "e2e/.config",
    "src-tauri",
    "docs",
    "config",
    "public/js",
    "style",
    ".claude",
    "CLAUDE.md",
    "AGENTS.md",
    "README.md",
    "SECURITY.md",
];

/// What under [`ID_ROOTS`] is never read: build output, the generated
/// schemas, Swift's and Gradle's caches, the config copy Tauri's Android
/// build writes, the ids' one home, docs/epics.md, and this file, whose
/// tests show ids to tell them apart.
const ID_SKIPPED: [&str; 10] = [
    "target",
    "/build",
    "/.build",
    "/.tauri",
    "gen/schemas",
    "/.gradle",
    "permissions/autogenerated",
    "src/main/assets/tauri.conf.json",
    "docs/epics.md",
    "tests/one_job.rs",
];

/// Every file under `path`, its text where it is text.
fn texts(path: &Path, found: &mut Vec<(PathBuf, String)>) {
    let shown = path.to_string_lossy().replace('\\', "/");
    if ID_SKIPPED.iter().any(|skipped| shown.contains(skipped)) {
        return;
    }
    if path.is_dir() {
        let mut entries: Vec<PathBuf> = fs::read_dir(path)
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .collect();
        entries.sort();
        for entry in entries {
            texts(&entry, found);
        }
    } else if let Ok(text) = fs::read_to_string(path) {
        found.push((path.to_path_buf(), text));
    }
}

/// Whether `line` names an epic, a task or a sub-task by its id, `E1`,
/// `E1t6` or `E1t6s2`: a capital E at a word's start, a number from 1, and
/// maybe `t` and a number, then maybe `s` and a number, ending the word. A
/// signing key's fingerprint (`…:E9:85…`) and rustc's error codes
/// (`E0277`) are not ids.
fn names_an_epic(line: &str) -> bool {
    let bytes = line.as_bytes();
    let word = |at: usize| {
        bytes
            .get(at)
            .is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_')
    };
    let digits = |mut at: usize| {
        while bytes.get(at).is_some_and(u8::is_ascii_digit) {
            at += 1;
        }
        at
    };
    (0..bytes.len()).any(|start| {
        if bytes[start] != b'E' || (start > 0 && (word(start - 1) || bytes[start - 1] == b':')) {
            return false;
        }
        if !bytes
            .get(start + 1)
            .is_some_and(|b| (b'1'..=b'9').contains(b))
        {
            return false;
        }
        let mut end = digits(start + 1);
        if bytes.get(end) == Some(&b't') && bytes.get(end + 1).is_some_and(u8::is_ascii_digit) {
            end = digits(end + 1);
            if bytes.get(end) == Some(&b's') && bytes.get(end + 1).is_some_and(u8::is_ascii_digit) {
                end = digits(end + 1);
            }
        }
        !word(end) && bytes.get(end) != Some(&b':')
    })
}

/// The epics' and their tasks' ids live in docs/epics.md alone: the list
/// is renumbered as the work moves, and an id written anywhere else comes
/// to name another task, or none (an islands app on this stack,
/// 2026-11-07). A comment or doc names the work in words.
#[test]
fn the_epics_ids_are_written_in_the_epics_alone() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    for top in ID_ROOTS {
        texts(&root.join(top), &mut files);
    }
    assert!(files.len() > 100, "the repo's files read: {}", files.len());
    let found: Vec<String> = files
        .iter()
        .flat_map(|(path, text)| {
            let shown = path
                .strip_prefix(root)
                .unwrap_or(path)
                .display()
                .to_string();
            text.lines()
                .enumerate()
                .filter(|(_, line)| names_an_epic(line))
                .map(move |(number, line)| format!("{shown}:{}: {}", number + 1, line.trim()))
                .collect::<Vec<_>>()
        })
        .collect();
    assert!(
        found.is_empty(),
        "an epic's or a task's id outside docs/epics.md; name the work in words:\n{}",
        found.join("\n")
    );
}

#[test]
fn an_epics_id_is_told_from_a_fingerprint_and_an_error_code() {
    for id in [
        "(E1t6)",
        "E9, upstream",
        "the E8 rows",
        "E12t3.",
        "E11t2s4's fix",
    ] {
        assert!(names_an_epic(id), "{id}");
    }
    for other in [
        "94:19:C0:75:67:E9:85:C1",
        "matches (E0277)",
        "E2E_PORT",
        "PRICE10",
        "THE",
    ] {
        assert!(!names_an_epic(other), "{other}");
    }
}

/// Each lane of the settings' table (xtask/src/main.rs) runs with a nextest
/// profile of its own (shared CI's lanes, `--profile` the lane's name), so the lanes side by side
/// each write their own report: a lane the runner's config doesn't know
/// stops at its start, and a profile no lane has is a lane gone.
#[test]
fn every_browser_lane_has_its_own_profile() {
    use std::collections::BTreeSet;
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let read =
        |path: &str| fs::read_to_string(root.join(path)).unwrap_or_else(|e| panic!("{path}: {e}"));
    let settings = read("xtask/src/main.rs");
    let table = settings
        .split_once("table: &[")
        .and_then(|(_, rest)| rest.split_once("],"))
        .expect("xtask/src/main.rs: the lanes' table")
        .0;
    let lanes: BTreeSet<String> = table
        .lines()
        .filter_map(|line| line.trim().strip_prefix("(\"")?.split_once('"'))
        .map(|(lane, _)| lane.to_owned())
        .collect();
    assert!(
        lanes.contains("chrome"),
        "xtask/src/main.rs: no lane found in the table"
    );
    let profiles: BTreeSet<String> = read("e2e/.config/nextest.toml")
        .lines()
        .filter_map(|line| line.trim().strip_prefix("[profile.")?.strip_suffix(']'))
        .filter(|name| *name != "default" && !name.contains('.'))
        .map(str::to_owned)
        .collect();
    assert_eq!(
        lanes, profiles,
        "xtask/src/main.rs's lanes and e2e/.config/nextest.toml's profiles"
    );
}

/// Bold text in the phone's settings (`data-bold-text`, the app's word,
/// `BOLD_TEXT_AGENT`) steps every weight the views use one up, the bold one
/// staying, and no view draws a weight outside them, which would escape it.
/// The mails are no page. As an islands app on this stack guards its own.
#[test]
fn bold_text_steps_every_weight_the_views_use() {
    let path = "style/tailwind.css";
    let stylesheet = fs::read_to_string(path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let block = stylesheet
        .split_once("\n  :root[data-bold-text] {\n")
        .and_then(|(_, rest)| rest.split_once("\n  }"))
        .map(|(block, _)| block.lines().map(str::trim).collect::<Vec<_>>())
        .unwrap_or_else(|| panic!("{path}: no `:root[data-bold-text]`"));
    assert_eq!(
        block,
        [
            "--font-weight-normal: 600;",
            "--font-weight-semibold: 700;",
            "font-weight: var(--font-weight-normal);",
        ],
        "{path}: Bold text's step"
    );
    let escaping = [
        "font-thin",
        "font-extralight",
        "font-light",
        "font-medium",
        "font-extrabold",
        "font-black",
        "font-[",
        "[font-weight:",
    ];
    let found = outside_home_by(&["views/mail.rs"], |line| {
        escaping.iter().any(|weight| line.contains(weight))
    });
    assert!(
        found.is_empty(),
        "a weight Bold text doesn't step; use font-semibold or font-bold, or step it in {path}:\n{}",
        found.join("\n")
    );
    let activity = "src-tauri/gen/android/app/src/main/java/com/example/app/MainActivity.kt";
    let kotlin = fs::read_to_string(activity).unwrap_or_else(|e| panic!("{activity}: {e}"));
    assert!(
        kotlin.contains(&format!(
            "const val BOLD_TEXT_AGENT = \"{BOLD_TEXT_AGENT}\""
        )),
        "{activity}: Bold text's word, the site's `BOLD_TEXT_AGENT`"
    );
    assert!(
        kotlin.contains(&format!("const val APP_AGENT = \"{APP_AGENT}\"")),
        "{activity}: the apps' word, the site's `APP_AGENT`"
    );
    let start = "src-tauri/offline/start.js";
    let start = fs::read_to_string(start).unwrap_or_else(|e| panic!("{start}: {e}"));
    assert!(
        start.contains(&format!("const APP_AGENT = \"{APP_AGENT}\";")),
        "start.js: the apps' word, the site's `APP_AGENT`"
    );
    let swift = "src-tauri/app-mark/ios/Sources/AppMarkPlugin.swift";
    let swift = fs::read_to_string(swift).unwrap_or_else(|e| panic!("{swift}: {e}"));
    assert!(
        swift.contains(&format!("appAgent = \"{APP_AGENT}\"")),
        "AppMarkPlugin.swift: the apps' word, the site's `APP_AGENT`"
    );
}

/// The files that may answer data, JSON or the manifest's, each for its
/// reason: the web manifest the browser asks for, Loco's auth API (not
/// mounted), and two whose tests ask as a JSON caller would, to prove it
/// gets no page (the maintainer's call, 2026-12-07; `/review`, pass 6).
const DATA_ANSWERS: [&str; 4] = [
    "controllers/manifest.rs",
    "controllers/auth.rs",
    "middleware/error_page.rs",
    "controllers/signed.rs",
];

/// The islands that read JSON: none, the server's pages carry what they
/// draw.
const DATA_READERS: [&str; 0] = [];

/// The server answers a page, which the browser swaps in, and data only
/// where a browser's or a platform's API asks for it: a hypermedia-driven
/// application (README.md). As an islands app on this stack guards its own.
#[test]
fn data_answers_stay_in_their_homes() {
    let mut found: Vec<String> = [
        "format::json",
        "Json<",
        "Json(",
        "application/json",
        "manifest+json",
    ]
    .iter()
    .flat_map(|pattern| outside_home(pattern, &DATA_ANSWERS))
    .collect();
    found.extend(["JSON::parse", ".json()"].iter().flat_map(|pattern| {
        outside_home(pattern, &[&DATA_ANSWERS[..], &DATA_READERS[..]].concat())
    }));
    assert!(
        found.is_empty(),
        "data where a page would do; answer HTML, or add the file to `DATA_ANSWERS` or `DATA_READERS` with its reason:\n{}",
        found.join("\n")
    );
}

/// Where a `password` is text that is no typed password: the row's hash
/// (the generated entity) and the mail account's, in the boot checks'
/// tests.
const PASSWORDS_AS_TEXT: [&str; 2] = ["models/_entities/users.rs", "deploy_checks.rs"];

/// A typed password is a `hashing::Password` from the form on, never text
/// a log or a `Debug` would print; as an islands app on this stack types
/// it (2026-12-08).
#[test]
fn a_password_is_never_plain_text() {
    let as_text = [
        "password: String",
        "password: &str",
        "current: String",
        "current: &str",
    ];
    let found = outside_home_by(&PASSWORDS_AS_TEXT, |line| {
        as_text.iter().any(|text| {
            line.match_indices(text).any(|(at, _)| {
                !line[..at]
                    .chars()
                    .next_back()
                    .is_some_and(|c| c.is_alphanumeric() || c == '_')
            })
        })
    });
    assert!(
        found.is_empty(),
        "a password as text; type it `hashing::Password` (docs/one-job.md, Hash or check a password), or add the file to `PASSWORDS_AS_TEXT` with its reason:\n{}",
        found.join("\n")
    );
}

/// A typed password is read as text by its hash and check and by its
/// rules alone.
#[test]
fn a_password_is_read_as_text_in_its_homes_alone() {
    assert_one_home(
        ".expose_secret()",
        &["hashing.rs", "models/users.rs"],
        "`hashing::hash`, `verify` and `password_problem`",
    );
}

/// What a derived `Debug` would print in the clear: a link's or a form's
/// token, a mailed code, a key, a user's whole row (its password's hash
/// and its links' tokens).
const SECRET_FIELDS: [&str; 5] = ["token:", "code:", "secret:", "key:", "users::Model"];

/// A struct holding a secret writes its own `Debug`, which leaves the
/// secret out (`tests/printed.rs`, a test each); as an islands app on this
/// stack keeps them (2026-12-08). The generated entities aside.
#[test]
fn no_derived_debug_prints_a_secret() {
    let mut found = Vec::new();
    for (relative, text) in files() {
        if relative.starts_with("models/_entities/") {
            continue;
        }
        let mut derived = false;
        let mut inside = false;
        for (number, line) in code_lines(&text) {
            let line = line.trim();
            if inside {
                if line == "}" {
                    inside = false;
                } else if SECRET_FIELDS.iter().any(|field| line.contains(field)) {
                    found.push(format!("src/{relative}:{number}: {line}"));
                }
            } else if line.starts_with("#[derive(") {
                derived = line.contains("Debug");
            } else if !line.starts_with("#[") {
                inside = derived && line.contains("struct ") && line.ends_with('{');
                derived = false;
            }
        }
    }
    assert!(
        found.is_empty(),
        "a secret in a struct that derives `Debug`; write its `Debug` without it, with a test in tests/printed.rs:\n{}",
        found.join("\n")
    );
}

/// The site's one fold is `Fold`, the browser's own `<details>`
/// (views/parts.rs): a `<details>` of a page's own would be a second way
/// to show and hide (the maintainer's call, 2026-12-09: one fold a
/// project; this one keeps the native one).
#[test]
fn every_fold_is_the_fold() {
    assert_one_home("<details", &["views/parts.rs"], "`Fold` (views/parts.rs)");
}

/// Every way into an account is closed through `Session::close_ways_in`
/// alone (models/sessions.rs): a password's set and change and the account
/// page's "sign out every other browser" each closed their own list, the
/// last leaving a sign-in waiting for its code, until 2026-12-09 (as an
/// islands app on this stack guards it).
#[test]
fn every_way_in_is_closed_in_one_place() {
    for pattern in [
        "Session::close_all(",
        "Session::close_others(",
        "SignIn::close_all(",
    ] {
        assert_one_home(
            pattern,
            &["models/sessions.rs"],
            "`Session::close_ways_in` (models/sessions.rs)",
        );
    }
}

/// A password asked again is checked through `Signed::confirm_password`
/// alone (controllers/signed.rs), which counts it per account and tells
/// the owner at the fifth wrong one: the account page checked the hash
/// itself until 2026-12-09, so a session taken from an unlocked computer
/// guessed on with no count (as an islands app on this stack guards it).
/// The sign-in's own check stays `Model::find_by_password`'s.
#[test]
fn every_password_asked_again_tells_of_the_guesses() {
    assert_one_home(
        ".verify_password(",
        &["models/users.rs", "controllers/signed.rs"],
        "`Signed::confirm_password` (controllers/signed.rs)",
    );
}

/// The browser's own timers are called in the `Job`'s home alone
/// (src/islands.rs): a wait written again beside it drifted from it in an
/// islands app on this stack (three copies, one clamping its delay; guarded
/// there, 2026-11-20).
#[test]
fn the_browsers_timers_are_called_in_the_jobs_home_alone() {
    for timer in [
        "set_timeout_with_callback",
        "set_interval_with_callback",
        ".request_animation_frame(",
    ] {
        assert_one_home(timer, &["islands.rs"], "`Job` (src/islands.rs)");
    }
}

/// The `mod` lines of `parent` against the test files in `folder`, and
/// on down each module's own folder: one compiled, one commented out
/// (`off`) or one with no line (`missing`). At tests/ itself the files are
/// binaries of their own, so only its folders are modules.
fn test_modules(
    parent: &Path,
    folder: &Path,
    top: bool,
    off: &mut Vec<String>,
    missing: &mut Vec<String>,
) {
    let text = fs::read_to_string(parent).unwrap_or_else(|e| panic!("{}: {e}", parent.display()));
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    let mut entries: Vec<PathBuf> = fs::read_dir(folder)
        .unwrap_or_else(|e| panic!("{}: {e}", folder.display()))
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .collect();
    entries.sort();
    for path in entries {
        let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) else {
            continue;
        };
        let file = if path.is_dir() {
            path.join("mod.rs")
        } else if !top && path.extension().is_some_and(|ext| ext == "rs") && stem != "mod" {
            path.clone()
        } else {
            continue;
        };
        if !file.is_file() {
            continue;
        }
        let named =
            |line: &str| line == format!("mod {stem};") || line == format!("pub mod {stem};");
        if lines.iter().any(|line| named(line)) {
            let own = if path.is_dir() {
                path.clone()
            } else {
                folder.join(stem)
            };
            if own.is_dir() {
                test_modules(&file, &own, false, off, missing);
            }
        } else if lines.iter().any(|line| {
            line.strip_prefix("//")
                .is_some_and(|line| named(line.trim()))
        }) {
            off.push(file.display().to_string());
        } else {
            missing.push(file.display().to_string());
        }
    }
}

/// Every test file under tests/ is a module the integration binary
/// compiles: a file with no `mod` line, or one commented out by accident,
/// runs no test and says nothing (as the sister projects guard it,
/// 2026-12-09; none off here).
#[test]
fn every_test_file_is_compiled() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let (mut off, mut missing) = (Vec::new(), Vec::new());
    test_modules(
        &root.join("tests/mod.rs"),
        &root.join("tests"),
        true,
        &mut off,
        &mut missing,
    );
    assert!(
        missing.is_empty(),
        "test files no `mod` line names, never compiled:\n{}",
        missing.join("\n")
    );
    assert!(
        off.is_empty(),
        "test files switched off, their `mod` line commented out:\n{}",
        off.join("\n")
    );
}

/// The tests that boot the app run one at a time (.config/nextest.toml,
/// `boots-the-app`), found by the integration binary's id, `app::mod`:
/// tests/mod.rs under the package's name. A renamed package, a `[[test]]`
/// target, or a test that boots the app in another file of tests/ would
/// run them side by side on one database without a word (as the sister
/// projects guard it, 2026-12-09).
#[test]
fn every_test_that_boots_the_app_is_in_the_one_thread_group() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let read =
        |path: &str| fs::read_to_string(root.join(path)).unwrap_or_else(|e| panic!("{path}: {e}"));
    let runner = read(".config/nextest.toml");
    assert!(
        runner.contains("boots-the-app = { max-threads = 1 }"),
        ".config/nextest.toml: the group is no longer one thread"
    );
    let filter = runner
        .split("[[profile.default.overrides]]")
        .skip(1)
        .find(|block| block.contains("test-group = 'boots-the-app'"))
        .and_then(|block| {
            block
                .lines()
                .find_map(|line| line.trim().strip_prefix("filter = "))
        })
        .unwrap_or_else(|| panic!(".config/nextest.toml: the group's filter"));
    assert!(
        filter.contains("binary_id(app::mod)"),
        ".config/nextest.toml: the filter misses the integration binary: {filter}"
    );
    let manifest = read("Cargo.toml");
    let package = manifest
        .split_once("[package]")
        .and_then(|(_, rest)| rest.split("\n[").next())
        .unwrap_or_else(|| panic!("Cargo.toml: no [package]"));
    assert!(
        package.lines().any(|line| line.trim() == r#"name = "app""#),
        "Cargo.toml: the package renamed"
    );
    assert!(
        !manifest.contains("[[test]]") && !package.contains("autotests"),
        "Cargo.toml: a test target named by hand, the binary's id no longer its file's"
    );
    assert!(
        root.join("tests/mod.rs").is_file(),
        "tests/mod.rs: the integration binary is gone"
    );
    let mut entries: Vec<PathBuf> = fs::read_dir(root.join("tests"))
        .unwrap_or_else(|e| panic!("tests/: {e}"))
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .collect();
    entries.sort();
    let booting: Vec<String> = entries
        .iter()
        .filter(|path| path.extension().is_some_and(|ext| ext == "rs"))
        // tests/mod.rs is the group's; this file names the patterns.
        .filter(|path| !path.ends_with("mod.rs") && !path.ends_with("one_job.rs"))
        .flat_map(|path| {
            let text =
                fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            code_lines(&text)
                .filter(|(_, line)| {
                    ["boot_test", "request::<", "testing::request"]
                        .iter()
                        .any(|boots| line.contains(boots))
                })
                .map(|(number, line)| format!("{}:{number}: {}", path.display(), line.trim()))
                .collect::<Vec<_>>()
        })
        .collect();
    assert!(
        booting.is_empty(),
        "a test outside tests/mod.rs boots the app, beside the group:\n{}",
        booting.join("\n")
    );
}

/// The whole numbers in `words`, in their order.
fn numbers(words: &str) -> Vec<u64> {
    words
        .split(|c: char| !c.is_ascii_digit())
        .filter_map(|number| number.parse().ok())
        .collect()
}

/// The rules' words say the limits the rules check, in their order: the
/// name's are written in its `#[validate]` attribute, where no constant
/// reaches (as an islands app on this stack checks its own, 2026-12-09).
#[test]
fn the_rules_words_say_the_limits() {
    use app::{
        hashing::Password,
        models::users::{
            NAME_MAX, NAME_MIN, PASSWORD_MAX, PASSWORD_MIN, name_or_email_problem, password_problem,
        },
    };
    let name = name_or_email_problem("a", "someone@example.com")
        .unwrap_or_else(|| panic!("a one-letter name passed"));
    assert_eq!(numbers(&name), [NAME_MIN, NAME_MAX], "{name}");
    let password = password_problem(&Password::from("short"))
        .unwrap_or_else(|| panic!("a five-letter password passed"));
    let limits = [PASSWORD_MIN, PASSWORD_MAX].map(|limit| limit as u64);
    assert_eq!(numbers(&password), limits, "{password}");
    assert_eq!(numbers("Name: 2 to 100 characters"), [2, 100]);
}

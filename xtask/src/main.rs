//! This project's CI: its settings, then shared CI's copy at the hash in
//! xtask/pin (`cargo xtask <word>`; shared CI's `Settings` says what each
//! setting is).

use shared_ci::{Battery, Forged, Prepare, Scan, Settings};
use std::process::ExitCode;

fn main() -> ExitCode {
    shared_ci::main(Settings {
        name: "oxisle",
        log_mac: "M5",
        log: "Developer/oxisle-ci-results.log",
        run_mac: "M5",
        lane: Some("chrome"),
        app: Some("src-tauri"),
        app_sources: &[],
        run_repo: "Developer/oxisle-ci",
        run_origin: None,
        remote: "origin",
        main: "main",
        check_target: "target/claude",
        wasm_features: Some("hydrate"),
        wasm_packages: &[],
        e2e: Some("e2e"),
        lint_paths: &[
            "*.js",
            "*.mjs",
            "*.cjs",
            "*.json",
            "*.jsonc",
            "*.css",
            "*.d.ts",
            ".prettierrc",
            ".prettierignore",
        ],
        shellcheck_skip: &["ci/lib.sh", "e2e/lib/site.sh"],
        browser_paths: &[
            "src/islands.rs",
            "src/islands/*",
            "src/views/*",
            "src/render.rs",
            "public/*",
            "style/*",
            "e2e/*",
        ],
        battery: Battery::Wait,
        carry_paths: &["*.md", "docs/*", ".claude/*"],
        npm: true,
        locks: &[
            "Cargo.lock",
            "src-tauri/Cargo.lock",
            "e2e/Cargo.lock",
            "xtask/Cargo.lock",
        ],
        prepare: Some(Prepare {
            database: "app_development.sqlite",
            migrations: "migration/src",
        }),
        // The scan's site on 5181, between the lanes' ports (e2e/run.sh);
        // its Mailpit's ports are security/site.sh's.
        scan: Some(Scan {
            port: 5181,
            health: "/up",
            raised: &["E2E_RATE_BURST", "E2E_AUTH_BURST"],
            path_field: "http.path",
            file_folders: &["pkg", "js", "vendor", "favicon", "uploads"],
            forms: &[
                "/login",
                "/register",
                "/forgot",
                "/reset",
                "/verify",
                "/verify/resend",
            ],
            languages: &[],
            // An empty post to the forgotten password's form mails nobody;
            // let through, it gets the form's own page.
            forged: &[Forged {
                path: "/forgot",
                passed: 200,
            }],
            signed_in: Some("/account"),
            probes: false,
            // security/zap.yaml's FAIL and IGNORE rules, the same
            // (tests/scripts.rs).
            zap_fail: &[
                10003, 10010, 10017, 10020, 10021, 10036, 10037, 10038, 10054, 10055, 10063,
                10098, 90022,
            ],
            zap_ignore: &[10049, 10109],
        }),
    })
}

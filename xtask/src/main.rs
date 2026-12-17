//! This project's CI: its settings, then shared CI's copy at the hash in
//! xtask/pin (`cargo xtask <word>`; shared CI's `Settings` says what each
//! setting is).

use shared_ci::{Battery, Settings};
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
    })
}

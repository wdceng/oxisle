//! Production's boot refused on the template's values
//! (`deploy_checks::refuse_placeholders`), one after another as a project
//! fills them in; every other environment boots with them.

use app::{app::App, deploy_checks::refuse_placeholders, settings::Settings};
use loco_rs::{app::AppContext, environment::Environment, testing::prelude::*};
use serial_test::serial;

/// The words `ctx`'s boot is refused with.
fn refusal(ctx: &AppContext) -> String {
    refuse_placeholders(ctx)
        .expect_err("the boot refused")
        .to_string()
}

/// `change` made to the settings in `ctx`'s store.
fn settings(ctx: &AppContext, change: impl FnOnce(&mut Settings)) {
    let mut settings = ctx.shared_store.get::<Settings>().expect("the settings");
    change(&mut settings);
    ctx.shared_store.insert(settings);
}

/// Each value still the template's, or a host not on https, is refused by
/// its name. The last refusal is the app's own names, constants the
/// template leaves `TODO`; a project that filled them in boots.
#[tokio::test]
#[serial]
async fn production_refuses_each_value_still_the_templates() {
    let boot = boot_test::<App>().await.expect("the app boots");
    let mut ctx = boot.app_context.clone();
    ctx.config.mailer = serde_json::from_value(serde_json::json!({
        "smtp": {
            "enable": true,
            "host": "smtp.example.net",
            "port": 587,
            "secure": true,
            "auth": { "user": "noreply@example.net", "password": "replace_me" },
        },
    }))
    .expect("a mailer block");
    settings(&ctx, |settings| {
        settings.security.contact = "mailto:security@example.com".into();
        settings.mail.from = "App <noreply@example.com>".into();
    });
    ctx.config.server.host = "https://example.com".into();

    for env in ["staging", "dev-server"] {
        ctx.environment = Environment::Any(env.into());
        assert!(refuse_placeholders(&ctx).is_ok(), "{env} boots with them");
    }
    ctx.environment = Environment::Production;

    let said = refusal(&ctx);
    assert!(said.contains("MAILER_PASSWORD"), "{said}");
    let auth = ctx
        .config
        .mailer
        .as_mut()
        .and_then(|mailer| mailer.smtp.as_mut())
        .and_then(|smtp| smtp.auth.as_mut())
        .expect("the mail account");
    auth.password = "an app password".into();

    let said = refusal(&ctx);
    assert!(said.contains("settings.security.contact"), "{said}");
    settings(&ctx, |settings| {
        settings.security.contact = "mailto:security@example.net".into();
    });

    let said = refusal(&ctx);
    assert!(said.contains("MAILER_FROM"), "{said}");
    settings(&ctx, |settings| {
        settings.mail.from = "App <noreply@example.net>".into();
    });

    let said = refusal(&ctx);
    assert!(
        said.contains("server.host is still `https://example.com`"),
        "{said}"
    );

    ctx.config.server.host = "http://example.net".into();
    let said = refusal(&ctx);
    assert!(said.contains("is not an https:// address"), "{said}");

    ctx.config.server.host = "https://example.net".into();
    if let Err(last) = refuse_placeholders(&ctx) {
        let said = last.to_string();
        assert!(said.contains("still `TODO`"), "{said}");
    }
}

/// The boot asks: the check called in `after_context`, its refusal the
/// boot's own.
#[test]
fn the_boot_asks_the_check() {
    let app = std::fs::read_to_string("src/app.rs").expect("src/app.rs");
    assert_eq!(
        app.matches("deploy_checks::refuse_placeholders(&ctx)?;")
            .count(),
        1,
        "src/app.rs no longer refuses production's boot on a placeholder"
    );
}

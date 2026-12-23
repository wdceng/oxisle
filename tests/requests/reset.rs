//! The `/reset` page (src/controllers/reset.rs), the way a person uses it:
//! the mail's link, the form, a refused password, the new one, and the link
//! spent.

use app::{
    app::App,
    models::{sessions::Session, users},
    sql,
};
use chrono::{Duration, Local};
use loco_rs::{app::AppContext, testing::prelude::*};
use sea_orm::{ActiveModelTrait, ActiveValue, IntoActiveModel};
use serial_test::serial;

use super::{
    html::{assert_field_refused, assert_none_refused},
    prepare_data::{PASSWORD, signs_in, user},
};

const EMAIL: &str = "reset@example.com";

/// The first admin's link the command line prints (`user:create` without a
/// password) opens this page and sets the password once; the page signs
/// nobody in, and the admin's sign-in still asks for its mailed code.
#[tokio::test]
#[serial]
async fn the_printed_link_sets_the_first_admins_password() {
    request::<App, _, _>(|request, ctx| async move {
        let vars = loco_rs::task::Vars::from_cli_args(vec![
            ("email".to_string(), "first@example.com".to_string()),
            ("name".to_string(), "First Admin".to_string()),
            ("role".to_string(), "admin".to_string()),
        ]);
        let said = app::tasks::user_create::create(&ctx, &vars)
            .await
            .expect("the first admin made");
        let token = said
            .iter()
            .find_map(|line| line.split("/reset?token=").nth(1))
            .unwrap_or_else(|| panic!("a link in {said:?}"))
            .trim();
        let page = request.get(&format!("/reset?token={token}")).await;
        assert_eq!(page.status_code(), 200);
        assert_eq!(page.header("cache-control"), "no-store");
        let done = request
            .post("/reset")
            .form(&serde_json::json!({ "token": token, "password": "a-new-password" }))
            .await;
        assert!(done.text().contains("Your password is changed"));
        assert!(
            done.maybe_header("set-cookie").is_none(),
            "the page signs nobody in"
        );
        let signed = request
            .post("/login")
            .form(
                &serde_json::json!({ "email": "first@example.com", "password": "a-new-password" }),
            )
            .await;
        assert_eq!(signed.status_code(), 303);
        assert_eq!(
            signed.header("location"),
            "/login/code",
            "its mailed code asked for"
        );
        let again = request
            .post("/reset")
            .form(&serde_json::json!({ "token": token, "password": "another-password" }))
            .await;
        assert!(again.text().contains("This link has expired"), "works once");
    })
    .await;
}

#[tokio::test]
#[serial]
async fn the_reset_page_changes_the_password_once() {
    request::<App, _, _>(|request, ctx| async move {
        let email = user(&ctx, EMAIL, true).await.email;
        let token = reset_token(&request, &ctx, &email).await;

        // The mail's link: the form, the token in it, the address kept out
        // of referrers and caches, out of search results.
        let page = request.get(&format!("/reset?token={token}")).await;
        assert_eq!(page.status_code(), 200);
        assert_eq!(page.header("cache-control"), "no-store");
        assert_eq!(page.header("referrer-policy"), "no-referrer");
        let body = page.text();
        assert!(body.contains(r#"action="/reset""#), "{body}");
        assert!(body.contains(&format!(r#"value="{token}""#)), "{body}");
        assert!(
            body.contains(r#"name="robots" content="noindex""#),
            "{body}"
        );
        assert!(!body.contains("autofocus"), "a first visit takes no focus");
        assert_none_refused(&body);
        assert!(!body.contains("<title>Error: "), "{body}");
        // Marked only after a refusal, as every form's field is.
        assert!(body.contains(r#"x-data="{ invalid: false }""#), "{body}");
        for unwanted in ["x-on:change", "x-bind:aria-invalid"] {
            assert!(!body.contains(unwanted), "{unwanted}: {body}");
        }
        // On its way: a second press dropped, the form busy, the button's
        // busy look after 200 ms.
        for wanted in [
            r#"hx-sync="this:drop""#,
            r#"x-data="{ sending: false, failed: false }""#,
            r#"x-on:htmx:before:request="sending = true""#,
            r#"x-on:htmx:finally:request="sending = false""#,
            r#"x-bind:aria-busy="sending""#,
            "busy:opacity-60",
            "busy:delay-200",
        ] {
            assert!(body.contains(wanted), "{wanted}: {body}");
        }
        // A failure a second try may cure keeps the form, and says so
        // under it until the next try.
        for wanted in [
            r#"hx-status:408="swap:none""#,
            r#"hx-status:429="swap:none""#,
            r#"hx-status:500="swap:none""#,
            r#"hx-status:50x="swap:none""#,
            r#"x-on:htmx:config:request="failed = false""#,
            r#"x-on:htmx:response:error="failed = true""#,
            r#"x-on:htmx:error="failed = true""#,
            // The server's words, drawn hidden, shown by one attribute.
            r#"x-bind:hidden="!failed""#,
            "It did not go through. Please try again.",
        ] {
            assert!(body.contains(wanted), "{wanted}: {body}");
        }

        // Too short: the form again, with the reason and the same token.
        let refused = request
            .post("/reset")
            .form(&serde_json::json!({ "token": token, "password": "short" }))
            .await;
        assert_eq!(refused.status_code(), 400);
        // A page answered to a post keeps the address the browser is at:
        // htmx would otherwise push `/reset` as a POST's (src/render.rs).
        assert_eq!(refused.header("hx-push-url"), "false");
        assert!(
            page.maybe_header("hx-push-url").is_none(),
            "a GET's page pushes as usual"
        );
        let body = refused.text();
        assert!(body.contains("must be 8 to 128 characters"), "{body}");
        assert!(body.contains(&format!(r#"value="{token}""#)), "{body}");
        // Refused: the title says so first; the field is marked, keeps the
        // focus for the next try and points at its line.
        assert_field_refused(&body, "password", "password-problem");
        let title = format!("<title>Error: {} | ", app::views::pages::NEW_PASSWORD);
        for wanted in [title.as_str(), r#"x-data="{ invalid: true }""#] {
            assert!(body.contains(wanted), "{wanted}: {body}");
        }

        // The new password: done, and it's the one that signs in now.
        let done = request
            .post("/reset")
            .form(&serde_json::json!({ "token": token, "password": "a-new-password" }))
            .await;
        assert_eq!(done.status_code(), 200);
        assert!(done.text().contains("Your password is changed"));
        assert!(
            signs_in(&request, &email, "a-new-password").await,
            "the new password"
        );
        assert!(
            !signs_in(&request, &email, PASSWORD).await,
            "the old password"
        );

        // The link is spent.
        let again = request
            .post("/reset")
            .form(&serde_json::json!({ "token": token, "password": "another-password" }))
            .await;
        assert_eq!(again.status_code(), 400);
        assert!(again.text().contains("This link has expired"));
    })
    .await;
}

/// The reset token of a user who asked for one on the `/forgot` page, by
/// their email: from the mail, as the row keeps only its digest.
async fn reset_token(request: &loco_rs::TestServer, ctx: &AppContext, email: &str) -> String {
    request
        .post("/forgot")
        .form(&serde_json::json!({ "email": email }))
        .await;
    super::mails::mailed_token(ctx, "/reset")
}

/// Whoever knew the old password keeps no session: the new one signs the
/// user out everywhere.
#[tokio::test]
#[serial]
async fn a_new_password_signs_out_everywhere() {
    request::<App, _, _>(|request, ctx| async move {
        let user = user(&ctx, EMAIL, true).await;
        let pool = sql::pool(&ctx);
        for browser in ["Firefox on a Mac", "Safari on an iPhone"] {
            Session::open(pool, &user, browser)
                .await
                .expect("written")
                .expect("opened");
        }
        let token = reset_token(&request, &ctx, &user.email).await;

        let done = request
            .post("/reset")
            .form(&serde_json::json!({ "token": token, "password": "a-new-password" }))
            .await;
        assert_eq!(done.status_code(), 200);
        assert_eq!(Session::count(pool, user.id).await.expect("counted"), 0);
        // Told by mail, with the way to another.
        let mails = ctx
            .mailer
            .as_ref()
            .expect("stub mailer")
            .deliveries()
            .messages;
        let told = mails
            .last()
            .map(|mail| super::mails::unfolded(mail))
            .expect("a mail");
        assert!(
            super::mails::subject(&told).contains("password was changed"),
            "{told}"
        );
        assert!(told.contains("http://localhost:5150/forgot"), "{told}");
    })
    .await;
}

/// Another site's page cannot set a password with a token it got hold of.
#[tokio::test]
#[serial]
async fn another_sites_post_changes_no_password() {
    request::<App, _, _>(|request, ctx| async move {
        let user = user(&ctx, EMAIL, true).await;
        let token = reset_token(&request, &ctx, &user.email).await;

        let refused = request
            .post("/reset")
            .add_header("sec-fetch-site", "cross-site")
            .form(&serde_json::json!({ "token": token, "password": "a-new-password" }))
            .await;
        assert_eq!(refused.status_code(), 403);
        let kept = users::Model::find_by_email(&ctx.db, &user.email)
            .await
            .expect("the user");
        assert_eq!(
            kept.reset_token,
            Some(app::secret::digest(&token)),
            "the link still unspent"
        );
        assert!(
            kept.verify_password(&PASSWORD.into()).await,
            "the old password"
        );
    })
    .await;
}

/// The link's `RESET_TOKEN_EXPIRATION_MIN` over: said to have expired, the
/// old password kept.
#[tokio::test]
#[serial]
async fn a_link_past_its_minutes_changes_nothing() {
    request::<App, _, _>(|request, ctx| async move {
        let email = user(&ctx, EMAIL, true).await.email;
        let token = reset_token(&request, &ctx, &email).await;
        let mut late = users::Model::find_by_email(&ctx.db, &email)
            .await
            .expect("the user")
            .into_active_model();
        let past = Local::now() - Duration::minutes(users::RESET_TOKEN_EXPIRATION_MIN + 1);
        late.reset_sent_at = ActiveValue::Set(Some(past.into()));
        late.update(&ctx.db).await.expect("moved into the past");

        let res = request
            .post("/reset")
            .form(&serde_json::json!({ "token": token, "password": "a-new-password" }))
            .await;
        assert_eq!(res.status_code(), 400);
        assert!(res.text().contains("This link has expired"));
        assert!(
            signs_in(&request, &email, PASSWORD).await,
            "the old password"
        );
    })
    .await;
}

/// The mailed link proves the address: an account never verified signs in
/// with the password it set, and its welcome link says it is verified.
#[tokio::test]
#[serial]
async fn a_reset_verifies_the_address_its_link_went_to() {
    request::<App, _, _>(|request, ctx| async move {
        request
            .post("/register")
            .form(&serde_json::json!({ "name": "Ana", "email": EMAIL, "password": PASSWORD }))
            .await;
        let welcome = super::mails::mailed_token(&ctx, "/verify");
        let token = reset_token(&request, &ctx, EMAIL).await;
        assert!(
            !signs_in(&request, EMAIL, PASSWORD).await,
            "not verified yet"
        );

        let done = request
            .post("/reset")
            .form(&serde_json::json!({ "token": token, "password": "a-new-password" }))
            .await;
        assert_eq!(done.status_code(), 200);
        assert!(signs_in(&request, EMAIL, "a-new-password").await);
        let already = request
            .post("/verify")
            .form(&serde_json::json!({ "token": welcome }))
            .await;
        assert_eq!(already.status_code(), 200, "the welcome link");
    })
    .await;
}

#[tokio::test]
#[serial]
async fn an_unknown_token_is_an_expired_link() {
    request::<App, _, _>(|request, _ctx| async move {
        let res = request
            .post("/reset")
            .form(&serde_json::json!({ "token": "no-such-token", "password": "a-new-password" }))
            .await;
        assert_eq!(res.status_code(), 400);
        assert!(res.text().contains("This link has expired"));
        assert_eq!(res.header("cache-control"), "no-store");
    })
    .await;
}

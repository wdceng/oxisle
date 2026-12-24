//! A sign-in's code checked (src/models/sign_ins.rs) by a request that
//! read its sign-in before another closed it: two posts of the right code
//! at once, or the sign-in closed meanwhile from the account page. Each
//! check here is the later request's, with the row it had read.

use app::{
    app::App,
    models::{
        auth_events,
        sessions::{NewPassword, Session},
        sign_ins::{Checked, SignIn},
        users,
    },
    secret, sql,
};
use chrono::{Duration, Utc};
use loco_rs::testing::prelude::*;
use serial_test::serial;
use sqlx::SqlitePool;

use crate::requests::prepare_data::user;

/// A sign-in opened for `user`: its secret, its code and its row.
async fn open(pool: &SqlitePool, user: &users::Model) -> (String, String, SignIn) {
    SignIn::open(pool, user, true)
        .await
        .expect("written")
        .expect("opened")
}

/// A password checked before a new one was set opens no sign-in after it:
/// the new password closed every way in, this one included.
#[tokio::test]
#[serial]
async fn no_sign_in_opens_after_a_new_password() {
    let boot = boot_test::<App>().await.expect("the app boots");
    let ctx = &boot.app_context;
    let pool = sql::pool(ctx);
    let checked = user(ctx, "outrun@example.com", true).await;
    let (_, kept) = Session::open(pool, &checked, "a browser")
        .await
        .expect("written")
        .expect("a session");

    let how = NewPassword::Changed {
        kept: kept.id,
        secret: &secret::fresh(),
    };
    let set = Session::set_password(pool, checked.id, &"a-new-password".into(), how)
        .await
        .expect("set");
    assert!(set);
    let opened = SignIn::open(pool, &checked, true).await.expect("asked");
    assert_eq!(opened, None, "the row read before the new password");
}

/// A code lasts `CODE_MINUTES`: past them its sign-in is found by nobody,
/// and a request that read it before opens nothing with the right code and
/// gets no new one.
#[tokio::test]
#[serial]
async fn a_code_past_its_minutes_opens_nothing() {
    let boot = boot_test::<App>().await.expect("the app boots");
    let ctx = &boot.app_context;
    let pool = sql::pool(ctx);
    let user = user(ctx, "late-code@example.com", true).await;
    let (secret, code, sign_in) = open(pool, &user).await;
    // The last code's minute is over too, so its time alone refuses a new
    // one.
    let past = Utc::now() - Duration::minutes(2);
    sqlx::query!(
        "UPDATE sign_ins SET expires_at = ?, code_sent_at = ? WHERE id = ?",
        past,
        past,
        sign_in.id
    )
    .execute(pool)
    .await
    .expect("moved into the past");

    assert_eq!(SignIn::find(pool, &secret).await.expect("read"), None);
    let renewed = sign_in.renew_code(pool, &secret).await.expect("asked");
    assert_eq!(renewed, None, "no new code");
    let checked = sign_in.check(pool, &secret, &code).await.expect("checked");
    assert!(matches!(checked, Checked::Spent { .. }), "{checked:?}");
}

/// The right code checked twice: the first closes the sign-in in its own
/// write, so the second, which read the sign-in before, finds it gone,
/// opens nothing and counts no wrong try.
#[tokio::test]
#[serial]
async fn a_right_code_opens_one_session_alone() {
    let boot = boot_test::<App>().await.expect("the app boots");
    let ctx = &boot.app_context;
    let pool = sql::pool(ctx);
    let user = user(ctx, "twice@example.com", false).await;
    let id = user.id;
    let (secret, code, sign_in) = open(pool, &user).await;

    let first = sign_in.check(pool, &secret, &code).await.expect("checked");
    assert_eq!(first, Checked::Right);
    assert_eq!(
        SignIn::find(pool, &secret).await.expect("read"),
        None,
        "closed by the right code"
    );
    let second = sign_in.check(pool, &secret, &code).await.expect("checked");
    assert_eq!(second, Checked::Gone);
    assert_eq!(
        auth_events::failures(pool, id).await.expect("counted"),
        0,
        "no wrong try counted"
    );
}

/// A sign-in closed meanwhile ("sign out every other browser"): its code,
/// posted from the page read before, finds it gone and counts no wrong try.
#[tokio::test]
#[serial]
async fn a_code_for_a_sign_in_closed_meanwhile_counts_nothing() {
    let boot = boot_test::<App>().await.expect("the app boots");
    let ctx = &boot.app_context;
    let pool = sql::pool(ctx);
    let user = user(ctx, "closed@example.com", false).await;
    let id = user.id;
    let (secret, code, sign_in) = open(pool, &user).await;
    let (_, kept) = Session::open(pool, &user, "a browser")
        .await
        .expect("opened")
        .expect("a session");
    let closed = Session::close_other_ways_in(pool, id, kept.id, &secret::fresh())
        .await
        .expect("closed");
    assert!(closed, "the kept session is open");

    let checked = sign_in.check(pool, &secret, &code).await.expect("checked");
    assert_eq!(checked, Checked::Gone);
    assert_eq!(
        auth_events::failures(pool, id).await.expect("counted"),
        0,
        "no wrong try counted"
    );
}

//! What the log says of a person (docs/security.md, "Personal data in
//! logs"): no address, password, code, link's token or cookie, through the
//! whole of an account's life, read as the server writes it, with Loco's
//! own filter and format at the dev server's debug; and a refused mail told
//! by its kind and code, never the mail server's words.

use std::{
    io::Write,
    sync::{Arc, Mutex},
};

use app::{app::App, mailers::auth::AuthMailer, models::roles::Role, sql};
use loco_rs::{
    logger::{Format, LogLevel, init_env_filter, init_layer},
    testing::prelude::*,
};
use serial_test::serial;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tracing_subscriber::layer::SubscriberExt;

use super::{
    mails::{mailed_code, mailed_token, smtp_at},
    prepare_data::{cookie_from, sign_in, user},
};

/// What was logged, shared with the subscriber writing it.
#[derive(Clone, Default)]
struct Logged(Arc<Mutex<Vec<u8>>>);

impl Logged {
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.0.lock().expect("the log")).into_owned()
    }
}

impl Write for Logged {
    fn write(&mut self, line: &[u8]) -> std::io::Result<usize> {
        self.0.lock().expect("the log").extend_from_slice(line);
        Ok(line.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// This thread's log written into the [`Logged`] given back, as Loco sets
/// the server's up. A `tokio::test` runs on the one thread, its server's
/// tasks too.
fn listen() -> (Logged, tracing::subscriber::DefaultGuard) {
    let logged = Logged::default();
    let writer = logged.clone();
    let subscriber = tracing_subscriber::registry()
        .with(init_layer(move || writer.clone(), &Format::Compact, false))
        .with(init_env_filter::<App>(None, &LogLevel::Debug));
    (logged, tracing::subscriber::set_default(subscriber))
}

#[tokio::test]
#[serial]
async fn no_line_of_an_accounts_life_names_the_person_or_a_secret() {
    const EMAIL: &str = "somebody@example.com";
    const FIRST: &str = "the-first-password";
    const SECOND: &str = "the-second-password";
    request::<App, _, _>(|request, ctx| async move {
        let (logged, _listening) = listen();
        let mut secrets = vec![EMAIL.to_owned(), FIRST.to_owned(), SECOND.to_owned()];

        // Signed up twice, the mail asked for again, and verified.
        let sign_up = serde_json::json!({ "name": "somebody", "email": EMAIL, "password": FIRST });
        for _ in 0..2 {
            request.post("/register").form(&sign_up).await;
        }
        let address = serde_json::json!({ "email": EMAIL });
        request.post("/verify/resend").form(&address).await;
        let token = mailed_token(&ctx, "/verify");
        request.get(&format!("/verify?token={token}")).await;
        let done = request
            .post("/verify")
            .form(&serde_json::json!({ "token": token }))
            .await;
        assert_eq!(done.status_code(), 200, "verified");
        secrets.push(token);

        // The password forgotten and set anew.
        request.post("/forgot").form(&address).await;
        let token = mailed_token(&ctx, "/reset");
        request.get(&format!("/reset?token={token}")).await;
        let done = request
            .post("/reset")
            .form(&serde_json::json!({ "token": token, "password": SECOND }))
            .await;
        assert_eq!(done.status_code(), 200, "a new password");
        secrets.push(token);

        // Signed in as an admin: a wrong password, a wrong code, the right.
        let id = app::models::users::Model::find_by_email(&ctx.db, EMAIL)
            .await
            .expect("the account")
            .id;
        Role::Admin.give(sql::pool(&ctx), id).await.expect("given");
        request.post("/login").form(&sign_in(EMAIL, FIRST)).await;
        let asked = request.post("/login").form(&sign_in(EMAIL, SECOND)).await;
        let waiting = cookie_from(&asked);
        let code = mailed_code(&ctx);
        let wrong = if code == "000000" { "000001" } else { "000000" };
        for typed in [wrong, code.as_str()] {
            let step = request
                .post("/login/code")
                .add_header("cookie", waiting.clone())
                .form(&serde_json::json!({ "code": typed }))
                .await;
            if typed == code {
                assert_eq!(step.status_code(), 303, "signed in");
                secrets.push(secret_in(&cookie_from(&step)));
            }
        }
        secrets.push(secret_in(&waiting));

        let log = logged.text();
        // The log was heard: requests by their routes, and the app's lines.
        for heard in ["/verify", "/reset", "/login/code", "sign-in code mailed"] {
            assert!(log.contains(heard), "{heard} not logged:\n{log}");
        }
        for secret in secrets {
            assert!(!log.contains(&secret), "`{secret}` logged:\n{log}");
        }
        // A whole word of the log, whatever stands round it: six digits are
        // also a time's microseconds, which end in their `Z`.
        assert!(
            !log.split(|c: char| !c.is_ascii_alphanumeric())
                .any(|word| word == code),
            "the code {code} logged:\n{log}"
        );
    })
    .await;
}

/// A cookie pair's value.
fn secret_in(pair: &str) -> String {
    pair.split_once('=').expect("a pair").1.to_owned()
}

/// A mail server that refuses the recipient, naming them, as real ones do:
/// the failure keeps the kind and the code alone, so neither the caller
/// nor the log learns the address.
#[tokio::test]
#[serial]
async fn a_refused_mail_is_told_without_its_recipient() {
    const EMAIL: &str = "refused@example.com";
    let boot = boot_test::<App>().await.expect("the app boots");
    let mut ctx = boot.app_context.clone();
    let user = user(&ctx, EMAIL, true).await;
    let server = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("a port");
    ctx.mailer = Some(smtp_at(&server));
    let refusing = tokio::spawn(async move {
        let (stream, _) = server.accept().await.expect("the mailer");
        let (reader, mut writer) = stream.into_split();
        let mut lines = BufReader::new(reader).lines();
        writer.write_all(b"220 test\r\n").await.expect("greeted");
        let mut named = false;
        while let Ok(Some(line)) = lines.next_line().await {
            let recipient = line.to_ascii_uppercase().starts_with("RCPT TO");
            named |= recipient;
            let answer = if recipient {
                format!("550 5.1.1 <{EMAIL}>: no such mailbox\r\n")
            } else {
                "250 ok\r\n".to_owned()
            };
            if writer.write_all(answer.as_bytes()).await.is_err() {
                break;
            }
        }
        named
    });

    let (logged, _listening) = listen();
    let told = AuthMailer::forgot_password(&ctx, &user, "a-token")
        .await
        .expect_err("refused")
        .to_string();
    drop(ctx);
    assert!(
        told.contains("smtp: permanent, code 550"),
        "the kind and the code: {told}"
    );
    let log = logged.text();
    for said in [&told, &log] {
        assert!(!said.contains(EMAIL), "the recipient told: {said}");
        assert!(!said.contains("no such mailbox"), "its words told: {said}");
    }
    refusing.abort();
}

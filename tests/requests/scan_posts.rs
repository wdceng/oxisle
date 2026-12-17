//! The scan's own posts (`cargo xtask scan`, `security/zap.yaml`), sent
//! here as the scan sends them: ZAP's requestor's, each taken by its form,
//! so its attacks start from a post the form reads; and the scan's empty
//! forged post let through from our own page, answered by the form's own
//! answer, the status the scan wants.

use app::app::App;
use loco_rs::testing::prelude::*;
use serde_yaml::Value;
use serial_test::serial;

/// One of the requestor's posts: its path on the site, its headers and its
/// body.
struct Post {
    path: String,
    headers: Vec<(String, String)>,
    data: String,
}

/// The requestor's posts, in the plan's order.
fn requested_posts() -> Vec<Post> {
    let plan: Value = serde_yaml::from_str(
        &std::fs::read_to_string("security/zap.yaml").expect("security/zap.yaml"),
    )
    .expect("ZAP's plan is YAML");
    let jobs = plan["jobs"].as_sequence().expect("the plan's jobs");
    let requests = jobs
        .iter()
        .find(|job| job["type"].as_str() == Some("requestor"))
        .and_then(|job| job["requests"].as_sequence())
        .expect("a requestor job with its requests");
    requests
        .iter()
        .filter(|request| request["method"].as_str() == Some("POST"))
        .map(|request| {
            let url = request["url"].as_str().expect("a post's url");
            let path = url
                .split_once("://")
                .and_then(|(_, rest)| rest.find('/').map(|slash| rest[slash..].to_owned()))
                .expect("a url with a path");
            let headers = request["headers"]
                .as_sequence()
                .into_iter()
                .flatten()
                .filter_map(|header| header.as_str()?.split_once(": "))
                .map(|(name, value)| (name.to_owned(), value.to_owned()))
                .collect();
            let data = request["data"].as_str().unwrap_or_default().to_owned();
            Post {
                path,
                headers,
                data,
            }
        })
        .collect()
}

/// Each post ZAP sends before its attacks is read by its form: answered
/// with the form's own page or its way on, never a body the form could not
/// read, a refusal at the door or an error, or the active scan attacks a
/// form from a refusal and the run's check that each form got a post
/// proves nothing.
#[tokio::test]
#[serial]
async fn every_post_the_scan_sends_first_is_taken_by_its_form() {
    let posts = requested_posts();
    let paths: Vec<&str> = posts.iter().map(|post| post.path.as_str()).collect();
    assert_eq!(
        paths,
        [
            "/login",
            "/register",
            "/forgot",
            "/reset",
            "/verify",
            "/verify/resend"
        ]
    );
    request::<App, _, _>(|request, _ctx| async move {
        for Post {
            path,
            headers,
            data,
        } in posts
        {
            let mut post = request.post(&path).bytes(data.into_bytes().into());
            // The body's type through axum-test's own setter, which
            // `bytes` would otherwise leave as its default.
            for (name, value) in &headers {
                post = if name.eq_ignore_ascii_case("content-type") {
                    post.content_type(value)
                } else {
                    post.add_header(name.as_str(), value.as_str())
                };
            }
            let response = post.await;
            let status = response.status_code().as_u16();
            let text = response.text();
            assert!(
                matches!(status, 200 | 303 | 400 | 422),
                "{path}: {status} {text}"
            );
            assert!(
                status == 303 || text.starts_with("<!DOCTYPE html>"),
                "{path}: {status}, not the form's own page: {text}"
            );
        }
    })
    .await;
}

/// The scan's forged posts let through from our own page (shared CI's
/// scan, the settings' `forged`) are empty, and the form answers one with
/// its own answer: every post to `/forgot` gets the same page at once, so
/// its time and its status tell nothing. The status the scan wants, so
/// anything else, a 5xx above all, fails its run.
#[tokio::test]
#[serial]
async fn an_empty_post_from_our_own_page_gets_its_forms_own_answer() {
    let settings = std::fs::read_to_string("xtask/src/main.rs").expect("xtask/src/main.rs");
    let want: u16 = settings
        .split_once("path: \"/forgot\",")
        .and_then(|(_, rest)| rest.trim_start().strip_prefix("passed: "))
        .and_then(|rest| rest.split_once(','))
        .and_then(|(passed, _)| passed.parse().ok())
        .expect("xtask/src/main.rs: the scan's forged post to /forgot and its answer");
    request::<App, _, _>(|request, _ctx| async move {
        let response = request
            .post("/forgot")
            .add_header("sec-fetch-site", "same-origin")
            .bytes(Vec::new().into())
            .content_type("application/x-www-form-urlencoded")
            .await;
        assert_eq!(response.status_code().as_u16(), want, "{}", response.text());
    })
    .await;
}

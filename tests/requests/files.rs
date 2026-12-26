//! The static files as a deployed config serves them
//! (src/controllers/not_found.rs, `Site`): the configured `Cache-Control`
//! on a file, and the files' own bucket (`settings.file_rate_limit`), its
//! 429 never cached. The test environment serves no files and keeps the
//! bucket off, so both are switched on here over a folder of the test's own.

use std::{
    future::IntoFuture,
    net::SocketAddr,
    path::{Path, PathBuf},
};

use app::{app::App, controllers::not_found::Site, settings::Settings};
use axum::{
    Router,
    extract::{ConnectInfo, Request},
    middleware::{Next, from_fn},
};
use loco_rs::{
    TestServer,
    app::AppContext,
    controller::middleware::{
        MiddlewareLayer,
        remote_ip::{ClientIpSource, RemoteIpMiddleware},
        static_assets::{FolderConfig, StaticAssets},
    },
    testing::prelude::*,
};
use serial_test::serial;

/// A year, as production's `static.cache_control` says.
const CACHED: &str = "public, max-age=31536000, immutable";

/// The files' bucket here: three at once, one more every second and a half,
/// longer than four files take a loaded machine.
const BURST: u32 = 3;
const REFILL_MS: u64 = 1_500;

/// The header Cloudflare names a visitor by.
const VISITOR: &str = "cf-connecting-ip";

/// The site over `folder` (a `hello.txt` and a `sub/` folder in it), cached
/// as production is, its files' bucket on where `bucket` says. Every
/// request comes from one peer, as behind a proxy.
fn site_over(ctx: &AppContext, folder: &Path, bucket: bool) -> TestServer {
    std::fs::create_dir_all(folder.join("sub")).expect("the folder");
    std::fs::write(folder.join("hello.txt"), "hello").expect("hello.txt");

    let mut ctx = ctx.clone();
    ctx.config.server.middlewares.static_assets = Some(StaticAssets {
        enable: true,
        must_exist: true,
        folder: FolderConfig {
            uri: "/".into(),
            path: folder.to_path_buf(),
        },
        fallback: PathBuf::new(),
        precompressed: false,
        cache_control: Some(CACHED.into()),
    });
    let mut settings = ctx.shared_store.get::<Settings>().expect("the settings");
    settings.file_rate_limit.enable = bucket;
    settings.file_rate_limit.per_millisecond = REFILL_MS;
    settings.file_rate_limit.burst = BURST;
    ctx.shared_store.insert(settings);

    let router = Site::from_context(&ctx)
        .apply(Router::new())
        .expect("the site")
        .with_state(ctx.clone())
        .layer(from_fn(|mut req: Request, next: Next| async move {
            req.extensions_mut()
                .insert(ConnectInfo(SocketAddr::from(([10, 8, 0, 1], 4321))));
            next.run(req).await
        }));
    TestServer::new(router).expect("the test server")
}

#[tokio::test]
#[serial]
async fn a_file_is_cached_as_configured_and_its_bucket_refuses_uncached() {
    request::<App, _, _>(|_request, ctx| async move {
        let folder =
            std::env::temp_dir().join(format!("starter-files-bucket-{}", std::process::id()));
        let server = site_over(&ctx, &folder, true);

        for at in 0..BURST {
            let file = server.get("/hello.txt").await;
            assert_eq!(file.status_code(), 200, "file {at}");
            assert_eq!(file.header("cache-control"), CACHED, "file {at}");
        }
        let refused = server.get("/hello.txt").await;
        assert_eq!(refused.status_code(), 429);
        assert_eq!(refused.header("cache-control"), "no-store");

        // The peer is the key here: a made-up header buys no new bucket.
        let made_up = server
            .get("/hello.txt")
            .add_header(VISITOR, "203.0.113.9")
            .await;
        assert_eq!(made_up.status_code(), 429, "a header made up");

        tokio::time::sleep(std::time::Duration::from_millis(REFILL_MS + 50)).await;
        assert_eq!(
            server.get("/hello.txt").await.status_code(),
            200,
            "a token back"
        );
        let _ = std::fs::remove_dir_all(&folder);
    })
    .await;
}

/// On a deployed server every request's peer is the proxy, so the visitor
/// is Cloudflare's header: one who emptied a bucket is refused, the next
/// one still served.
#[tokio::test]
#[serial]
async fn each_visitor_behind_the_proxy_has_a_bucket() {
    request::<App, _, _>(|_request, ctx| async move {
        let folder =
            std::env::temp_dir().join(format!("starter-files-visitors-{}", std::process::id()));
        let mut ctx = ctx.clone();
        ctx.config.server.middlewares.remote_ip = Some(RemoteIpMiddleware {
            enable: true,
            source: ClientIpSource::CfConnectingIp,
        });
        let server = site_over(&ctx, &folder, true);
        let ask = |visitor: &'static str| {
            server
                .get("/hello.txt")
                .add_header(VISITOR, visitor)
                .into_future()
        };

        for at in 0..BURST {
            assert_eq!(ask("203.0.113.9").await.status_code(), 200, "file {at}");
        }
        assert_eq!(ask("203.0.113.9").await.status_code(), 429, "emptied");
        assert_eq!(ask("203.0.113.10").await.status_code(), 200, "the next");
        let _ = std::fs::remove_dir_all(&folder);
    })
    .await;
}

/// The year's cache only on a file's own answers (200, 206 and 304): never
/// on a folder's redirect, which a cache between would otherwise keep a
/// year, nor on a post, a miss whether the file is there or not.
#[tokio::test]
#[serial]
async fn only_a_files_answer_is_cached_a_year() {
    request::<App, _, _>(|_request, ctx| async move {
        let folder =
            std::env::temp_dir().join(format!("starter-files-cached-{}", std::process::id()));
        let server = site_over(&ctx, &folder, false);

        let file = server.get("/hello.txt").await;
        assert_eq!(file.status_code(), 200);
        assert_eq!(file.header("cache-control"), CACHED);
        let part = server
            .get("/hello.txt")
            .add_header("range", "bytes=0-1")
            .await;
        assert_eq!(part.status_code(), 206);
        assert_eq!(part.header("cache-control"), CACHED);
        let same = server
            .get("/hello.txt")
            .add_header("if-modified-since", file.header("last-modified"))
            .await;
        assert_eq!(same.status_code(), 304);
        assert_eq!(same.header("cache-control"), CACHED);

        for path in ["/hello.txt", "/made-up"] {
            let post = server.post(path).await;
            assert_eq!(post.status_code(), 404, "POST {path}");
            assert_eq!(post.header("cache-control"), "no-store", "POST {path}");
        }
        let folder_redirect = server.get("/sub").await;
        assert_eq!(folder_redirect.status_code(), 307);
        assert!(
            folder_redirect.maybe_header("cache-control").is_none(),
            "a redirect cached: {:?}",
            folder_redirect.maybe_header("cache-control")
        );
        let _ = std::fs::remove_dir_all(&folder);
    })
    .await;
}

//! The static files as a deployed config serves them
//! (src/controllers/not_found.rs, `Site`): the configured `Cache-Control`
//! on a file, and the files' own bucket (`settings.file_rate_limit`), its
//! 429 never cached. The test environment serves no files and keeps the
//! bucket off, so both are switched on here over a folder of the test's own.

use std::{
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
        static_assets::{FolderConfig, StaticAssets},
    },
    testing::prelude::*,
};
use serial_test::serial;

/// A year, as production's `static.cache_control` says.
const CACHED: &str = "public, max-age=31536000, immutable";

/// The files' bucket here: three at once, one more every 100 ms.
const BURST: u32 = 3;

/// The site over `folder` (a `hello.txt` and a `sub/` folder in it), cached
/// as production is, its files' bucket on where `bucket` says.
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
    settings.file_rate_limit.per_millisecond = 100;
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

        tokio::time::sleep(std::time::Duration::from_millis(150)).await;
        assert_eq!(
            server.get("/hello.txt").await.status_code(),
            200,
            "a token back"
        );
        let _ = std::fs::remove_dir_all(&folder);
    })
    .await;
}

/// The year's cache only on a file's own answers (200, 206 and 304): never
/// on a wrong method's 405 or a folder's redirect, which a cache between
/// would otherwise keep a year.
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

        let wrong_method = server.post("/hello.txt").await;
        assert_eq!(wrong_method.status_code(), 405);
        assert!(
            wrong_method.maybe_header("cache-control").is_none(),
            "a 405 cached: {:?}",
            wrong_method.maybe_header("cache-control")
        );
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

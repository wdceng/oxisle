//! The migrations on a database with rows in it: every other test starts on
//! an empty one, where one that rewrites rows has nothing to get wrong. A
//! migration that rewrites or drops a column gets a test here, its rows
//! written before it and read after.

use app::{models::sessions::Session, secret};
use chrono::{Duration, Utc};
use migration::{Migrator, MigratorTrait};
use sea_orm::{ConnectOptions, Database, DatabaseConnection};
use sqlx::SqlitePool;

/// How many migrations come before `name`'s.
fn before(name: &str) -> u32 {
    let at = Migrator::migrations()
        .iter()
        .position(|migration| migration.name() == name)
        .unwrap_or_else(|| panic!("no migration {name}"));
    u32::try_from(at).expect("few")
}

/// A database of the test's own, in memory: one connection, or each would
/// open another.
async fn empty() -> DatabaseConnection {
    let mut options = ConnectOptions::new("sqlite::memory:");
    options.max_connections(1);
    Database::connect(options).await.expect("a database")
}

/// The tables, indexes and their SQL, the migrations' own list aside.
async fn schema(pool: &SqlitePool) -> Vec<(String, Option<String>)> {
    sqlx::query_as(
        "SELECT name, sql FROM sqlite_master
         WHERE name NOT LIKE 'seaql_%' AND name NOT LIKE 'sqlite_%' ORDER BY name",
    )
    .fetch_all(pool)
    .await
    .expect("the schema")
}

/// A session opened before `session_browsers` stays open after it, seen
/// and proven at its sign-in, never at the column's 1970.
#[tokio::test]
async fn a_session_open_before_its_browser_was_kept_counts_from_its_sign_in() {
    let db = empty().await;
    let pool = db.get_sqlite_connection_pool();
    Migrator::up(&db, Some(before("m20261104_120000_session_browsers")))
        .await
        .expect("the schema before it");
    let kept = secret::fresh();
    sqlx::query(
        "INSERT INTO users (id, pid, email, password, api_key, name)
         VALUES (1, 'a-pid', 'kept@example.com', 'a-hash', 'a-key', 'Kept')",
    )
    .execute(pool)
    .await
    .expect("a user");
    // Its times bound, so written as the app writes them.
    let opened = Utc::now() - Duration::hours(2);
    sqlx::query(
        "INSERT INTO sessions (user_id, token_hash, expires_at, created_at)
         VALUES (1, ?, ?, ?)",
    )
    .bind(secret::digest(&kept))
    .bind(opened + Duration::hours(12))
    .bind(opened)
    .execute(pool)
    .await
    .expect("a session");

    Migrator::up(&db, None).await.expect("the rest");
    let session = Session::find(pool, &kept)
        .await
        .expect("read")
        .expect("still open");
    assert_eq!(
        (session.seen_at, session.proven_at),
        (opened, opened),
        "from its sign-in"
    );
    assert!(!session.proven(), "two hours ago proves nothing now");
}

/// Every migration's way back undoes it: down to nothing, and up again to
/// the same schema.
#[tokio::test]
async fn the_migrations_go_down_and_up_again() {
    let db = empty().await;
    let pool = db.get_sqlite_connection_pool();
    Migrator::up(&db, None).await.expect("up");
    let first = schema(pool).await;
    assert!(!first.is_empty());
    Migrator::down(&db, None).await.expect("down");
    assert_eq!(schema(pool).await, [], "left behind");
    Migrator::up(&db, None).await.expect("up again");
    assert_eq!(schema(pool).await, first);
}

/// `.sqlx/`, the schema every build without a database reads
/// (`SQLX_OFFLINE`), against the migrations: a column they renamed or made
/// `NULL` with no `cargo sqlx prepare` after would build, and fail at the
/// first request.
#[tokio::test]
async fn the_sqlx_cache_says_what_the_migrations_make() {
    use sqlx::{AssertSqlSafe, Executor, SqlSafeStr};

    let db = empty().await;
    let pool = db.get_sqlite_connection_pool();
    Migrator::up(&db, None).await.expect("up");
    let mut read = 0;
    for file in std::fs::read_dir(".sqlx").expect(".sqlx") {
        let path = file.expect("a file").path();
        let text = std::fs::read_to_string(&path).expect("read");
        let cached: serde_json::Value = serde_json::from_str(&text).expect("JSON");
        let query = cached["query"].as_str().expect("its SQL").to_owned();
        let described = pool
            .describe(AssertSqlSafe(query).into_sql_str())
            .await
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        assert_eq!(
            serde_json::to_value(&described).expect("JSON"),
            cached["describe"],
            "{}: stale, refresh it with `cargo sqlx prepare` (docs/development.md)",
            path.display()
        );
        read += 1;
    }
    assert!(read > 0, "no query in .sqlx/");
}

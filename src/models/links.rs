//! The links mailed to an account, to the reset page and the verify page:
//! a new one at most once in [`LINK_MAIL_MINUTES`], its token in the mail
//! alone, its digest and its time in the user's row; and what becomes of
//! one whose mail did not go. Who a link belongs to is the user's own
//! (src/models/users.rs), what a reset link sets the session's
//! (`Session::set_password`).

use chrono::{Duration, offset::Local};
use sea_orm::prelude::DateTimeWithTimeZone;
use sqlx::SqlitePool;

use super::_entities::users::Model;
use crate::secret;

/// A new reset or verification link at most once in this many minutes an
/// account ([`Model::link_mailed_lately`]), so whoever knows the address
/// can't fill the inbox, and a link stays the one that works that long. A
/// reset link lasts no longer, so a live one is never replaced; a
/// verification link lasts a day, so a new one asked for after these
/// minutes takes its place (docs/security.md, "Accepted risks").
pub const LINK_MAIL_MINUTES: i64 = 30;

/// The same after a mail cut before its server answered
/// ([`Model::shorten_link`]): it may have arrived or not, so its link works
/// this long, and a new one waits no longer.
pub const CUT_LINK_MINUTES: i64 = 10;

/// A mailed link's kind ([`Model::renew_link`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Link {
    /// The forgot page's, to the reset page.
    Reset,
    /// The welcome mail's, to the verify page.
    Verification,
}

/// A fresh token for a mailed link, and what the row keeps of it: its
/// digest (src/secret.rs), as for a session, so a copy of the database
/// opens no link.
pub(super) fn link_token() -> (String, String) {
    let token = secret::fresh();
    let digest = secret::digest(&token);
    (token, digest)
}

impl Model {
    /// Whether a link of this kind went to the account within
    /// [`LINK_MAIL_MINUTES`], `sent_at` its column
    /// (`reset_sent_at`, `email_verification_sent_at`): then no new one.
    #[must_use]
    pub fn link_mailed_lately(sent_at: Option<DateTimeWithTimeZone>) -> bool {
        sent_at.is_some_and(|sent_at| sent_at + Duration::minutes(LINK_MAIL_MINUTES) > Local::now())
    }

    /// A new link of kind `link` for account `id`, its token for the mail
    /// (the row keeps its digest, [`link_token`]); none while one mailed
    /// within [`LINK_MAIL_MINUTES`] stands, decided by the database in the
    /// one write, so of two posts at once one mails. The pages' one way to
    /// a new link.
    ///
    /// # Errors
    /// The database refused the write.
    pub async fn renew_link(
        pool: &SqlitePool,
        id: i64,
        link: Link,
    ) -> sqlx::Result<Option<String>> {
        let (token, digest) = link_token();
        let now: DateTimeWithTimeZone = Local::now().into();
        let before = now - Duration::minutes(LINK_MAIL_MINUTES);
        let renewed = match link {
            Link::Reset => sqlx::query!(
                "UPDATE users SET reset_token = ?, reset_sent_at = ?
                 WHERE id = ? AND (reset_sent_at IS NULL
                   OR unixepoch(reset_sent_at, 'subsec') <= unixepoch(?, 'subsec'))",
                digest,
                now,
                id,
                before,
            )
            .execute(pool)
            .await?
            .rows_affected(),
            Link::Verification => sqlx::query!(
                "UPDATE users SET email_verification_token = ?, email_verification_sent_at = ?
                 WHERE id = ? AND (email_verification_sent_at IS NULL
                   OR unixepoch(email_verification_sent_at, 'subsec') <= unixepoch(?, 'subsec'))",
                digest,
                now,
                id,
                before,
            )
            .execute(pool)
            .await?
            .rows_affected(),
        };
        Ok((renewed > 0).then_some(token))
    }

    /// The link of kind `link` whose `token` went into a mail cut before its
    /// server answered: its time moved back, so [`CUT_LINK_MINUTES`] are
    /// left of [`LINK_MAIL_MINUTES`]. Taken back whole, a mail delivered all
    /// the same would carry a dead link, and one after another could be
    /// asked for. A newer link, or one used meanwhile, stays as it is.
    ///
    /// # Errors
    /// The database refused the write.
    pub async fn shorten_link(
        pool: &SqlitePool,
        id: i64,
        link: Link,
        token: &str,
    ) -> sqlx::Result<()> {
        let digest = secret::digest(token);
        let now: DateTimeWithTimeZone = Local::now().into();
        let sent_at = now - Duration::minutes(LINK_MAIL_MINUTES - CUT_LINK_MINUTES);
        match link {
            Link::Reset => {
                sqlx::query!(
                    "UPDATE users SET reset_sent_at = ? WHERE id = ? AND reset_token = ?",
                    sent_at,
                    id,
                    digest,
                )
                .execute(pool)
                .await?
            }
            Link::Verification => {
                sqlx::query!(
                    "UPDATE users SET email_verification_sent_at = ?
                     WHERE id = ? AND email_verification_token = ?",
                    sent_at,
                    id,
                    digest,
                )
                .execute(pool)
                .await?
            }
        };
        Ok(())
    }

    /// The link of kind `link` whose `token` went into a mail that was not
    /// sent, taken back with its time, so a new one can be asked for at
    /// once, not in [`LINK_MAIL_MINUTES`]. A newer link, or one used
    /// meanwhile, stays as it is: the row must still hold this token's
    /// digest.
    ///
    /// # Errors
    /// The database refused the write.
    pub async fn take_back_link(
        pool: &SqlitePool,
        id: i64,
        link: Link,
        token: &str,
    ) -> sqlx::Result<()> {
        let digest = secret::digest(token);
        match link {
            Link::Reset => {
                sqlx::query!(
                    "UPDATE users SET reset_token = NULL, reset_sent_at = NULL
                     WHERE id = ? AND reset_token = ?",
                    id,
                    digest,
                )
                .execute(pool)
                .await?
            }
            Link::Verification => {
                sqlx::query!(
                    "UPDATE users SET email_verification_token = NULL,
                       email_verification_sent_at = NULL
                     WHERE id = ? AND email_verification_token = ?",
                    id,
                    digest,
                )
                .execute(pool)
                .await?
            }
        };
        Ok(())
    }
}

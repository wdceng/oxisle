//! The app's links that leave it, on the apps' side: a page's move to a
//! scheme the app hands to nobody, a new tab's link handed to the phone,
//! and the app brought back from the app a link opened. Their tests:
//! e2e/tests/app.rs and app_ios.rs.

use std::time::Duration;

use thirtyfour::prelude::{WebDriverError, WebDriverResult};

use super::app_package;
use crate::{Page, device_ios};

/// Addresses the app hands to nobody, a page's move to each staying in
/// place: another app's intent, a file, a share (as an islands app on this
/// stack tries them).
const NOWHERE: [&str; 3] = [
    "intent://example.com/#Intent;scheme=https;package=com.android.chrome;end",
    "file:///etc/hosts",
    "smb://example.com/share",
];

impl Page {
    /// The page sent to a scheme the app hands to nobody stays where it
    /// was (src-tauri/src/lib.rs, `destination`): each of [`NOWHERE`] by the
    /// page's own move, the app in front three seconds on, on the home page
    /// as it was, no other app opened. Both apps' test.
    pub async fn app_opens_no_other_scheme(&self) -> WebDriverResult<()> {
        self.app_arrives("/").await?;
        self.mark().await?;
        for url in NOWHERE {
            self.app_follows_out(&format!("location.href = {url:?}"))
                .await?;
            tokio::time::sleep(Duration::from_secs(3)).await;
            self.app_still_home(&format!("the page sent to {url}"))
                .await?;
        }
        Ok(())
    }

    /// The app in front within 10 s, on the home page marked before
    /// ([`Page::mark`]), or the error says where it is, after `after`.
    async fn app_still_home(&self, after: &str) -> WebDriverResult<()> {
        let app = app_package();
        self.until_on_top("the app", |top| top == app, Duration::from_secs(10))
            .await
            .map_err(|e| WebDriverError::FatalError(format!("{after}: {e}")))?;
        let at = self
            .eval("return [location.origin + location.pathname, window.__e2eMark === true]")
            .await?;
        if at != serde_json::json!([self.url("/"), true]) {
            return Err(WebDriverError::FatalError(format!(
                "{after}: the page at {at}, wanted the home page as it was"
            )));
        }
        Ok(())
    }

    /// A new tab's link to another site (`target="_blank"`), added to the
    /// home page, which marks it (the site has none of its own,
    /// `no_page_opens_a_new_tab`), tapped as a finger does: another app in
    /// front, then the app woken on the same document. A finger's tap, as a
    /// person's: a new window asks for one.
    pub async fn app_hands_a_new_tab_to_the_phone(&self) -> WebDriverResult<()> {
        const LINK: &str = "#e2e-new-tab";
        self.app_arrives("/").await?;
        self.eval(&format!(
            "{}
             const a = document.createElement('a');
             a.href = 'https://example.com/'; a.target = '_blank';
             a.id = 'e2e-new-tab'; a.textContent = 'e2e new tab';
             a.style.display = 'block'; a.style.padding = '16px';
             document.querySelector('main').prepend(a);
             toMiddle(a);
             return true",
            crate::TO_MIDDLE
        ))
        .await?;
        self.mark().await?;
        if self.browser.is_ios_app() {
            self.app_finger_on(&format!("document.querySelector({LINK:?})"))
                .await?;
        } else {
            self.press(LINK).await?;
        }
        let app = app_package();
        self.until_on_top(
            "another app",
            |top| !top.is_empty() && top != app,
            Duration::from_secs(15),
        )
        .await?;
        // The other app's own first screens let open before the app is
        // woken: they came a moment after the hand-over and stood over it.
        tokio::time::sleep(Duration::from_secs(2)).await;
        self.app_back().await?;
        self.until_on_top("the app", |top| top == app, Duration::from_secs(10))
            .await?;
        self.app_arrives("/").await?;
        if !self.in_place().await? {
            return Err(WebDriverError::FatalError(
                "the home page loaded again after the new tab's link".to_owned(),
            ));
        }
        Ok(())
    }

    /// A finger's tap at the centre of `element`, a script's expression, on
    /// the iOS app's native side, so the webview takes it as a person's (a
    /// new window asks for one); the session left on the native side.
    async fn app_finger_on(&self, element: &str) -> WebDriverResult<()> {
        let centre = self
            .eval(&format!(
                "const r = ({element}).getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2]"
            ))
            .await?;
        match (centre[0].as_f64(), centre[1].as_f64()) {
            (Some(x), Some(y)) => device_ios::tap_at(self, x, y).await,
            _ => Err(WebDriverError::FatalError(format!(
                "the centre of {element}: {centre}"
            ))),
        }
    }

    /// The app brought back in front on Android, as its icon does, `other`
    /// (the app a link opened) stopped first: Back in another app may stay
    /// there (a mail's draft, a conversation's list), where `src-tauri/`'s
    /// `singleTask` activity comes back on the same document.
    pub async fn app_brought_back_from(&self, other: &str) -> WebDriverResult<()> {
        let app = app_package();
        if !other.is_empty() && other != app {
            self.on_device(&["shell", "am", "force-stop", other])
                .await?;
        }
        let activity = format!("{app}/.MainActivity");
        self.on_device(&["shell", "am", "start", "-n", &activity])
            .await
            .map(drop)
    }
}

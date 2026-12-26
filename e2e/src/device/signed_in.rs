//! A person's sign-in kept through the app's end, on the apps' side: signed
//! in and sent to the home screen in one session, still signed in after a
//! new start in the next, then signed out. Their tests: e2e/tests/app.rs
//! and app_ios.rs.

use std::time::Duration;

use thirtyfour::prelude::{WebDriverError, WebDriverResult};

use super::app_package;
use crate::{Page, accounts::PASSWORD, device_ios};

impl Page {
    /// Signed up and in as `email`, then the app sent to the home screen,
    /// as a person leaves it: the cookies are on disk from there on
    /// (MainActivity's `onStop`), before the next start ends its process.
    /// Its cookies dropped first, should a test that failed have left the
    /// app signed in.
    pub async fn app_signs_in_and_goes_home(&self, email: &str) -> WebDriverResult<()> {
        self.app_arrives("/").await?;
        self.driver.delete_all_cookies().await?;
        self.sign_up("Ana", email).await?;
        self.sign_in(email, PASSWORD).await?;
        self.app_sent_home().await
    }

    /// The app, started anew, still signed in as `email`: its account page
    /// opens, where a visitor's leads to the sign-in, and names the address.
    pub async fn app_still_signed_in(&self, email: &str) -> WebDriverResult<()> {
        self.app_arrives("/").await?;
        self.open("/account")
            .await
            .map_err(|e| WebDriverError::FatalError(format!("signed out by the app's end: {e}")))?;
        if self.says(email).await? {
            Ok(())
        } else {
            Err(WebDriverError::FatalError(format!(
                "the account page after the app's end, not {email}'s"
            )))
        }
    }

    /// Signed out by the account page's button, so the lane's next test
    /// starts as nobody: the app keeps its cookies between two.
    pub async fn app_signs_out(&self) -> WebDriverResult<()> {
        self.press("form[action='/logout'] button[type=submit]")
            .await?;
        self.until(
            "signed out, the sign-in page",
            "return location.pathname === '/login'",
        )
        .await
    }

    /// The app sent to the background by the phone's Home, another app (the
    /// home screen) in front within 20 s, then the moment Android takes to
    /// tell the app it is out of sight (`onStop`).
    async fn app_sent_home(&self) -> WebDriverResult<()> {
        if self.browser.is_ios_app() {
            device_ios::home(self).await?;
        } else {
            self.on_device(&["shell", "input", "keyevent", "KEYCODE_HOME"])
                .await?;
        }
        let app = app_package();
        self.until_on_top(
            "the home screen",
            |top| !top.is_empty() && top != app,
            Duration::from_secs(20),
        )
        .await?;
        tokio::time::sleep(Duration::from_secs(3)).await;
        Ok(())
    }
}

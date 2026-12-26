//! What the phone draws over the app: its status bar and its camera, which
//! the page keeps clear of, and the look the app's window asks for the
//! system's icons and buttons. Their tests: e2e/tests/app.rs and
//! app_ios.rs.

use std::time::Duration;

use thirtyfour::prelude::{WebDriverError, WebDriverResult};

use super::app_package;
use crate::Page;

/// The system's parts over the app whose look its window asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SystemPart {
    /// The clock and the icons at the top.
    StatusIcons,
    /// The buttons at the foot.
    Buttons,
}

impl SystemPart {
    /// Android's flag for the part's day look
    /// (`WindowInsetsController.APPEARANCE_LIGHT_…`), its bit and its name.
    const fn flag(self) -> (u32, &'static str) {
        match self {
            Self::StatusIcons => (1 << 3, "LIGHT_STATUS_BARS"),
            Self::Buttons => (1 << 4, "LIGHT_NAVIGATION_BARS"),
        }
    }
}

impl Page {
    /// Whether the app's window asks for `part` of the system's in its day
    /// look, dark on light (`dumpsys window`'s `apr`).
    pub async fn day_look(&self, part: SystemPart) -> WebDriverResult<bool> {
        let dump = self
            .on_device(&["shell", "dumpsys", "window", "windows"])
            .await?;
        lit(&dump, &app_package(), part)
            .ok_or_else(|| WebDriverError::RequestFailed("the app's window not in dumpsys".into()))
    }

    /// The home page's header clear of the status bar the app draws under,
    /// whose room the page has as `--safe-area-top`: the room more than
    /// none, the header's sign-in link below it. Both apps' test.
    pub async fn app_clear_of_the_bars(&self) -> WebDriverResult<()> {
        const ROOM: &str = "const room = parseFloat(getComputedStyle(document.documentElement)
                 .getPropertyValue('--safe-area-top')) || 0;
             const top = document.querySelector('header a').getBoundingClientRect().top;";
        self.app_arrives("/").await?;
        self.until_saying(
            "the header's link below the status bar's room",
            &format!("{ROOM} return room > 0 && top >= room - 1"),
            Some(&format!("{ROOM} return {{ room, top }}")),
            Duration::from_secs(5),
        )
        .await
    }

    /// A phone turned on its side: the page keeps clear of the camera's
    /// side, whose room it has as `--safe-area-left` or `-right`: one of the
    /// two more than none, and `<main>`'s text inside both. Android's test:
    /// the iPhone app's window keeps its upright insets as it turns
    /// (docs/development.md, "The app").
    pub async fn app_clear_of_the_camera(&self) -> WebDriverResult<()> {
        const SIDES: &str = "const html = getComputedStyle(document.documentElement);
             const main = getComputedStyle(document.querySelector('main'));
             const room = side => parseFloat(html.getPropertyValue(`--safe-area-${side}`)) || 0;
             const sides = [[room('left'), parseFloat(main.paddingLeft)],
                            [room('right'), parseFloat(main.paddingRight)]];";
        self.until_saying(
            "the page's text clear of the camera's side",
            &format!(
                "{SIDES} return innerWidth > innerHeight && sides.some(([room]) => room > 0)
                     && sides.every(([room, kept]) => kept >= room - 1)"
            ),
            Some(&format!(
                "{SIDES} return {{ sides, page: [innerWidth, innerHeight],
                                   angle: screen.orientation?.angle ?? null }}"
            )),
            Duration::from_secs(10),
        )
        .await
    }
}

/// Whether `app`'s main window in `dump` asks for `part` in its day look:
/// its `apr`, a hex number or the flags' names by Android's version, none
/// printed where it asks for nothing. None where the window isn't there.
fn lit(dump: &str, app: &str, part: SystemPart) -> Option<bool> {
    let (bit, name) = part.flag();
    let window = dump
        .split("  Window #")
        .find(|window| window.contains(&format!("{app}/{app}.MainActivity")))?;
    let Some(apr) = window.split("apr=").nth(1) else {
        return Some(false);
    };
    let apr = apr.lines().next().unwrap_or_default();
    let number = apr.split_whitespace().next().unwrap_or_default();
    Some(match u32::from_str_radix(number, 16) {
        Ok(flags) => flags & bit != 0,
        Err(_) => apr.contains(name),
    })
}

#[cfg(test)]
mod tests {
    use super::{
        SystemPart::{Buttons, StatusIcons},
        lit,
    };

    /// The buttons' and the status icons' look read from the app's window
    /// alone, each by its own flag, as a number or by the flags' names, none
    /// for nothing.
    #[test]
    fn the_systems_look_is_the_apps_windows() {
        let app = "com.example.app";
        let other = "  Window #3 Window{1 u0 other/other.Main}:\n    mAttrs={ fl=1\n      apr=18\n";
        let numbered = format!(
            "  Window #9 Window{{2 u0 {app}/{app}.MainActivity}}:\n    mAttrs={{ fl=1\n      apr=18\n      bhv=1\n"
        );
        let named = format!(
            "  Window #9 Window{{2 u0 {app}/{app}.MainActivity}}:\n      apr=LIGHT_STATUS_BARS|LIGHT_NAVIGATION_BARS\n"
        );
        let dark = format!("  Window #9 Window{{2 u0 {app}/{app}.MainActivity}}:\n      apr=8\n");
        let none = format!("  Window #9 Window{{2 u0 {app}/{app}.MainActivity}}:\n      bhv=1\n");
        assert_eq!(lit(other, app, Buttons), None);
        for part in [Buttons, StatusIcons] {
            let beside = format!("{other}{numbered}");
            assert_eq!(lit(&beside, app, part), Some(true), "{part:?}");
            assert_eq!(lit(&named, app, part), Some(true), "{part:?}");
            assert_eq!(lit(&none, app, part), Some(false), "{part:?}");
        }
        assert_eq!(lit(&dark, app, Buttons), Some(false));
        assert_eq!(lit(&dark, app, StatusIcons), Some(true));
    }
}

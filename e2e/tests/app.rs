//! The Android app's own tests, the app lane's alone (`cargo xtask lane app-android-17`):
//! what the app does that no browser lane sees, its start page handing
//! over to the site, a call's, a mail's, a text's and another site's link
//! each leaving the app for its own app on the phone
//! while the app stays on its page (src-tauri/src/lib.rs, `destination`),
//! the system's buttons through a day-night switch, one page left after a
//! display-size change, the page kept through the text's size, Bold
//! text and a turn, the renderer's crash survived, the start page's "Try
//! again", a new tab's link and a scheme opening nothing, the header clear
//! of the status bar, a sign-in kept through the app's end, the picture
//! field's picker, a move the network lost, and Back: the page
//! before, then the app to the background. Each starts the app afresh, one
//! of them offline, and attaches to its webview; the system's side through
//! adb (e2e/src/device.rs). Skipped in every
//! other lane. As an islands app on this stack tests its own.

use std::time::{Duration, Instant};

use app_e2e::{
    NOT_LOADED_SHOWN, Page, RESET, SystemPart, WebDriverError, WebDriverResult, app_package,
    app_started, browse_app, browse_app_offline, mailbox,
};

/// The app started over the last green build and fresh before the tests
/// (shared CI's app lane): no crash on either path, an update or a first launch.
#[test]
fn the_app_starts_over_its_last_build_and_fresh() {
    if let Err(said) = app_started() {
        panic!("{said}");
    }
}

/// The app opened from the home screen: its start page, then the site's
/// home page within a minute, in the app (Tauri's `isTauri` on every page
/// it shows, the iOS app's check too).
#[tokio::test]
async fn the_app_opens_the_site_from_its_start_page() {
    browse_app(|page| async move {
        page.app_arrives("/").await?;
        let inside = page.eval("return window.isTauri === true").await?;
        assert_eq!(inside, true, "the site inside the app's webview");
        let mark = page
            .eval("return document.documentElement.dataset.app ?? null")
            .await?;
        assert_eq!(
            mark, "android",
            "the page drawn as Android's app (`data-app`)"
        );
        Ok(())
    })
    .await;
}

/// Opened with no network, the start page says so, and goes on to the site
/// once the network is back (src-tauri/offline/index.html): the app started
/// with the device's airplane mode on and the lane's own way to the site cut
/// (its `adb reverse`, which airplane mode leaves up), as a person opens it
/// with no signal. "No internet", not "not reachable", needs the webview to
/// follow the network (the manifest's `ACCESS_NETWORK_STATE`).
#[tokio::test]
async fn the_start_page_says_no_internet_and_goes_on_once_its_back() {
    browse_app_offline(|page| async move {
        page.until_within(
            "the start page saying no internet",
            "const problem = document.getElementById('problem');
             return !!problem && !problem.hidden
                 && document.getElementById('problem-title').textContent === 'No internet connection'",
            Duration::from_secs(30),
        )
        .await?;
        page.app_online().await?;
        page.app_arrives("/").await
    })
    .await;
}

/// A page's whole load that fails, the network gone, brings the start page
/// back (`RenderGuard.kt`), never the webview's own error page, which has no
/// way on: it says why, and goes on to the site once the network is back.
#[tokio::test]
async fn a_load_lost_to_the_network_comes_back_through_the_start_page() {
    browse_app(|page| async move {
        page.app_arrives("/").await?;
        let _back = page.app_cut_off().await?;
        page.app_follows_out("location.href = '/login'").await?;
        page.until_within(
            "the start page saying no internet",
            "const problem = document.getElementById('problem');
             return !!problem && !problem.hidden
                 && document.getElementById('problem-title').textContent === 'No internet connection'",
            Duration::from_secs(30),
        )
        .await?;
        page.app_online().await?;
        page.app_arrives("/").await
    })
    .await;
}

/// Another site's link goes to the system, Android's browser on top, and
/// the app stays on its page: Back brings the app back on the same
/// document, marked before, never a new start, which would show "/" too
/// (src/lib.rs, `destination`).
#[tokio::test]
async fn another_sites_link_goes_to_the_system_and_the_app_stays() {
    browse_app(|page| async move {
        page.app_arrives("/").await?;
        page.add_link("https://example.com/").await?;
        page.mark().await?;
        page.press("#e2e-link").await?;
        let app = app_package();
        let browser = page
            .until_on_top(
                "another app",
                |top| !top.is_empty() && top != app,
                Duration::from_secs(45),
            )
            .await?;
        assert!(
            browser.contains("chrome") || browser.contains("browser"),
            "a browser on top: {browser}"
        );
        page.app_back().await?;
        page.until_on_top("the app", |top| top == app, Duration::from_secs(20))
            .await?;
        assert_eq!(
            page.path().await?,
            "/",
            "the app still on the page the link was on"
        );
        assert!(
            page.in_place().await?,
            "the app still on the document the link was on, not started again"
        );
        Ok(())
    })
    .await;
}

/// A call's link opens the phone's dialer, the app kept on its page
/// (src-tauri/src/lib.rs, `SYSTEM_SCHEMES`).
#[tokio::test]
async fn a_calls_link_opens_the_dialer_and_the_app_stays() {
    opens_its_app("tel:+15550100", "com.google.android.dialer").await;
}

/// A mail's link opens the phone's mail app, the app kept on its page.
#[tokio::test]
async fn a_mails_link_opens_the_mail_app_and_the_app_stays() {
    opens_its_app("mailto:hello@example.com", "com.google.android.gm").await;
}

/// A text's link opens the phone's messages, the app kept on its page.
#[tokio::test]
async fn a_texts_link_opens_messages_and_the_app_stays() {
    opens_its_app("sms:+15550100", "com.google.android.apps.messaging").await;
}

/// A link to `href` on the home page, tapped: `package`, the Play image's
/// own app for it, on top within 45 s (Chrome's or the dialer's first
/// start on a fresh, software-drawn emulator took over 20); then that app
/// stopped and the app brought back, on the same document.
async fn opens_its_app(href: &'static str, package: &'static str) {
    browse_app(|page| async move {
        page.app_arrives("/").await?;
        page.add_link(href).await?;
        page.mark().await?;
        page.press("#e2e-link").await?;
        let app = app_package();
        let top = page
            .until_on_top(package, |top| top == package, Duration::from_secs(45))
            .await?;
        page.app_brought_back_from(&top).await?;
        page.until_on_top("the app", |top| top == app, Duration::from_secs(20))
            .await?;
        assert_eq!(
            page.path().await?,
            "/",
            "the app still on the page the {href} link was on"
        );
        assert!(
            page.in_place().await?,
            "the app still on the document the {href} link was on, not started again"
        );
        Ok(())
    })
    .await;
}

/// Android's Back in the app: the page before, through Tauri's own Back
/// (`AppPlugin`, on androidx's dispatcher while the page can go back), then,
/// with no page left, the app to the background (the system's own callback
/// on Android 16 and up, `MainActivity.toBackground` before), the same process
/// still there a few seconds later: a finished activity's end
/// (`onDestroy`) comes only after the launcher is on top. The path androidx
/// rebuilt on its NavigationEvent in activity 1.12.
#[tokio::test]
async fn back_goes_to_the_page_before_then_the_app_to_the_background() {
    browse_app(|page| async move {
        page.app_arrives("/").await?;
        page.add_link(RESET).await?;
        page.move_to("#e2e-link", RESET).await?;
        page.system_back().await?;
        page.until(
            "Back to the page before",
            "return location.pathname === '/'",
        )
        .await?;
        let app = app_package();
        assert_eq!(page.on_top().await?, app, "the app still on top");
        let pid = page.app_pid().await?;
        assert!(pid.is_some(), "the app's process before the last Back");
        page.system_back().await?;
        page.until_on_top(
            "another app than this one",
            |top| !top.is_empty() && top != app,
            Duration::from_secs(20),
        )
        .await?;
        tokio::time::sleep(Duration::from_secs(3)).await;
        assert_eq!(page.app_pid().await?, pid, "the app ended, not sent back");
        Ok(())
    })
    .await;
}

/// A change of the display size remakes the activity, and the old
/// activity's page goes with it (MainActivity's `onDestroy`; tauri #16668:
/// a page left behind, hidden and running, at every change). Larger, then
/// back to Android's own size, one page after each, Back still going to the
/// page before; Android's own size whatever happened.
#[tokio::test]
async fn a_display_size_change_leaves_one_page() {
    browse_app(|page| async move {
        settled(&page).await?;
        page.app_arrives("/").await?;
        let changed = async {
            page.display_size(Some("520")).await?;
            one_page_shown(&page, "the display larger").await
        }
        .await;
        let restored = page.display_size(None).await;
        changed?;
        restored?;
        one_page_shown(&page, "the display back").await?;
        // Tauri's own Back went with the first activity: the remade one's
        // still goes to the page before (`MainActivity.pageBack`).
        page.app_arrives("/").await?;
        page.add_link(RESET).await?;
        page.move_to("#e2e-link", RESET).await?;
        page.system_back().await?;
        page.until(
            "Back to the page before, the activity remade",
            "return location.pathname === '/'",
        )
        .await
    })
    .await;
}

/// A line of text's height on the page, as a script's expression: a word of
/// its own put on the page and taken off, so every page has one.
const TEXT_LINE: &str = "(() => {
    const line = document.createElement('span');
    line.textContent = 'Ag';
    document.body.append(line);
    const height = line.getBoundingClientRect().height;
    line.remove();
    return height;
})()";

/// A change of the system's text size keeps the page and follows it (the
/// manifest's `fontScale`, MainActivity's `onConfigurationChanged` setting
/// the webview's text zoom): larger, then back to Android's own, and after
/// each the same process and page, a line of text taller, then its own
/// height again. Android's own size whatever happened.
#[tokio::test]
async fn a_text_size_change_keeps_the_page() {
    browse_app(|page| async move {
        settled(&page).await?;
        page.app_arrives("/").await?;
        page.mark().await?;
        let pid = page.app_pid().await?;
        let plain = page.eval(&format!("return {TEXT_LINE}")).await?;
        let plain = plain.as_f64().unwrap_or_default();
        let larger = async {
            page.font_scale("1.3").await?;
            let grown = format!("height > {plain} + 1");
            kept_in_place(&page, "the text larger", pid.as_deref(), &grown).await
        }
        .await;
        let restored = page.font_scale("1.0").await;
        larger?;
        restored?;
        let back = format!("Math.abs(height - {plain}) < 0.5");
        kept_in_place(&page, "the text back", pid.as_deref(), &back).await
    })
    .await;
}

/// The page's text bolder: the app's mark on `<html>` and the body's
/// weight stepped (style/tailwind.css), as a script's expression.
const BOLDER: &str = "document.documentElement.hasAttribute('data-bold-text')
    && getComputedStyle(document.body).fontWeight === '600'";

/// A change of the system's Bold text keeps the page and follows it (the
/// manifest's `fontWeightAdjustment`; the webview never reads it, so
/// MainActivity marks the page and puts the word on its user agent): on,
/// the same process and page, bolder; a reload bolder too, the server's
/// mark from the word; off, the same process and page, plain again. Off
/// whatever happened.
#[tokio::test]
async fn a_bold_text_change_keeps_the_page() {
    browse_app(|page| async move {
        settled(&page).await?;
        page.app_arrives("/").await?;
        page.mark().await?;
        let pid = page.app_pid().await?;
        let bold = async {
            page.bold_text(true).await?;
            kept_in_place(&page, "Bold text on", pid.as_deref(), BOLDER).await?;
            page.reload().await?;
            page.until(
                "a reload drawn bold by the server",
                &format!("return {BOLDER}"),
            )
            .await?;
            page.mark().await
        }
        .await;
        let restored = page.bold_text(false).await;
        bold?;
        restored?;
        kept_in_place(
            &page,
            "Bold text off",
            pid.as_deref(),
            "!document.documentElement.hasAttribute('data-bold-text')
             && getComputedStyle(document.body).fontWeight === '400'",
        )
        .await
    })
    .await;
}

/// Android's own text size, Bold text off and its own display size before
/// a test changes one, a moment given to follow, then the one page there
/// (a display size set back remakes the activity): a test ended by a
/// failure sets them back last, and the lane's emulator stopped right after
/// kept the changed one (Android writes its settings to disk a moment
/// later; a text size of 1.3 left behind failed every later run,
/// 2026-12-07).
async fn settled(page: &Page) -> WebDriverResult<()> {
    page.font_scale("1.0").await?;
    page.bold_text(false).await?;
    page.display_size(None).await?;
    tokio::time::sleep(Duration::from_secs(2)).await;
    one_page_shown(page, "Android's own settings").await
}

/// The page kept through `after`: a moment for a remake to show, then one
/// page in the app, the app's process still `pid`, and within 10 s the page
/// the one marked, its line of text's `height` as `followed` says.
async fn kept_in_place(
    page: &Page,
    after: &str,
    pid: Option<&str>,
    followed: &str,
) -> WebDriverResult<()> {
    tokio::time::sleep(Duration::from_secs(3)).await;
    one_page_shown(page, after).await?;
    let now = page.app_pid().await?;
    if pid.is_none() || now.as_deref() != pid {
        return Err(WebDriverError::FatalError(format!(
            "the app's process {pid:?} before {after}, {now:?} after"
        )));
    }
    page.until_saying(
        &format!("the page in place after {after}"),
        &format!("const height = {TEXT_LINE}; return window.__e2eMark === true && ({followed})"),
        Some(&format!(
            "return {{ at: location.href, in_place: window.__e2eMark === true, line: {TEXT_LINE},
                      wanted: {followed:?} }}"
        )),
        Duration::from_secs(10),
    )
    .await
}

/// One page in the app, shown, within 20 s, the driver moved onto it. The
/// page it was on goes with the old activity, so a window that has gone is
/// the wait going on, not a failure.
async fn one_page_shown(page: &Page, when: &str) -> WebDriverResult<()> {
    let started = Instant::now();
    loop {
        let pages = page.driver.windows().await.unwrap_or_default();
        if let [only] = pages.as_slice() {
            let shown = async {
                page.driver.switch_to_window(only.clone()).await?;
                page.eval("return document.visibilityState === 'visible'")
                    .await
            }
            .await;
            if shown.is_ok_and(|shown| shown == true) {
                return Ok(());
            }
        }
        if started.elapsed() > Duration::from_secs(20) {
            return Err(WebDriverError::FatalError(format!(
                "{when}: {} pages in the app, not one shown",
                pages.len()
            )));
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
}

/// The page's renderer crashing leaves the app on its page, started again
/// (`Page::app_survives_its_renderers_crash`).
#[tokio::test]
async fn the_app_survives_its_renderers_crash() {
    browse_app(|page| async move { page.app_survives_its_renderers_crash().await }).await;
}

/// A new tab's link to another site opens another app, the app kept on its
/// page (`Page::app_hands_a_new_tab_to_the_phone`).
#[tokio::test]
async fn a_new_tabs_link_opens_another_app() {
    browse_app(|page| async move { page.app_hands_a_new_tab_to_the_phone().await }).await;
}

/// The start page's button opens the site once it is back
/// (`Page::app_start_page_tries_again_on_its_button`).
#[tokio::test]
async fn the_start_pages_button_tries_again() {
    browse_app_offline(|page| async move { page.app_start_page_tries_again_on_its_button().await })
        .await;
}

/// A scheme the app hands to nobody leaves the page where it was
/// (`Page::app_opens_no_other_scheme`).
#[tokio::test]
async fn no_other_scheme_opens() {
    browse_app(|page| async move { page.app_opens_no_other_scheme().await }).await;
}

/// A turn of the screen keeps the page, the manifest's `configChanges`
/// keeping the activity: sideways, then upright, the same process, the same
/// document and the sign-in form's email as typed, and on its side the text
/// clear of the camera (`Page::app_clear_of_the_camera`). The rotation put
/// back as it was found whatever happened.
#[tokio::test]
async fn a_turn_keeps_the_page() {
    const TYPED: &str = "turned@example.com";
    browse_app(|page| async move {
        settled(&page).await?;
        page.app_arrives("/").await?;
        page.open("/login").await?;
        page.eval(&format!(
            "document.getElementById('email').value = {TYPED:?}; return true"
        ))
        .await?;
        page.mark().await?;
        let pid = page.app_pid().await?;
        let auto = page.auto_rotation().await?;
        let kept = format!("document.getElementById('email').value === {TYPED:?}");
        let sideways = async {
            page.turned(true, &auto).await?;
            kept_in_place(&page, "a turn sideways", pid.as_deref(), &kept).await?;
            page.app_clear_of_the_camera().await
        }
        .await;
        let upright = page.turned(false, &auto).await;
        sideways?;
        upright?;
        kept_in_place(&page, "a turn upright", pid.as_deref(), &kept).await
    })
    .await;
}

/// The page's header clear of the status bar the app draws under
/// (MainActivity's `enableEdgeToEdge`; `Page::app_clear_of_the_bars`), by
/// the room the activity itself tells the page (`tellBars`,
/// `--app-inset-top`), the same as the webview's own to the pixel: a
/// webview under 144 has the activity's word alone.
#[tokio::test]
async fn the_page_stays_clear_of_the_bars() {
    const ROOMS: &str = "const html = getComputedStyle(document.documentElement);
         const room = name => parseFloat(html.getPropertyValue(name)) || 0;
         const told = room('--app-inset-top'), kept = room('--safe-area-top');";
    browse_app(|page| async move {
        page.app_clear_of_the_bars().await?;
        page.until_saying(
            "the activity's own word for the status bar's room",
            &format!("{ROOMS} return told > 0 && Math.abs(told - kept) <= 1"),
            Some(&format!("{ROOMS} return {{ told, kept }}")),
            Duration::from_secs(5),
        )
        .await
    })
    .await;
}

/// Android's buttons at the foot follow a day-night switch while the app
/// runs, as they are at a start (androidx's `enableEdgeToEdge`, set again
/// at every configuration change since activity 1.13), and the clock and
/// icons at the top stay dark on the page's white all through it, a turn at
/// night too (MainActivity's `iconsForColor`; light on white there before).
/// The emulator back on the day's and upright after, whatever the result.
#[tokio::test]
async fn the_system_buttons_follow_the_night() {
    browse_app(|page| async move {
        page.app_arrives("/").await?;
        let auto = page.auto_rotation().await?;
        let checked = the_systems_look_through_the_night(&page, &auto).await;
        let upright = page.turned(false, &auto).await;
        page.night(false).await?;
        checked?;
        upright
    })
    .await;
}

/// Day, night, a turn at night, then day: the system's look after each.
async fn the_systems_look_through_the_night(page: &Page, auto: &str) -> WebDriverResult<()> {
    for night in [false, true, false] {
        page.night(night).await?;
        let after = if night { "the night" } else { "the day" };
        looks_within(page, SystemPart::Buttons, !night, after).await?;
        looks_within(page, SystemPart::StatusIcons, true, after).await?;
        if night {
            page.turned(true, auto).await?;
            tokio::time::sleep(Duration::from_secs(3)).await;
            looks_within(page, SystemPart::StatusIcons, true, "a turn at night").await?;
        }
    }
    Ok(())
}

/// The system's `part` in its day look (`day`) or its night's within 10 s
/// of `after`.
async fn looks_within(
    page: &Page,
    part: SystemPart,
    day: bool,
    after: &str,
) -> WebDriverResult<()> {
    let started = Instant::now();
    while page.day_look(part).await? != day {
        if started.elapsed() > Duration::from_secs(10) {
            let look = if day { "day's" } else { "night's" };
            return Err(WebDriverError::FatalError(format!(
                "{part:?} not in the {look} look 10 s after {after}"
            )));
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    Ok(())
}

/// A person stays signed in through the app's end: signed in, sent to the
/// home screen, its process ended, started again, the account page still
/// theirs (MainActivity's `onStop`, which writes the cookies to disk: an
/// app ended a few seconds after a sign-in came back signed out). Then,
/// signed in as only the app's second start is, the account's picture field
/// opens the phone's own picker, and Back from it brings the app back on
/// the same document.
#[tokio::test]
async fn a_person_stays_signed_in_and_the_picture_field_opens_the_picker() {
    let email = mailbox("stays-in-the-app");
    let first = email.clone();
    browse_app(|page| async move { page.app_signs_in_and_goes_home(&first).await }).await;
    browse_app(|page| async move {
        page.app_still_signed_in(&email).await?;
        // Signed out whatever happened, the first failure the one told.
        let picked = the_picker_opens(&page).await;
        let out = page.app_signs_out().await;
        picked?;
        out
    })
    .await;
}

/// The account's picture field tapped: Android's photo picker on top within
/// 20 s, then Back to the app, the same process and document. Back pressed
/// again while the picker is still there: at its first start on an emulator
/// it is on top before it takes a key, and the first was lost (probed,
/// 2026-12-26).
async fn the_picker_opens(page: &Page) -> WebDriverResult<()> {
    const PICKER: &str = "com.google.android.photopicker";
    page.mark().await?;
    let pid = page.app_pid().await?;
    let app = app_package();
    page.press("#avatar").await?;
    page.until_on_top(PICKER, |top| top == PICKER, Duration::from_secs(20))
        .await?;
    let started = Instant::now();
    while page.on_top().await? == PICKER && started.elapsed() < Duration::from_secs(20) {
        page.app_back().await?;
        tokio::time::sleep(Duration::from_secs(3)).await;
    }
    page.until_on_top("the app", |top| top == app, Duration::from_secs(20))
        .await?;
    assert_eq!(page.app_pid().await?, pid, "the app's process kept");
    assert!(page.in_place().await?, "the account page as it was");
    Ok(())
}

/// A move in place that fails, the network gone, keeps the page and says
/// so there; the start page comes for a whole page's load alone
/// (`RenderGuard.kt`, `isForMainFrame`). Once the network is back the same
/// link moves on.
#[tokio::test]
async fn a_move_lost_to_the_network_keeps_the_page() {
    let kept = format!("return window.__e2eMark === true && {NOT_LOADED_SHOWN}");
    browse_app(|page| async move {
        page.app_arrives("/").await?;
        page.add_link(RESET).await?;
        page.mark().await?;
        let _back = page.app_cut_off().await?;
        page.press("#e2e-link").await?;
        page.until("the page kept, saying the next didn't load", &kept)
            .await?;
        tokio::time::sleep(Duration::from_secs(3)).await;
        assert_eq!(
            page.eval(&kept).await?,
            true,
            "the page still there, no start page over it"
        );
        page.app_online().await?;
        page.move_to("#e2e-link", RESET).await?;
        assert!(page.in_place().await?, "the link's page in place");
        Ok(())
    })
    .await;
}

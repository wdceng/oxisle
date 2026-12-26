//! The iOS app's own tests, the iOS app lanes' alone (`cargo xtask lane app-ios-27`,
//! then `app-ipad-27`, the same app on an iPad): what the app does that no
//! browser lane sees, its start page handing over to the site and its
//! "Try again", another site's link and a new tab's leaving the app while
//! the app stays on its page, and a scheme the app hands to nobody
//! (src-tauri/src/lib.rs, `destination`). Each session starts the app
//! afresh, one of them with the lane's site paused, the page in its
//! webview; the system's side through Appium (e2e/src/device_ios.rs).
//! Skipped in every other lane. As an islands app on this stack tests its
//! own.

use std::time::Duration;

use app_e2e::{Browser, app_package, app_started, browse_app, browse_app_offline, mailbox};
use serde_json::Value;

/// The app started over the last green build and fresh before the tests
/// (shared CI's app lane): no crash on either path, an update or a first launch.
#[test]
fn the_app_starts_over_its_last_build_and_fresh() {
    if let Err(said) = app_started() {
        panic!("{said}");
    }
}

/// Safari's bundle id, the app another site's link goes to.
const SAFARI: &str = "com.apple.mobilesafari";

/// The app opened from the home screen: its start page, then the site's
/// home page within half a minute, in the app (Tauri's `isTauri` on every page
/// it shows); on the iPhone's lane an iPhone's agent too. The iPad's agent
/// may be a desktop's, so its lane checks no agent.
#[tokio::test]
async fn the_app_opens_the_site_from_its_start_page() {
    browse_app(|page| async move {
        page.app_arrives("/").await?;
        let inside = page.eval("return window.isTauri === true").await?;
        assert_eq!(inside, true, "the site inside the app's webview");
        let mark = page
            .eval("return document.documentElement.dataset.app ?? null")
            .await?;
        assert_eq!(mark, "", "the page drawn as the iOS app's (`data-app`)");
        if page.browser == Browser::IphoneApp {
            let agent = page.text("return navigator.userAgent").await?;
            assert!(agent.contains("iPhone"), "an iPhone's agent: {agent}");
        }
        Ok(())
    })
    .await;
}

/// Opened with the site down, the start page says so, and goes on to the
/// site once it answers again (src-tauri/offline/index.html): the app
/// started with the lane's site paused, as the Simulator shares the Mac's
/// network and has no airplane mode of its own.
#[tokio::test]
async fn the_start_page_says_the_site_is_unreachable_and_goes_on_once_its_back() {
    browse_app_offline(|page| async move {
        page.until_within(
            "the start page saying the site isn't reachable",
            "const problem = document.getElementById('problem');
             return !!problem && !problem.hidden
                 && document.getElementById('problem-title').textContent === \"The site isn't reachable right now\"",
            Duration::from_secs(30),
        )
        .await?;
        page.app_online().await?;
        page.app_arrives("/").await
    })
    .await;
}

/// The start page's button opens the site once it is back
/// (`Page::app_start_page_tries_again_on_its_button`).
#[tokio::test]
async fn the_start_pages_button_tries_again() {
    browse_app_offline(|page| async move { page.app_start_page_tries_again_on_its_button().await })
        .await;
}

/// A new tab's link to another site opens another app, the app kept on its
/// page (`Page::app_hands_a_new_tab_to_the_phone`).
#[tokio::test]
async fn a_new_tabs_link_opens_another_app() {
    browse_app(|page| async move { page.app_hands_a_new_tab_to_the_phone().await }).await;
}

/// A scheme the app hands to nobody leaves the page where it was
/// (`Page::app_opens_no_other_scheme`).
#[tokio::test]
async fn no_other_scheme_opens() {
    browse_app(|page| async move { page.app_opens_no_other_scheme().await }).await;
}

/// Another site's link goes to Safari, and the app stays on its page: woken
/// from its icon, it shows the same document the link was on, never a new
/// start, which would show "/" too (src-tauri/src/lib.rs, `destination`).
/// The click is a script's, sent after the call has answered, as the
/// driver would wait on a load the app cancels.
#[tokio::test]
async fn another_sites_link_goes_to_safari_and_the_app_stays() {
    browse_app(|page| async move {
        page.app_arrives("/").await?;
        page.add_link("https://example.com/").await?;
        page.mark().await?;
        page.app_follows_out("document.getElementById('e2e-link').click()")
            .await?;
        page.until_on_top("Safari", |top| top == SAFARI, Duration::from_secs(15))
            .await?;
        page.app_back().await?;
        let app = app_package();
        page.until_on_top("the app", |top| top == app, Duration::from_secs(10))
            .await?;
        page.app_arrives("/").await?;
        assert!(
            page.in_place().await?,
            "the app still on the document the link was on, not started again"
        );
        Ok(())
    })
    .await;
}

/// The page's root text size and whether its font is the site's, read as a
/// script's answer: `[size, site_font]`.
const ROOT_TEXT: &str = "const html = getComputedStyle(document.documentElement);
     const first = family => family.split(',')[0].replace(/[\"'\\s]/g, '');
     return [parseFloat(html.fontSize),
             first(html.fontFamily) === first(html.getPropertyValue('--font-sans'))]";

/// The app's text follows iOS's text size (Dynamic Type,
/// `-apple-system-body` under `:root[data-app]`, style/tailwind.css): the
/// page's root larger at a larger size, the site's font kept over the
/// system's at both. The Simulator back at iOS's own size whatever the
/// result: the lane's later tests share it.
#[tokio::test]
async fn the_apps_text_follows_the_phones_size() {
    browse_app(|page| async move {
        page.app_arrives("/").await?;
        page.text_size("large").await?;
        page.open("/").await?;
        let plain = page.eval(ROOT_TEXT).await?;
        page.text_size("extra-extra-large").await?;
        let larger = async {
            page.open("/").await?;
            page.eval(ROOT_TEXT).await
        }
        .await;
        let restored = page.text_size("large").await;
        let larger = larger?;
        restored?;
        let size = |read: &Value| read[0].as_f64().unwrap_or_default();
        assert!(
            size(&larger) > size(&plain) && plain[1] == true && larger[1] == true,
            "at iOS's size {plain}, at a larger one {larger}: the root's text larger, the site's font at both"
        );
        Ok(())
    })
    .await;
}

/// No pinch in the app: two fingers spread on the page leave it at its
/// scale (the app's viewport, `user-scalable=no`, src/views/layout.rs), its
/// text following the phone's size instead. The fingers counted on the
/// page, so a spread that never reached it cannot pass.
#[tokio::test]
async fn the_app_takes_no_pinch() {
    browse_app(|page| async move {
        page.app_arrives("/").await?;
        let middle = page
            .eval(
                "window.__fingers = 0;
                 addEventListener('touchstart', e => { __fingers = Math.max(__fingers, e.touches.length) }, { passive: true });
                 return [innerWidth / 2, innerHeight / 2]",
            )
            .await?;
        let at = |i: usize| middle[i].as_f64().unwrap_or(200.0);
        page.spread(at(0), at(1)).await?;
        tokio::time::sleep(Duration::from_millis(600)).await;
        let felt = page
            .eval("return [window.__fingers, visualViewport.scale]")
            .await?;
        assert!(
            felt[0].as_u64() == Some(2) && felt[1].as_f64() == Some(1.0),
            "two fingers felt and the page at its scale: {felt}"
        );
        Ok(())
    })
    .await;
}

/// A turn of the screen keeps the page (the Info.plist's orientations):
/// sideways, then upright, the same document and the sign-in form's email
/// as typed, and on the iPhone's side the text clear of the camera
/// (`Page::app_clear_of_the_camera`; an iPad has no room there). Upright
/// again whatever happened; a skip where the Simulator's runtime refuses to
/// turn.
#[tokio::test]
async fn a_turn_keeps_the_page() {
    const TYPED: &str = "turned@example.com";
    browse_app(|page| async move {
        page.app_arrives("/").await?;
        page.open("/login").await?;
        page.eval(&format!(
            "document.getElementById('email').value = {TYPED:?}; return true"
        ))
        .await?;
        page.mark().await?;
        let kept = format!(
            "return window.__e2eMark === true && document.getElementById('email').value === {TYPED:?}"
        );
        if !page.turned_where_it_turns().await? {
            page.skip("this Simulator's runtime refuses to turn (Unable To Rotate Device)");
            return Ok(());
        }
        let sideways = async {
            page.until("the page kept through a turn sideways", &kept)
                .await?;
            if page.browser != Browser::IphoneApp {
                return Ok(());
            }
            page.app_clear_of_the_camera().await
        }
        .await;
        let upright = page.turned(false, "").await;
        sideways?;
        upright?;
        page.until("the page kept through a turn upright", &kept).await
    })
    .await;
}

/// A person stays signed in through the app's end: signed in, sent to the
/// home screen, ended and started again, the account page still theirs.
#[tokio::test]
async fn a_person_stays_signed_in() {
    let email = mailbox("stays-in-the-app");
    let first = email.clone();
    browse_app(|page| async move { page.app_signs_in_and_goes_home(&first).await }).await;
    browse_app(|page| async move {
        page.app_still_signed_in(&email).await?;
        page.app_signs_out().await
    })
    .await;
}

/// A page's script gets no microphone: the app refuses it
/// (src-tauri/src/lib.rs, `watched`), where without its word the page was
/// given it on the Simulator (2026-12-26).
#[tokio::test]
async fn a_pages_script_gets_no_microphone() {
    browse_app(|page| async move {
        page.app_arrives("/").await?;
        page.eval(
            "window.__e2eAsked = 'waiting';
             navigator.mediaDevices.getUserMedia({ audio: true })
                 .then(() => { __e2eAsked = 'given'; }, e => { __e2eAsked = e.name; });
             return true",
        )
        .await?;
        page.until_saying(
            "the microphone refused",
            "return window.__e2eAsked === 'NotAllowedError'",
            Some("return window.__e2eAsked"),
            Duration::from_secs(10),
        )
        .await
    })
    .await;
}

/// The page's header clear of the status bar the app draws under (the
/// app's `viewport-fit=cover`; `Page::app_clear_of_the_bars`).
#[tokio::test]
async fn the_page_stays_clear_of_the_bars() {
    browse_app(|page| async move { page.app_clear_of_the_bars().await }).await;
}

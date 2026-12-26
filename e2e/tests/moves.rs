//! Moving between pages in place (docs/architecture.md, "Moves in place"):
//! a link or a form in the shell's `#page` brings the next page's region in
//! with no page load, its lazy island woken, its title, the focus on
//! `<main>` and the title read out; Back brings the page back where it was
//! scrolled; a missing page shows in the region; a newer build and a
//! gateway's error load the page plainly instead (`Navigation`,
//! src/islands.rs). A move fetches no WASM again, starts the new page at
//! its top at once, and a desktop's is asked for at the mouse's press,
//! never at a hover. An answer is changed in the page itself
//! ([`Page::answer_with`]), so every browser runs those.

use std::time::Duration;

use app_e2e::{
    Browser, GET_FORM, HANGS, HOME_LINK, NEWER_BUILD, NO_ANSWER_LOGGED, NOT_LOADED_SHOWN,
    OUT_OF_TIME_LOGGED, PASSWORD, Page, RESET, WebDriverResult, browse, mailbox,
};
use serde_json::{Value, json};

/// The home page's title, from a full load.
async fn home_title(page: &Page) -> WebDriverResult<String> {
    page.open("/").await?;
    page.driver.title().await
}

/// From the reset page, the header's link home with htmx's answer made by
/// `answer` ([`Page::answer_with`]): the home page must load whole, not
/// swap in. The browser asks the link's address itself then, which the
/// real server answers. One step in the history for one page: htmx pushing
/// the address beside the load would leave Back on the page just left.
async fn loads_plainly(page: &Page, answer: &str) -> WebDriverResult<()> {
    page.open(RESET).await?;
    page.mark().await?;
    let steps = page.eval("return history.length").await?;
    page.answer_with("/", answer).await?;
    page.press(HOME_LINK).await?;
    page.until(
        "the home page loaded whole",
        "return window.__e2eMark !== true && location.pathname === '/'
             && document.readyState === 'complete'",
    )
    .await?;
    page.ready().await?;
    assert_eq!(
        page.eval("return history.length").await?.as_u64(),
        steps.as_u64().map(|steps| steps + 1),
        "one step more in the history"
    );
    Ok(())
}

/// The home page loaded whole: its lazy island wakes.
#[tokio::test]
async fn a_full_load_wakes_the_lazy_island() {
    browse(|page| async move {
        page.open("/").await?;
        assert!(page.says("Islands: running").await?, "the lazy island runs");
        let title = page.driver.title().await?;
        assert!(
            !title.contains("<!>"),
            "no hydration marker in the tab: {title}"
        );
        Ok(())
    })
    .await;
}

#[tokio::test]
async fn a_link_moves_in_place_with_its_title_the_focus_and_the_announcement() {
    browse(|page| async move {
        let title = home_title(&page).await?;
        page.open(RESET).await?;
        page.mark().await?;
        page.move_to(HOME_LINK, "/").await?;
        assert!(page.in_place().await?, "no full load");
        assert!(
            page.says("Islands: running").await?,
            "the lazy island swapped in wakes"
        );
        assert_eq!(page.driver.title().await?, title, "the new page's title");
        assert_eq!(
            page.eval("return document.activeElement?.id").await?,
            Value::from("content"),
            "the focus on <main>"
        );
        // Read out a tick after the swap: htmx sets the title after it.
        page.until(
            "the title read out",
            &format!("return document.getElementById('page-announce').textContent === {title:?}"),
        )
        .await?;
        Ok(())
    })
    .await;
}

/// htmx gives the focus back to an element with the same `id` in the new
/// page; `Navigation` blurs before a move's swap, so no field takes the
/// focus on the way to `<main>`, where a field styled on its focus would
/// open and close over the new page. The link keeps the field's focus when
/// pressed, as a search's suggestion does; a plain link takes the focus
/// itself.
#[tokio::test]
async fn a_move_focuses_no_field_on_its_way() {
    browse(|page| async move {
        page.open(RESET).await?;
        page.mark().await?;
        let again = format!("{RESET}&again=1");
        page.add_link(&again).await?;
        page.eval(
            "window.__focused = [];
             addEventListener('focusin', e => __focused.push(e.target.id || e.target.tagName), true);
             document.getElementById('e2e-link').addEventListener('mousedown', e => e.preventDefault());
             document.getElementById('password').focus()",
        )
        .await?;
        page.move_to("#e2e-link", &again).await?;
        assert!(page.in_place().await?, "no full load");
        assert_eq!(
            page.eval("return __focused").await?,
            json!(["password", "content"]),
            "the field focused by the test, then <main> alone"
        );
        Ok(())
    })
    .await;
}

/// A device's screen can't be made shorter: where the reset page fits it,
/// there is no scroll to put back, and the test is skipped.
#[tokio::test]
async fn back_comes_back_in_place_where_it_was_scrolled() {
    browse(|page| async move {
        // A short window, so the reset page scrolls.
        page.viewport(800, 300).await?;
        page.open(RESET).await?;
        page.mark().await?;
        // A link home at the end of `<main>`, scrolled to, as a person
        // scrolls to what they press (the header's link is above).
        page.add_link("/").await?;
        page.eval("document.getElementById('e2e-link').scrollIntoView({ block: 'end' })")
            .await?;
        let before = page.eval("return window.scrollY").await?;
        let before = before.as_f64().unwrap_or_default();
        if before == 0.0 && page.browser.screen().is_some() {
            page.skip("the reset page fits this device's screen: no scroll to put back");
            return Ok(());
        }
        assert!(before > 0.0, "the reset page scrolls in 300 pixels");
        page.move_to("#e2e-link", "/").await?;
        // The move's page at its top (src/islands.rs, iOS's dropped scroll
        // asked again), and the entry htmx pushed carrying its mark, which
        // htmx 4.0.1 asks for before it restores an entry in place.
        page.until("the new page at its top", "return window.scrollY === 0")
            .await?;
        assert_eq!(
            page.eval("return history.state?.htmx === true").await?,
            Value::Bool(true),
            "htmx's mark in the home page's entry"
        );
        page.eval("history.back()").await?;
        page.until(
            "the reset page back",
            &format!("return location.pathname + location.search === {RESET:?}"),
        )
        .await?;
        // The reset page swapped in: the address comes at once, the page a
        // moment later, and htmx 4.0.1's Back marks no request to wait on
        // (an islands app on this stack, 2026-11-03: 64 ms in Firefox).
        page.until(
            "the reset page in place",
            "return !!document.querySelector('form[action=\"/reset\"]')",
        )
        .await?;
        page.settled().await?;
        assert!(page.in_place().await?, "Back in place");
        // Arrived as a link's page does: Back's swap keeps the region, so
        // only the restore's own step gives the focus and the title.
        page.until(
            "the focus on <main> after Back",
            "return document.activeElement?.id === 'content'",
        )
        .await?;
        page.until(
            "Back's title read out",
            "return document.getElementById('page-announce').textContent === document.title",
        )
        .await?;
        page.until(
            "the scroll put back",
            &format!("return Math.abs(window.scrollY - {before}) < 2"),
        )
        .await?;
        // Its scroll still in the reset page's entry, by its key: htmx 4.0.1
        // replaced a state without its mark, the scroll with it.
        assert_eq!(
            page.eval("return typeof history.state?.pageScroll").await?,
            Value::from("number"),
            "the reset page's scroll kept in its entry"
        );
        Ok(())
    })
    .await;
}

/// Back across a deploy: the page loads plainly at its own entry, which
/// keeps its scroll, so the newer build's page comes back where it was.
#[tokio::test]
async fn back_to_a_newer_build_comes_back_where_it_was_scrolled() {
    browse(|page| async move {
        page.viewport(800, 300).await?;
        page.open(RESET).await?;
        page.mark().await?;
        page.add_link("/").await?;
        // Halfway, a place the page has without the link the test added.
        page.eval(
            "scrollTo(0, Math.floor((document.documentElement.scrollHeight - innerHeight) / 2))",
        )
        .await?;
        let before = page.eval("return window.scrollY").await?;
        let before = before.as_f64().unwrap_or_default();
        if before == 0.0 && page.browser.screen().is_some() {
            page.skip("the reset page fits this device's screen: no scroll to put back");
            return Ok(());
        }
        assert!(before > 0.0, "the reset page scrolls in 300 pixels");
        // Pressed by script, so nothing scrolls the page to the link.
        page.eval("document.getElementById('e2e-link').click()")
            .await?;
        page.until("the home page", "return location.pathname === '/'")
            .await?;
        page.settled().await?;
        assert!(page.in_place().await?, "the move in place");
        page.answer_with(RESET, NEWER_BUILD).await?;
        page.eval("history.back()").await?;
        page.until(
            "the reset page loaded plainly",
            &format!(
                "return window.__e2eMark !== true && document.readyState === 'complete'
                     && location.pathname + location.search === {RESET:?}"
            ),
        )
        .await?;
        page.ready().await?;
        page.until(
            "the scroll put back",
            &format!("return Math.abs(window.scrollY - {before}) < 2"),
        )
        .await
    })
    .await;
}

/// Two links pressed one after the other: the last one's page stays, though
/// the first one's comes first; the first one's address is never the
/// page's (src/islands/latest.rs). The second is pressed once the first is
/// on its way, and the first answers only once the second is sent: its
/// fetch starts at the press (hx-preload), before its click.
#[tokio::test]
async fn of_two_moves_the_last_link_pressed_wins() {
    browse(|page| async move {
        page.open("/").await?;
        page.mark().await?;
        page.eval(
            "window.__e2eAnswered = false;
             window.__e2ePushed = [];
             addEventListener('htmx:before:request', event => {
                 if (event.detail?.ctx?.request?.action?.endsWith('token=e2e')) window.__e2eSecond = true;
             });
             addEventListener('htmx:finally:request', event => {
                 if (event.detail?.ctx?.request?.action?.includes('e2e-first')) window.__e2eAnswered = true;
             });
             document.addEventListener('htmx:after:history:push', event => {
                 window.__e2ePushed.push(event.detail.path);
             });
             const a = document.createElement('a');
             a.href = '/reset?token=e2e-first'; a.id = 'e2e-first'; a.textContent = 'e2e first';
             document.querySelector('main').append(a)",
        )
        .await?;
        page.answer_with(
            "/reset?token=e2e-first",
            "window.__e2eAsked = true;
             await new Promise(done => {
                 const started = Date.now();
                 const wait = () => window.__e2eSecond || Date.now() - started > 10000
                     ? done() : setTimeout(wait, 20);
                 wait();
             });
             return original(...args);",
        )
        .await?;
        page.answer_with(
            RESET,
            "await new Promise(done => {
                 const started = Date.now();
                 const wait = () => window.__e2eAnswered || Date.now() - started > 10000
                     ? done() : setTimeout(wait, 20);
                 wait();
             });
             return original(...args);",
        )
        .await?;
        page.add_link(RESET).await?;
        page.press("#e2e-first").await?;
        page.until(
            "the first link's request on its way",
            "return window.__e2eAsked === true",
        )
        .await?;
        page.press("#e2e-link").await?;
        page.until(
            "the last link's page",
            &format!("return location.pathname + location.search === {RESET:?}"),
        )
        .await?;
        page.settled().await?;
        assert!(page.in_place().await?, "in place");
        assert_eq!(
            page.eval("return [window.__e2eAnswered, window.__e2ePushed]")
                .await?,
            json!([true, [RESET]]),
            "the first link answered first, and its address was never the page's"
        );
        Ok(())
    })
    .await;
}

/// Back pressed while a link's page is on its way: the page Back brings
/// stays, and the link's, coming late, is left out (src/islands/latest.rs).
#[tokio::test]
async fn a_late_page_of_moves_before_back_stays_out() {
    browse(|page| async move {
        page.open("/").await?;
        page.mark().await?;
        page.add_link(RESET).await?;
        page.move_to("#e2e-link", RESET).await?;
        page.eval(
            "window.__e2eLate = false;
             addEventListener('htmx:finally:request', event => {
                 if (event.detail?.ctx?.request?.action?.includes('e2e-late')) window.__e2eLate = true;
             })",
        )
        .await?;
        page.answer_with(
            "/reset?token=e2e-late",
            "window.__e2eAsked = true;
             await new Promise(done => {
                 const started = Date.now();
                 const wait = () => window.__e2eBack || Date.now() - started > 10000
                     ? done() : setTimeout(wait, 20);
                 wait();
             });
             return original(...args);",
        )
        .await?;
        page.add_link("/reset?token=e2e-late").await?;
        page.press("#e2e-link").await?;
        page.until(
            "the link's request on its way",
            "return window.__e2eAsked === true",
        )
        .await?;
        page.eval("history.back()").await?;
        page.until(
            "the home page back",
            "return location.pathname === '/' && !document.querySelector('form[action=\"/reset\"]')",
        )
        .await?;
        page.eval("window.__e2eBack = true").await?;
        page.until(
            "the late answer come",
            "return window.__e2eLate === true",
        )
        .await?;
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert!(page.in_place().await?, "no full load");
        assert_eq!(page.path().await?, "/", "the address Back's");
        assert_eq!(
            page.eval("return !!document.querySelector('form[action=\"/reset\"]')")
                .await?,
            Value::Bool(false),
            "the page Back's"
        );
        Ok(())
    })
    .await;
}

/// A link pressed while Back's page is on its way wins: Back's page,
/// coming late, stays out, the link's page is not scrolled to where Back's
/// was, and the end of Back's wait, a second and a half here, loads
/// nothing over it (`let_restore_go`, src/islands/scroll.rs). The page
/// itself presses the link once Back's page is asked for: chromedriver runs
/// no script while Back is on its way, htmx answering it inside the
/// browser's own navigation.
#[tokio::test]
async fn a_link_pressed_while_back_waits_wins() {
    browse(|page| async move {
        page.viewport(800, 300).await?;
        page.open("/").await?;
        page.mark().await?;
        page.add_link(RESET).await?;
        page.eval("scrollTo({ top: document.documentElement.scrollHeight, behavior: 'instant' })")
            .await?;
        if page.eval("return window.scrollY").await? == 0 && page.browser.screen().is_some() {
            page.skip("the home page fits this device's screen: no scroll to keep");
            return Ok(());
        }
        page.until(
            "the home page's scroll kept in its entry",
            "return (history.state?.pageScroll ?? 0) > 0",
        )
        .await?;
        page.eval("document.getElementById('e2e-link').click()")
            .await?;
        page.until(
            "the reset page",
            &format!("return location.pathname + location.search === {RESET:?}"),
        )
        .await?;
        page.settled().await?;
        page.answer_with(
            "/",
            "window.__e2eScrolls = [];
             const scroll = window.scrollTo.bind(window);
             window.scrollTo = (...to) => {
                 window.__e2eScrolls.push(to[0]?.top ?? to[1]);
                 return scroll(...to);
             };
             document.getElementById('e2e-link').click();
             await new Promise(done => {
                 const started = Date.now();
                 const wait = () => document.querySelector('form[action=\"/login\"]')
                     || Date.now() - started > 10000 ? done() : setTimeout(wait, 20);
                 wait();
             });
             const late = await original(...args);
             setTimeout(() => { window.__e2eCame = true; }, 200);
             return late;",
        )
        .await?;
        page.add_link("/login").await?;
        page.eval(&format!(
            "htmx.config.defaultTimeout = {}; history.back()",
            BACK_WAIT.as_millis()
        ))
        .await?;
        page.until("Back's late page come", "return window.__e2eCame === true")
            .await?;
        let shown = "return location.pathname === '/login'
             && !!document.querySelector('form[action=\"/login\"]') && window.scrollY === 0";
        tokio::time::sleep(BACK_WAIT + Duration::from_millis(500)).await;
        assert!(page.in_place().await?, "no full load");
        assert_eq!(
            page.eval(shown).await?,
            Value::Bool(true),
            "the link's page left as it came, at its top, at {}",
            page.path().await?
        );
        // Asked to its top again a frame later, the page ends there even
        // after a scroll to Back's place: every one asked for is read.
        let scrolls = page.eval("return window.__e2eScrolls").await?;
        assert!(
            scrolls
                .as_array()
                .is_some_and(|asked| asked.iter().all(|top| top.as_f64() == Some(0.0))),
            "never scrolled to where Back's page was: {scrolls}"
        );
        Ok(())
    })
    .await;
}

/// How long Back's page may take in
/// [`a_link_pressed_while_back_waits_wins`], htmx's own wait set to it.
const BACK_WAIT: Duration = Duration::from_millis(1500);

/// Scrolling writes the history once it rests, never at every frame
/// (`SCROLL_REST`, src/islands.rs): Safari refuses more than a hundred
/// writes in thirty seconds, Back's place lost with them. Thirty frames of
/// scrolling, the writes counted: a few at most, where a slow Mac's frames
/// came further apart than the rest, and the last place kept.
#[tokio::test]
async fn scrolling_keeps_its_place_once_it_rests() {
    browse(|page| async move {
        page.viewport(800, 300).await?;
        page.open(RESET).await?;
        page.eval(
            "const write = history.replaceState.bind(history);
             window.__writes = 0;
             history.replaceState = (...args) => { window.__writes++; return write(...args); };
             let frames = 0;
             const frame = () => {
                 scrollBy({ top: 2, behavior: 'instant' });
                 if (++frames < 30) requestAnimationFrame(frame); else window.__scrolled = scrollY;
             };
             requestAnimationFrame(frame)",
        )
        .await?;
        page.until(
            "the page scrolled",
            "return typeof window.__scrolled === 'number'",
        )
        .await?;
        if page.eval("return window.__scrolled").await? == 0 && page.browser.screen().is_some() {
            page.skip("the reset page fits this device's screen: nothing to scroll");
            return Ok(());
        }
        page.until(
            "the last place kept",
            "return window.__scrolled > 0
                 && Math.abs((history.state?.pageScroll ?? -1) - window.__scrolled) < 2",
        )
        .await?;
        let writes = page.eval("return window.__writes").await?;
        assert!(
            writes
                .as_u64()
                .is_some_and(|writes| (1..=5).contains(&writes)),
            "{writes} writes for thirty frames of scrolling"
        );
        Ok(())
    })
    .await;
}

/// An island a move brings in before the WASM has started still wakes: a
/// slow phone's first tap comes sooner than the main file. The islands
/// script leaves such an island to Leptos's first pass
/// (public/js/htmx-islands.js). Every `.wasm` held back from before the
/// page's own scripts, the move made, then let through.
#[tokio::test]
async fn an_island_a_move_brings_before_the_wasm_wakes_with_it() {
    browse(|page| async move {
        if !(page.browser.has_devtools() || page.browser == Browser::Firefox) {
            page.skip("no script before the page's own in this driver");
            return Ok(());
        }
        page.preload(
            "const real = window.fetch.bind(window);
             window.fetch = async (...args) => {
                 const url = new URL(args[0]?.url ?? args[0], location.href);
                 if (url.pathname.endsWith('.wasm')) {
                     window.__e2eHeld = true;
                     while (!window.__e2eLet) await new Promise(done => setTimeout(done, 20));
                 }
                 return real(...args);
             };",
        )
        .await?;
        page.load(RESET).await?;
        page.until(
            "the WASM asked for and held, htmx there",
            "return window.__e2eHeld === true && !!window.htmx",
        )
        .await?;
        page.mark().await?;
        page.press(HOME_LINK).await?;
        page.until(
            "the home page and its island, asleep",
            "return location.pathname === '/'
                 && !!document.querySelector('leptos-island[data-component^=\"IslandsCheck\"]')",
        )
        .await?;
        assert!(
            !page.says("Islands: running").await?,
            "no island runs before the WASM"
        );
        page.eval("window.__e2eLet = true").await?;
        page.ready().await?;
        page.until(
            "the island awake",
            "return document.body.innerText.includes('Islands: running')",
        )
        .await?;
        assert!(page.in_place().await?, "the move in place");
        Ok(())
    })
    .await;
}

/// A form refused low on a long page: its line and its field are on the
/// screen, not left under the window's foot with the page at its top
/// (`focused_field_below`, src/islands/scroll.rs).
#[tokio::test]
async fn a_refusal_low_on_the_page_moves_it_into_sight() {
    browse(|page| async move {
        page.viewport(800, 500).await?;
        let email = mailbox("refusal");
        page.sign_up("Ana", &email).await?;
        page.sign_in(&email, PASSWORD).await?;
        page.open("/account").await?;
        page.mark().await?;
        page.allow_failed_load(400, "/account/password");
        page.type_into("#current", "not the password").await?;
        page.type_into("#password", "another long password").await?;
        page.press("form[action='/account/password'] button[type=submit]")
            .await?;
        page.until_saying(
            "the refusal's line and field in sight",
            "const seen = id => {
                 const place = document.getElementById(id)?.getBoundingClientRect();
                 return !!place && place.top >= 0 && place.bottom <= innerHeight;
             };
             return document.activeElement?.id === 'current'
                 && seen('current') && seen('password-problem')",
            Some(
                "return { y: scrollY, height: innerHeight, focus: document.activeElement?.id,
                          line: document.getElementById('password-problem')?.getBoundingClientRect().top }",
            ),
            Duration::from_secs(10),
        )
        .await?;
        assert!(page.in_place().await?, "refused in place");
        Ok(())
    })
    .await;
}

/// The page's address in the `<head>`: its canonical (none on a page that
/// names none) and `og:url`, every one of each.
const PAGE_ADDRESS: &str = "return {
    canonicals: [...document.querySelectorAll('link[rel=canonical]')].map(l => l.getAttribute('href')),
    urls: [...document.querySelectorAll('meta[property=\"og:url\"]')].map(m => m.getAttribute('content')),
}";

/// After a move in place, and after Back, the `<head>` names the page shown,
/// not the first one loaded: its canonical and `og:url`, once each, what a
/// phone's Share sends. htmx keeps only a swapped page's title; the
/// server's partials carry the rest (`moved_head`, src/views/layout.rs).
#[tokio::test]
async fn a_move_and_back_carry_the_shown_pages_address_in_the_head() {
    browse(|page| async move {
        let address = |path: &str| json!({ "canonicals": [page.url(path)], "urls": [page.url(path)] });
        page.open("/").await?;
        page.mark().await?;
        assert_eq!(page.eval(PAGE_ADDRESS).await?, address("/"), "the first page's own");
        page.move_to("header a[href='/login']", "/login").await?;
        assert!(page.in_place().await?, "swapped in, not loaded");
        page.until(
            "the sign-in page's address in the head",
            &format!(
                "return document.querySelector('link[rel=canonical]')?.getAttribute('href') === {:?}",
                page.url("/login")
            ),
        )
        .await?;
        assert_eq!(page.eval(PAGE_ADDRESS).await?, address("/login"), "the sign-in page's");
        page.eval("history.back()").await?;
        page.until("home again", "return location.pathname === '/'").await?;
        page.until(
            "home's address in the head",
            &format!(
                "return document.querySelector('link[rel=canonical]')?.getAttribute('href') === {:?}",
                page.url("/")
            ),
        )
        .await?;
        page.settled().await?;
        assert!(page.in_place().await?, "Back in place");
        assert_eq!(page.eval(PAGE_ADDRESS).await?, address("/"), "home's, after Back");
        Ok(())
    })
    .await;
}

/// A link to nothing shows the not-found page in the region; a page
/// answered with a 500 or a 403 shows in the region too (`PAGE_STATUSES`,
/// src/views/layout.rs), each made in the page ([`Page::answer_with`]).
#[tokio::test]
async fn a_404_a_500_and_a_403_are_shown_in_the_region() {
    browse(|page| async move {
        // The 404 asked for, which Chrome logs.
        page.allow_failed_load(404, "/no-such-page");
        page.open("/").await?;
        page.mark().await?;
        page.add_link("/no-such-page").await?;
        page.press("#e2e-link").await?;
        page.until(
            "the not-found page in the region",
            "return document.body.innerText.includes('Page not found')",
        )
        .await?;
        assert!(page.in_place().await?, "the 404 in place");
        page.open("/").await?;
        page.mark().await?;
        // The app's own page, its headers kept: it names its build, as a
        // gateway's page never does (`answer_build`, src/islands.rs).
        page.answer_with(
            RESET,
            "const real = await original(...args);
             const html = (await real.text()).replace('</main>', '<p id=\"e2e-500\">e2e 500</p></main>');
             return new Response(html, { status: 500, headers: real.headers });",
        )
        .await?;
        page.add_link(RESET).await?;
        page.press("#e2e-link").await?;
        page.until(
            "the 500's page in the region",
            "return !!document.getElementById('e2e-500')",
        )
        .await?;
        assert!(page.in_place().await?, "the 500 in place");
        // A 403 with a page, a member on an admin's page: in place too.
        page.open("/").await?;
        page.mark().await?;
        page.answer_with(
            RESET,
            "const real = await original(...args);
             const html = (await real.text()).replace('</main>', '<p id=\"e2e-403\">e2e 403</p></main>');
             return new Response(html, { status: 403, headers: real.headers });",
        )
        .await?;
        page.add_link(RESET).await?;
        page.press("#e2e-link").await?;
        page.until(
            "the 403's page in the region",
            "return !!document.getElementById('e2e-403')",
        )
        .await?;
        assert!(page.in_place().await?, "the 403 in place");
        Ok(())
    })
    .await;
}

/// Back to a page that answers with an error loads it plainly: htmx sends
/// Back's request from `<body>`, out of the region's `hx-status`, and left
/// the later page showing under the earlier address.
#[tokio::test]
async fn back_to_a_page_that_fails_loads_it_plainly() {
    browse(|page| async move {
        page.allow_failed_load(404, "/no-such-page");
        page.open("/").await?;
        page.mark().await?;
        page.add_link("/no-such-page").await?;
        page.press("#e2e-link").await?;
        page.until(
            "the not-found page in the region",
            "return document.body.innerText.includes('Page not found')",
        )
        .await?;
        page.move_to(HOME_LINK, "/").await?;
        page.eval("history.back()").await?;
        page.until(
            "the not-found page back, loaded plainly",
            "return location.pathname === '/no-such-page'
                 && document.body.innerText.includes('Page not found')",
        )
        .await?;
        assert!(
            !page.in_place().await?,
            "loaded plainly, not left as it was"
        );
        Ok(())
    })
    .await;
}

/// The reset form sent with `password`, as Enter in the field sends it.
async fn send_reset(page: &Page, password: &str) -> WebDriverResult<()> {
    page.eval(&format!(
        "const field = document.getElementById('password');
         field.value = {password:?}; field.focus();
         field.form.requestSubmit()"
    ))
    .await
    .map(drop)
}

#[tokio::test]
async fn a_newer_build_loads_the_next_page_plainly() {
    browse(|page| async move { loads_plainly(&page, NEWER_BUILD).await }).await;
}

/// A newer build's answer to a post answered in place swaps in as it came:
/// loading its page plainly would send the post again (`newer_build`,
/// src/islands.rs).
#[tokio::test]
async fn a_newer_builds_answer_to_a_post_swaps_in_without_a_second_post() {
    browse(|page| async move {
        // The refusal's 400, which Chrome logs.
        page.allow_failed_load(400, "/reset");
        page.open(RESET).await?;
        page.mark().await?;
        page.answer_with("/reset", NEWER_BUILD).await?;
        page.count_posts().await?;
        send_reset(&page, "short").await?;
        page.until(
            "the refused form in the region",
            "return document.body.innerText.includes('must be 8 to 128')",
        )
        .await?;
        page.settled().await?;
        // Long enough for a plain load to have started.
        tokio::time::sleep(Duration::from_secs(1)).await;
        assert!(page.in_place().await?, "swapped in, no full load");
        assert_eq!(page.posts().await?, Some(1), "one post");
        Ok(())
    })
    .await;
}

/// A post a second try may cure (the server's error, a gateway's, no
/// answer at all) keeps the form as it was, what was typed too, and says
/// so under it, the address the page's; the next try clears the line
/// (`BusyForm`, src/views/layout.rs). Never loaded plainly, which would
/// send the post twice (`load_plainly`, src/islands.rs).
#[tokio::test]
async fn a_failed_post_keeps_the_form_and_says_so() {
    browse(|page| async move {
        page.allow_logged(NO_ANSWER_LOGGED);
        for (what, answer) in [
            (
                "the server's error",
                "return new Response('<!doctype html><title>500</title>',
                     { status: 500, headers: { 'Content-Type': 'text/html' } });",
            ),
            (
                "a gateway's error",
                "return new Response('<!doctype html><title>502</title><h1>Bad gateway</h1>',
                     { status: 502, headers: { 'Content-Type': 'text/html' } });",
            ),
            (
                "the proxy's own error, a status the form doesn't name",
                "return new Response('<!doctype html><title>522</title><h1>Timed out</h1>',
                     { status: 522, headers: { 'Content-Type': 'text/html' } });",
            ),
            ("no answer", "throw new TypeError('Failed to fetch');"),
        ] {
            page.open(RESET).await?;
            page.mark().await?;
            page.answer_with("/reset", answer).await?;
            page.count_posts().await?;
            send_reset(&page, "long enough to pass").await?;
            page.until(
                &format!("{what}: the form saying it did not go through"),
                &format!(
                    "const line = document.querySelector('main form [role=alert]'); \
                     return !!line && !line.hidden && line.checkVisibility() \
                     && line.textContent.trim() === {NOT_SENT:?}"
                ),
            )
            .await?;
            page.settled().await?;
            tokio::time::sleep(Duration::from_secs(1)).await;
            assert!(page.in_place().await?, "{what}: no full load");
            assert_eq!(page.path().await?, RESET, "{what}: the address the page's");
            assert_eq!(
                page.eval("return document.getElementById('password')?.value")
                    .await?,
                Value::from("long enough to pass"),
                "{what}: what was typed kept"
            );
            // Nothing swapped, so the focus stays where the visitor had it.
            assert_eq!(
                page.eval("return document.activeElement?.id").await?,
                Value::from("password"),
                "{what}: the focus kept"
            );
            assert_eq!(page.posts().await?, Some(1), "{what}: one post");
            assert!(
                !not_loaded_shown(&page).await?,
                "{what}: no page line for a post"
            );
        }
        // The next try, its answer held back: the line gone while it's
        // on its way.
        page.allow_failed_load(400, "/reset");
        page.answer_with(
            "/reset",
            "await new Promise(done => setTimeout(done, 1500));
             return original(...args);",
        )
        .await?;
        send_reset(&page, "long enough to pass").await?;
        page.until(
            "the line cleared while the next try is on its way",
            "const form = document.querySelector('main form');
             return form?.getAttribute('aria-busy') === 'true'
                 && form.querySelector('[role=alert]').hidden",
        )
        .await
    })
    .await;
}

/// A post whose answer never comes ends once its form's own wait has
/// passed, its `hx-config`'s `timeout` (an upload's, `UPLOAD_CONFIG`,
/// src/views/layout.rs), a second here and not htmx's 60: the form says so,
/// and is free for the next try.
#[tokio::test]
async fn a_post_that_hangs_says_so_after_its_forms_own_wait() {
    browse(|page| async move {
        page.allow_logged(OUT_OF_TIME_LOGGED);
        page.open(RESET).await?;
        page.mark().await?;
        page.eval(
            "document.querySelector('main form').setAttribute('hx-config', '{\"timeout\":1000}')",
        )
        .await?;
        page.answer_with("/reset", HANGS).await?;
        send_reset(&page, "long enough to pass").await?;
        page.until_within(
            "the form saying it did not go through, no longer busy",
            &format!(
                "const form = document.querySelector('main form');
                 const line = form?.querySelector('[role=alert]');
                 return !!line && line.checkVisibility() && line.textContent.trim() === {NOT_SENT:?}
                     && form.getAttribute('aria-busy') !== 'true'"
            ),
            Duration::from_secs(15),
        )
        .await?;
        assert!(page.in_place().await?, "no full load");
        assert_eq!(page.path().await?, RESET, "the address the page's");
        Ok(())
    })
    .await;
}

/// What a form says when it didn't go through (`NOT_SENT`,
/// src/views/layout.rs).
const NOT_SENT: &str = "It did not go through. Please try again.";

/// Back with no answer at all, the network gone, loads the page plainly:
/// the address is Back's already, so the browser says what it can
/// (`restore_failed`, src/islands.rs).
#[tokio::test]
async fn back_with_no_answer_loads_the_page_plainly() {
    browse(|page| async move {
        page.allow_logged(NO_ANSWER_LOGGED);
        page.open("/").await?;
        page.mark().await?;
        page.add_link(RESET).await?;
        page.move_to("#e2e-link", RESET).await?;
        assert!(page.in_place().await?, "the move in place");
        page.answer_with("/", "throw new TypeError('Failed to fetch');")
            .await?;
        page.eval("history.back()").await?;
        page.until(
            "the home page loaded plainly",
            "return window.__e2eMark !== true && location.pathname === '/'
                 && document.readyState === 'complete'",
        )
        .await?;
        page.ready().await
    })
    .await;
}

/// Back whose answer never comes, the connection held open, loads the page
/// plainly once htmx's wait has passed, a second here: htmx 4.0.2's own
/// wait can't end Back's request (`back_out_of_time`,
/// src/islands/waiting.rs).
#[tokio::test]
async fn back_that_hangs_loads_the_page_plainly_after_the_wait() {
    browse(|page| async move {
        page.open("/").await?;
        page.mark().await?;
        page.add_link(RESET).await?;
        page.move_to("#e2e-link", RESET).await?;
        assert!(page.in_place().await?, "the move in place");
        page.eval("htmx.config.defaultTimeout = 1000").await?;
        page.answer_with("/", "return new Promise(() => {});")
            .await?;
        page.eval("history.back()").await?;
        page.until(
            "the home page loaded plainly",
            "return window.__e2eMark !== true && location.pathname === '/'
                 && document.readyState === 'complete'",
        )
        .await?;
        page.ready().await
    })
    .await;
}

/// Back answered in time stays in place, the wait passed or not: a page
/// that came is never loaded again under the visitor.
#[tokio::test]
async fn back_answered_in_time_stays_after_the_wait() {
    browse(|page| async move {
        page.open("/").await?;
        page.mark().await?;
        page.add_link(RESET).await?;
        page.move_to("#e2e-link", RESET).await?;
        page.eval("htmx.config.defaultTimeout = 2000").await?;
        page.eval("history.back()").await?;
        page.until(
            "the home page",
            "return location.pathname === '/' && !document.querySelector('#password')",
        )
        .await?;
        page.settled().await?;
        tokio::time::sleep(Duration::from_millis(2500)).await;
        assert!(page.in_place().await?, "Back's page left as it came");
        Ok(())
    })
    .await;
}

/// Whether the line a move that never loaded shows is on the screen.
async fn not_loaded_shown(page: &Page) -> WebDriverResult<bool> {
    Ok(page.eval(&format!("return {NOT_LOADED_SHOWN}")).await? == Value::Bool(true))
}

/// Every `htmx:error` from now on noted in `window.__errored`; one from a
/// link already off the page reaches `document`, and so the window too.
async fn note_errors(page: &Page) -> WebDriverResult<()> {
    page.eval(
        "window.__errored = false;
         addEventListener('htmx:error', () => { window.__errored = true; })",
    )
    .await
    .map(drop)
}

/// A link a later move took off the page is left alone when its own
/// request fails late: the visitor stays on the page they moved to, with
/// no line saying a page didn't load (`move_sender`, src/islands.rs). The
/// failure is held back until the later move is in, and the later move
/// pressed only once the link's request is on its way: two quick taps on
/// the Android tablet lost the first one's click (a probe, 2026-12-08).
#[tokio::test]
async fn a_late_failure_of_a_link_a_move_took_off_the_page_is_left_alone() {
    browse(|page| async move {
        page.allow_logged(NO_ANSWER_LOGGED);
        page.open("/").await?;
        page.mark().await?;
        note_errors(&page).await?;
        page.answer_with(
            RESET,
            "window.__e2eAsked = true;
             await new Promise(done => {
                 const started = Date.now();
                 const wait = () => !document.getElementById('e2e-link') || Date.now() - started > 10000
                     ? done() : setTimeout(wait, 20);
                 wait();
             });
             throw new TypeError('Failed to fetch');",
        )
        .await?;
        page.add_link(RESET).await?;
        page.press("#e2e-link").await?;
        page.until(
            "the link's own request on its way",
            "return window.__e2eAsked === true",
        )
        .await?;
        page.press(HOME_LINK).await?;
        page.until(
            "the link taken off the page by the move home",
            "return !document.getElementById('e2e-link')",
        )
        .await?;
        page.until(
            "the link's own request failed",
            "return window.__errored === true",
        )
        .await?;
        tokio::time::sleep(Duration::from_secs(1)).await;
        assert!(page.in_place().await?, "left in place, not loaded plainly");
        assert_eq!(page.path().await?, "/", "the address the later move's");
        assert!(!not_loaded_shown(&page).await?, "no line for a link gone");
        Ok(())
    })
    .await;
}

/// A link with a request of another method (`hx-delete`) is no move: when
/// that request gets no answer it shows no line saying a page didn't load
/// (`move_sender`, src/islands.rs). It targets the page's region, so only
/// its method keeps the line away. htmx gives such a link its own request
/// in place of the boost, so the attribute is on it before the islands
/// script hands it to htmx.
#[tokio::test]
async fn a_link_of_another_method_with_no_answer_shows_no_line() {
    browse(|page| async move {
        page.allow_logged(NO_ANSWER_LOGGED);
        page.open("/").await?;
        page.mark().await?;
        note_errors(&page).await?;
        page.answer_with(
            RESET,
            "window.__method = args[1]?.method;
             throw new TypeError('Failed to fetch');",
        )
        .await?;
        page.eval(&format!(
            "const a = document.createElement('a');
             a.href = {RESET:?}; a.id = 'e2e-link'; a.textContent = 'e2e';
             a.setAttribute('hx-delete', {RESET:?}); a.setAttribute('hx-target', '#page');
             document.querySelector('main').append(a)"
        ))
        .await?;
        page.press("#e2e-link").await?;
        page.until("the request failed", "return window.__errored === true")
            .await?;
        tokio::time::sleep(Duration::from_secs(1)).await;
        assert_eq!(
            page.eval("return window.__method").await?,
            Value::from("DELETE"),
            "the link's own method sent"
        );
        assert!(page.in_place().await?, "left in place");
        assert_eq!(page.path().await?, "/", "the address unchanged");
        assert!(
            !not_loaded_shown(&page).await?,
            "no line for another method"
        );
        Ok(())
    })
    .await;
}

/// A form put in after the page loaded, as an island may put one in, is
/// sent in place as the page's own are: htmx boosts only what it
/// processes, and the islands script hands it what is added later
/// (public/js/htmx-islands.js).
#[tokio::test]
async fn a_form_put_in_later_is_sent_in_place() {
    browse(|page| async move {
        page.open("/").await?;
        page.mark().await?;
        page.eval(GET_FORM).await?;
        page.move_to("#e2e-form button", RESET).await?;
        assert!(page.in_place().await?, "the form sent in place");
        Ok(())
    })
    .await;
}

/// The held-back answer's address, the browser tests' alone
/// (src/controllers/parts.rs): it answers three seconds late.
const SLOW: &str = "/e2e/slow";

/// Leaving the page while a link's request is still on its way goes where
/// the visitor went, typed or from the page: Firefox and Safari call the
/// request off then, with the same error as no network, which must not
/// act on the page left (`watch_leaving`, src/islands.rs; on iOS, with no
/// `beforeunload`, the line's wait called off by `pagehide`,
/// src/islands/waiting.rs): no line saying a page didn't load, as the page
/// left noted in `sessionStorage` while it was there. The request
/// is a real one, held back by the server.
#[tokio::test]
async fn leaving_while_a_link_waits_goes_where_the_visitor_went() {
    browse(|page| async move {
        // Firefox's words for the request it calls off.
        page.allow_logged("htmx:error: NetworkError when attempting to fetch resource");
        for typed in [true, false] {
            page.open("/").await?;
            page.answer_with(
                RESET,
                &format!("await original({SLOW:?}); return original(...args);"),
            )
            .await?;
            // The line shown on the page left, at any moment before it
            // went, kept past it.
            page.eval(&format!(
                "sessionStorage.removeItem('e2eLine');
                 new MutationObserver(() => {{
                     if ({NOT_LOADED_SHOWN}) sessionStorage.setItem('e2eLine', 'true');
                 }}).observe(document.getElementById('page-not-loaded'), {{ attributes: true }})"
            ))
            .await?;
            page.add_link(RESET).await?;
            page.press("#e2e-link").await?;
            tokio::time::sleep(Duration::from_millis(500)).await;
            if typed {
                page.open("/login").await?;
            } else {
                page.eval("location.href = '/login'").await?;
                page.until(
                    "the sign-in page from the page",
                    "return location.pathname === '/login' && document.readyState === 'complete'",
                )
                .await?;
            }
            // Past the held-back answer: nothing comes after it.
            tokio::time::sleep(Duration::from_secs(4)).await;
            assert_eq!(
                page.path().await?,
                "/login",
                "typed: {typed}, where the visitor went"
            );
            assert_ne!(
                page.eval("return sessionStorage.getItem('e2eLine')")
                    .await?,
                Value::from("true"),
                "typed: {typed}, no line on the page left"
            );
        }
        Ok(())
    })
    .await;
}

/// The page left while a link waits, back from the browser's cache of
/// pages for Back, shows no line: `pagehide` hid it as the page went
/// (src/islands/waiting.rs). On iOS, which fires no `beforeunload`, the
/// held-back address typed shows the line on the page left until it
/// arrives. Skipped where Back loads the page again, with nothing kept to
/// check.
#[tokio::test]
async fn the_page_left_while_a_link_waits_comes_back_with_no_line() {
    browse(|page| async move {
        page.allow_logged("htmx:error: NetworkError when attempting to fetch resource");
        // Chrome 124 shows the held-back plain text in a `<pre>` styled
        // inline (`word-wrap: break-word; white-space: pre-wrap;`, this
        // hash), which the site's CSP refuses; newer Chromes log nothing.
        page.allow_logged("'sha256-4Su6mBWzEIFnH4pAGMOuaeBrstwJN4Z3pq/s1Kn4/KQ='");
        page.open("/").await?;
        // Held twice as long as the typed address: Chrome keeps the
        // page's requests going until that one answers.
        page.answer_with(
            RESET,
            &format!(
                "await original({SLOW:?}); await original({SLOW:?}); return original(...args);"
            ),
        )
        .await?;
        page.eval(
            "sessionStorage.removeItem('e2eBack');
             addEventListener('pageshow', event => {
                 if (event.persisted) sessionStorage.setItem('e2eBack', 'kept');
             })",
        )
        .await?;
        page.add_link(RESET).await?;
        page.press("#e2e-link").await?;
        tokio::time::sleep(Duration::from_millis(500)).await;
        // Typed, as `page.open` does; the held-back answer is no page of
        // the app's, so nothing waits for its islands.
        page.driver.goto(page.url(SLOW)).await?;
        page.until(
            "the held-back address",
            &format!("return location.pathname === {SLOW:?}"),
        )
        .await?;
        page.eval("history.back()").await?;
        page.until(
            "the page left, back",
            "return location.pathname === '/' && document.readyState === 'complete'",
        )
        .await?;
        if page
            .eval("return sessionStorage.getItem('e2eBack')")
            .await?
            != "kept"
        {
            page.skip("Back loads the page again here: no page kept to check");
            return Ok(());
        }
        // Past the line's wait, had it run on.
        tokio::time::sleep(Duration::from_secs(1)).await;
        assert!(!not_loaded_shown(&page).await?, "no line on the page back");
        Ok(())
    })
    .await;
}

/// An address typed while Back's page is on its way goes there: the
/// browser calls Back's request off as it is left, with no network's
/// error, and Back's plain load must not take the visitor back
/// (`restore_lost`, src/islands.rs; iOS fires no `beforeunload`, so its
/// wait, called off by `pagehide`). The request is a real one, held back
/// by the server.
#[tokio::test]
async fn typing_an_address_while_back_waits_goes_there() {
    browse(|page| async move {
        page.allow_logged("htmx:error: NetworkError when attempting to fetch resource");
        page.open("/").await?;
        page.mark().await?;
        page.add_link(RESET).await?;
        page.move_to("#e2e-link", RESET).await?;
        page.answer_with(
            "/",
            &format!("await original({SLOW:?}); return original(...args);"),
        )
        .await?;
        page.eval("history.back()").await?;
        tokio::time::sleep(Duration::from_millis(500)).await;
        // Typed, as `page.open` does, once: `open` tries again where the
        // address isn't reached, which would hide the plain load.
        page.driver.goto(page.url("/login")).await?;
        // Past the held-back answer and the wait: nothing comes after.
        tokio::time::sleep(Duration::from_secs(4)).await;
        assert_eq!(page.path().await?, "/login", "where the visitor went");
        Ok(())
    })
    .await;
}

/// A reload comes back where the page was scrolled: the scroll kept in the
/// history entry once scrolling rests, and put back as the page loads
/// (`take_scroll_over`, src/islands.rs), the browser's own restoration off.
#[tokio::test]
async fn a_reload_comes_back_where_it_was_scrolled() {
    browse(|page| async move {
        page.viewport(800, 300).await?;
        page.open(RESET).await?;
        page.eval(
            "document.documentElement.style.scrollBehavior = 'auto';
             window.scrollTo(0, document.documentElement.scrollHeight);
             document.documentElement.style.scrollBehavior = ''",
        )
        .await?;
        let before = page.eval("return window.scrollY").await?;
        let before = before.as_f64().unwrap_or_default();
        if before == 0.0 && page.browser.screen().is_some() {
            page.skip("the reset page fits this device's screen: no scroll to put back");
            return Ok(());
        }
        assert!(before > 0.0, "the reset page scrolls in 300 pixels");
        page.until(
            "the scroll kept in the entry",
            &format!("return Math.abs((history.state?.pageScroll ?? -1) - {before}) < 2"),
        )
        .await?;
        page.reload().await?;
        page.until(
            "the scroll put back",
            &format!("return Math.abs(window.scrollY - {before}) < 2"),
        )
        .await
    })
    .await;
}

/// A move to an address with a `#` is left where it went: `Navigation`'s
/// second "to the top", a frame after the swap, is for a move without one
/// (`to_the_top`, src/islands/scroll.rs). A scroll made in the frame the swap
/// lands stands with the `#`, and goes back to the top without it.
#[tokio::test]
async fn a_move_to_an_anchor_is_left_where_it_went() {
    browse(|page| async move {
        page.viewport(800, 300).await?;
        for (href, anchored) in [
            (format!("{RESET}#password"), true),
            (RESET.to_owned(), false),
        ] {
            page.open("/").await?;
            page.add_link(&href).await?;
            // Registered before `Navigation`'s frame, so it runs first.
            page.eval(
                "document.addEventListener('htmx:after:swap', () => requestAnimationFrame(() => {
                     document.documentElement.style.scrollBehavior = 'auto';
                     window.scrollTo(0, document.documentElement.scrollHeight);
                 }), { once: true })",
            )
            .await?;
            page.move_to("#e2e-link", RESET).await?;
            let deepest = page
                .eval("return document.documentElement.scrollHeight - window.innerHeight")
                .await?;
            if deepest.as_f64().unwrap_or_default() < 1.0 && page.browser.screen().is_some() {
                page.skip("the reset page fits this device's screen: no scroll to keep");
                return Ok(());
            }
            if anchored {
                tokio::time::sleep(Duration::from_millis(500)).await;
                assert!(
                    page.eval("return location.hash === '#password' && window.scrollY > 0")
                        .await?
                        == Value::Bool(true),
                    "the move with a # left where it went"
                );
            } else {
                page.until(
                    "the move without a # at its top",
                    "return window.scrollY === 0",
                )
                .await?;
            }
        }
        Ok(())
    })
    .await;
}

#[tokio::test]
async fn a_refused_form_swaps_in_and_keeps_the_address() {
    browse(|page| async move {
        // The refusal's 400, which Chrome logs.
        page.allow_failed_load(400, "/reset");
        page.open(RESET).await?;
        page.mark().await?;
        // As Enter in the field sends it: the focus in the field.
        page.eval(
            "const field = document.getElementById('password');
             field.value = 'short'; field.focus();
             field.form.requestSubmit()",
        )
        .await?;
        page.until(
            "the refused form in the region",
            "return document.body.innerText.includes('must be 8 to 128')",
        )
        .await?;
        assert!(page.in_place().await?, "no full load");
        assert_eq!(page.path().await?, RESET, "the address stays the page's");
        page.settled().await?;
        assert_eq!(
            page.eval("return document.activeElement?.id").await?,
            Value::from("password"),
            "the focus in the field for the next try, not on <main>"
        );
        // The refusal in red: the line and the field's thicker border.
        let look = "const line = getComputedStyle(document.getElementById('password-problem'));
             const field = getComputedStyle(document.getElementById('password'));
             return { line: line.color, border: field.borderTopColor, width: field.borderTopWidth,
                      text: getComputedStyle(document.body).color }";
        let refused = page.eval(look).await?;
        assert_eq!(
            refused["border"], refused["line"],
            "the field's border the line's colour: {refused}"
        );
        assert_ne!(
            refused["line"], refused["text"],
            "not the text's: {refused}"
        );
        assert_eq!(refused["width"], "2px", "{refused}");
        // Put right, the mark and the line go together, as a change of the
        // field does.
        page.eval(
            "const field = document.getElementById('password');
             field.value = 'long enough to pass';
             field.dispatchEvent(new Event('change', { bubbles: true }))",
        )
        .await?;
        page.until(
            "the refusal's line and mark gone",
            "const line = document.getElementById('password-problem');
             return document.getElementById('password').getAttribute('aria-invalid') !== 'true'
                 && !!line && getComputedStyle(line).visibility === 'hidden'",
        )
        .await?;
        let cleared = page.eval(look).await?;
        assert_ne!(
            cleared["border"], refused["border"],
            "the field's own border back: {cleared}"
        );
        assert_eq!(cleared["width"], "1px", "{cleared}");
        Ok(())
    })
    .await;
}

/// A second press while the form is on its way sends nothing: htmx 4's
/// default queues one more request (`queue first`), which would post the
/// reset again with a token the first post used up, and swap "expired"
/// over "changed". The form drops it (`hx-sync`).
#[tokio::test]
async fn a_second_press_sends_no_second_post() {
    browse(|page| async move {
        // The e2e token is no real one: the post is refused as expired.
        page.allow_failed_load(400, "/reset");
        page.open(RESET).await?;
        page.mark().await?;
        page.count_posts().await?;
        page.eval(
            "const field = document.getElementById('password');
             field.value = 'long enough to pass';
             field.form.requestSubmit();
             field.form.requestSubmit()",
        )
        .await?;
        page.until(
            "the answer in the region",
            "return !document.querySelector('main form')",
        )
        .await?;
        page.settled().await?;
        // Long enough for a queued second post to have gone out.
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        assert_eq!(page.posts().await?, Some(1), "one press, one post");
        Ok(())
    })
    .await;
}

/// While the form is on its way, slower than 200 ms, it's `aria-busy` and
/// its button takes the `busy:` look, faded and out of the pointer's
/// reach, never `disabled`, so the keyboard's focus stays on it; the
/// answer's page holds neither. The
/// answer held back a second and a half in the page
/// ([`Page::answer_with`]), so every browser runs it.
#[tokio::test]
async fn a_sent_form_looks_busy_until_its_answer() {
    browse(|page| async move {
        // The e2e token is no real one: the post is refused as expired.
        page.allow_failed_load(400, "/reset");
        page.open(RESET).await?;
        let button = "document.querySelector('main form [type=submit]')";
        let idle = page
            .text(&format!("return getComputedStyle({button}).opacity"))
            .await?;
        // A slow answer: longer than the look's delay.
        page.answer_with(
            "/reset",
            "await new Promise(done => setTimeout(done, 1500));
             return original(...args);",
        )
        .await?;
        page.eval(
            "const field = document.getElementById('password');
             field.value = 'long enough to pass';
             field.form.requestSubmit()",
        )
        .await?;
        page.until(
            "the form busy, its button faded and out of the pointer's reach, still enabled",
            &format!(
                "return document.querySelector('main form')?.getAttribute('aria-busy') === 'true'
                     && getComputedStyle({button}).opacity !== {idle:?}
                     && getComputedStyle({button}).pointerEvents === 'none'
                     && !{button}.disabled"
            ),
        )
        .await?;
        page.until(
            "the answer in the region",
            "return !document.querySelector('main form')",
        )
        .await?;
        page.settled().await?;
        assert_eq!(
            page.eval("return !!document.querySelector('[aria-busy=true], .htmx-request')")
                .await?,
            Value::Bool(false),
            "nothing busy left after the answer"
        );
        Ok(())
    })
    .await;
}

#[tokio::test]
async fn a_gateway_error_loads_the_link_plainly() {
    browse(|page| async move {
        loads_plainly(
            &page,
            "return new Response('<!doctype html><title>502</title><h1>Bad gateway</h1>',
                 { status: 502, headers: { 'Content-Type': 'text/html' } });",
        )
        .await
    })
    .await;
}

/// A gateway's page with a status the region shows (a 500 from in front of
/// the app, naming no build) loads the link plainly, never an empty page
/// (`answer_build`, src/islands.rs).
#[tokio::test]
async fn a_gateways_page_with_a_page_status_loads_the_link_plainly() {
    browse(|page| async move {
        loads_plainly(
            &page,
            "return new Response('<!doctype html><title>500</title><h1>Origin error</h1>',
                 { status: 500, headers: { 'Content-Type': 'text/html' } });",
        )
        .await
    })
    .await;
}

/// A move fetches no WASM again: the main file and the lazy island's come
/// once, at the first load, however many moves follow.
#[tokio::test]
async fn a_move_fetches_no_wasm_again() {
    browse(|page| async move {
        page.open("/").await?;
        page.mark().await?;
        let loaded = page.wasm_settled().await?;
        page.add_link(RESET).await?;
        page.move_to("#e2e-link", RESET).await?;
        page.move_to(HOME_LINK, "/").await?;
        assert!(page.in_place().await?, "every move in place");
        assert!(page.says("Islands: running").await?, "the lazy island back");
        assert_eq!(page.wasm_settled().await?, loaded, "no WASM fetched again");
        Ok(())
    })
    .await;
}

/// A move starts the new page at its top at once (`show:top`,
/// src/views/layout.rs), never passing below where the page stood on the
/// way: every scroll of the move recorded by the page. A device's screen
/// can't be made shorter: where the reset page fits it, skipped.
#[tokio::test]
async fn a_move_starts_at_the_top_at_once_never_below() {
    browse(|page| async move {
        page.viewport(800, 300).await?;
        page.open(RESET).await?;
        page.add_link("/").await?;
        page.eval(
            "document.documentElement.style.scrollBehavior = 'auto';
             document.getElementById('e2e-link').scrollIntoView({ block: 'end' });
             document.documentElement.style.scrollBehavior = ''",
        )
        .await?;
        let from = page.eval("return Math.round(window.scrollY)").await?;
        let from = from.as_i64().unwrap_or_default();
        if from == 0 && page.browser.screen().is_some() {
            page.skip("the reset page fits this device's screen: no scroll to start from");
            return Ok(());
        }
        assert!(from > 0, "the reset page scrolls in 300 pixels");
        // The link's own click: no scroll of the harness's on the way.
        page.eval(
            "window.__scrolls = [];
             addEventListener('scroll', () => window.__scrolls.push(Math.round(scrollY)), { passive: true });
             document.getElementById('e2e-link').click()",
        )
        .await?;
        page.until("home", "return location.pathname === '/'")
            .await?;
        page.settled().await?;
        page.until("home at its top", "return window.scrollY === 0")
            .await?;
        let scrolls = page.eval("return window.__scrolls").await?;
        let deepest = scrolls
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_i64)
            .max()
            .unwrap_or(0);
        assert!(
            deepest <= from,
            "the move passed below where the page stood ({from}): {scrolls}"
        );
        Ok(())
    })
    .await;
}

/// A desktop's move is asked for at the mouse's press, before the click
/// (`PRELOAD`, src/views/layout.rs), and a hover asks nothing: one request
/// a move, the click taking the press's. Counted where the requests leave,
/// `window.fetch` wrapped: Chrome lists a request among the page's
/// resources only once its answer is read, and the press's waits unread
/// for the click (a probe, 2026-10-29). A real mouse's: Safari's driver and
/// the devices skip it.
#[tokio::test]
async fn a_desktop_move_is_asked_for_at_the_press_and_a_hover_asks_nothing() {
    browse(|page| async move {
        if page.browser.is_safari() || page.browser.screen().is_some() {
            page.skip("no real mouse to hover and press with");
            return Ok(());
        }
        page.open("/").await?;
        page.add_link(RESET).await?;
        page.eval(&format!(
            "window.__asked = 0;
             const original = window.fetch.bind(window);
             window.fetch = (...args) => {{
                 const u = new URL(typeof args[0] === 'string' ? args[0] : args[0].url, location.href);
                 if (u.pathname + u.search === {RESET:?}) window.__asked++;
                 return original(...args);
             }}"
        ))
        .await?;
        let asked = "return window.__asked";
        page.hover("#e2e-link").await?;
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert_eq!(
            page.eval(asked).await?,
            Value::from(0),
            "a hover asks nothing"
        );
        let at = page.hold("#e2e-link").await?;
        page.until("asked at the press", "return window.__asked === 1")
            .await?;
        assert_eq!(
            page.path().await?,
            "/",
            "still home while the button is down"
        );
        page.let_go(at).await?;
        page.until(
            "the reset page",
            &format!("return location.pathname + location.search === {RESET:?}"),
        )
        .await?;
        page.settled().await?;
        assert_eq!(page.eval(asked).await?, Value::from(1), "one request a move");
        Ok(())
    })
    .await;
}

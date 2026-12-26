//! The app: the window tauri.conf.json describes, on every platform. It
//! opens the start page built into the app (`offline/index.html`), which
//! hands over to the site as soon as its `/up` answers `ok`
//! (src/controllers/up.rs), and until then says why not: no internet, or
//! the site not reachable. The page then is the live site, so every deploy
//! shows at once and the app itself rarely changes. The site gets no access
//! to the device: no Tauri command is exposed to it (no capabilities file),
//! and a page's script that asks for the camera, the microphone or another
//! permission is refused (`watched`). The account's picture field still
//! offers the iPhone's "Take Photo", the system's own picker. An address
//! the page follows that is not the site's goes to the system instead of
//! the webview (`destination`): a call, a mail, a text or another app's
//! link to that app, which the webview cannot open and shows its error page
//! with no way back (Android, in an islands app on this stack, 2026-10-29),
//! and another site to the browser, from which there was no way back
//! either. Any other scheme (`file:`, `intent:`) goes nowhere: the system
//! opens only the ones named in `SYSTEM_SCHEMES`. On Android the status bar
//! takes the page's colour as each page loads (`page_loaded`), read by a
//! script of `in-page/` (`in_page`).

mod in_page;

#[cfg(desktop)]
use tauri::WebviewUrl;
#[cfg(desktop)]
use tauri::webview::NewWindowResponse;
use tauri::webview::{PageLoadEvent, PermissionResponse};
use tauri::{AppHandle, Url, WebviewWindow, WebviewWindowBuilder, utils::config::WindowConfig};
use tauri_plugin_opener::OpenerExt;

/// Starts the app. The phones call it through `mobile_entry_point`, which
/// takes a function that returns nothing, so a failure to start is written
/// to the log rather than returned. The window is the config's
/// (`"create": false` there), built here so its navigation can be watched.
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let started = tauri::Builder::default()
        // Without the plugin's own script for links to a new tab: it caught
        // their click and asked the app over IPC, which the site may not, so
        // such a link did nothing (an islands app on this stack, 2026-10-29).
        // It now navigates like any other and `on_navigation` hands it over.
        .plugin(
            tauri_plugin_opener::Builder::new()
                .open_js_links_on_click(false)
                .build(),
        )
        // The iOS app's word in its user agent (`app-mark/`), WebKit's own
        // read by the in-page `agent`; empty elsewhere, Android's in
        // MainActivity.kt.
        .plugin(tauri_plugin_app_mark::init(in_page::agent()))
        .setup(|app| {
            let Some(window) = app.config().app.windows.first().cloned() else {
                return Err("tauri.conf.json describes no window".into());
            };
            // The site the start page opens, the one address its CSP lets
            // it ask (`connect-src`): the same in a build `cargo xtask screens`
            // points elsewhere.
            let site = app
                .config()
                .app
                .security
                .csp
                .as_ref()
                .and_then(|csp| site_of(&csp.to_string()));
            watched(app.handle(), &window, site)?.build()?;
            Ok(())
        })
        .run(tauri::generate_context!());
    if let Err(error) = started {
        eprintln!("the app could not start: {error}");
    }
}

/// The window `config` describes, its navigation watched: an address the
/// page follows goes where [`destination`] says, and on the desktops a link
/// to a new tab too ([`new_window`]). A permission a page's script asks for
/// is refused: with no hook wry grants it on Apple's webview (0.58.2), which
/// also reads no `Permissions-Policy`. Every window of the app is built
/// here, the first and the ones a link opens.
fn watched<'a>(
    handle: &'a AppHandle,
    config: &WindowConfig,
    site: Option<Url>,
) -> tauri::Result<WebviewWindowBuilder<'a, tauri::Wry, AppHandle>> {
    let builder = WebviewWindowBuilder::from_config(handle, config)?;
    #[cfg(desktop)]
    let builder = {
        let (handle, config, site) = (handle.clone(), config.clone(), site.clone());
        builder
            .on_new_window(move |url, _features| new_window(&handle, &config, site.as_ref(), &url))
    };
    let handle = handle.clone();
    Ok(builder
        .on_navigation(move |url| match destination(url, site.as_ref()) {
            Destination::App => true,
            Destination::Nowhere => {
                eprintln!("{url} not opened: neither the app's nor one the system opens");
                false
            }
            Destination::System => {
                to_system(&handle, url);
                false
            }
        })
        .on_permission_request(|_, _| PermissionResponse::Deny)
        .on_page_load(|window, payload| {
            if payload.event() == PageLoadEvent::Finished {
                page_loaded(&window);
            }
        }))
}

/// `url` handed to the system: the browser, or the app its scheme is for.
/// Off the thread the hooks run on: Android calls them on its UI thread,
/// where the opener's own Kotlin then waits to run, and the two waited for
/// each other, the app frozen (an islands app on this stack, 2026-10-29).
fn to_system(handle: &AppHandle, url: &Url) {
    let (handle, address) = (handle.clone(), url.to_string());
    tauri::async_runtime::spawn_blocking(move || {
        if let Err(error) = handle.opener().open_url(&address, None::<&str>) {
            eprintln!("{address} could not be handed to the system: {error}");
        }
    });
}

/// A link to a new tab, on the desktops (Tauri's hook has none on the
/// phones, where an outside one reaches `on_navigation` first): another
/// site's to the system, as any other address; the site's own in a second
/// window of the app's, its new tab, so the page it was followed from (a
/// form half filled) stays where it was. The site has no such link of its
/// own (`no_page_opens_a_new_tab`, tests/one_job.rs, a step beside a form
/// being a dialog); the hook stays for one that comes. That window is the
/// first's, from its config, its hooks the same ([`watched`]); the webview's own new
/// window refused either way. Windows' webview did nothing with such a
/// link without this hook, and Apple's opened no window for the site's own
/// (an islands app on this stack, 2026-11-03). Untested here on Windows and
/// on a Linux desktop.
#[cfg(desktop)]
fn new_window(
    handle: &AppHandle,
    config: &WindowConfig,
    site: Option<&Url>,
    url: &Url,
) -> NewWindowResponse<tauri::Wry> {
    use std::sync::atomic::{AtomicUsize, Ordering};

    static OPENED: AtomicUsize = AtomicUsize::new(0);
    match destination(url, site) {
        Destination::System => to_system(handle, url),
        Destination::Nowhere => {
            eprintln!("{url} not opened: neither the app's nor one the system opens");
        }
        Destination::App => {
            let mut tab = config.clone();
            tab.label = format!("tab-{}", OPENED.fetch_add(1, Ordering::Relaxed) + 1);
            tab.url = WebviewUrl::External(url.clone());
            if let Err(error) = watched(handle, &tab, site.cloned()).and_then(|tab| tab.build()) {
                eprintln!("{url} could not open in a window of its own: {error}");
            }
        }
    }
    NewWindowResponse::Deny
}

/// Android's activity told the page loaded and handed the scripts it runs
/// in the page (`in_page::EVERY`): its status bar takes the page's own
/// `theme-color`, the gradient under the clock, and the page its bars' room
/// (`MainActivity.pageLoaded`, in `gen/android`). Asked of the activity
/// through wry's queue to the webview's thread: nothing here waits on
/// Android's UI thread, which this hook runs on (the opener's lesson
/// above).
#[cfg(target_os = "android")]
fn page_loaded(window: &WebviewWindow) {
    let asked = window.with_webview(|webview| {
        webview.jni_handle().exec(|env, activity, _webview| {
            let told = env.new_string(in_page::EVERY.as_str()).and_then(|scripts| {
                env.call_method(
                    activity,
                    "pageLoaded",
                    "(Ljava/lang/String;)V",
                    &[(&scripts).into()],
                )
            });
            if told.is_err() {
                // A Java exception left pending would fail the next JNI call.
                let _ = env.exception_clear();
                eprintln!("the activity could not be told the page loaded");
            }
        });
    });
    if let Err(error) = asked {
        eprintln!("the activity could not be told the page loaded: {error}");
    }
}

/// Elsewhere the system draws behind its bars itself: iOS blurs the page
/// under the status bar, the desktops have none over the page.
#[cfg(not(target_os = "android"))]
fn page_loaded(_window: &WebviewWindow) {}

/// Cloudflare's challenge, which a site behind Cloudflare may show before
/// its pages: its box is a frame of this host's, and Apple's webviews ask
/// this hook about every frame, so it stays in the app or the challenge
/// could never pass. The site's own pages hold no frame (their CSP's
/// `default-src 'none'`).
const CHALLENGE_HOST: &str = "challenges.cloudflare.com";

/// The site's origin in the app's CSP: its `connect-src`'s address.
fn site_of(csp: &str) -> Option<Url> {
    csp.split(';')
        .find_map(|directive| directive.trim().strip_prefix("connect-src "))
        .and_then(|sources| sources.split_whitespace().next())
        .and_then(|source| Url::parse(source).ok())
}

/// The schemes the system opens for the app: a call, a mail, a text. A
/// link to another app (`viber:`, `whatsapp:`, `tg:`) needs its scheme
/// here; any other goes nowhere.
const SYSTEM_SCHEMES: [&str; 3] = ["tel", "mailto", "sms"];

/// Where an address the page follows goes.
#[derive(Debug, PartialEq, Eq)]
enum Destination {
    /// The webview: the site, the start page, a frame's own.
    App,
    /// The system, which opens it in its own app, the app staying where it
    /// was: a call, a mail, a text, a messenger, another site in the
    /// browser.
    System,
    /// Neither: a scheme no link on the site has a reason to use (`file:`,
    /// `intent:`, `smb:`), which only an attacker's page would follow.
    Nowhere,
}

/// Where an address the page follows goes: a scheme in [`SYSTEM_SCHEMES`]
/// to the system, which only that app can open; a web address on another
/// host than `site`'s to the browser. The start page (`tauri:`, Android's
/// `tauri.localhost`), a frame's `about:`, `data:` and `blob:` and
/// Cloudflare's challenge stay; with no site known, every web address
/// stays. Any other scheme goes nowhere.
fn destination(url: &Url, site: Option<&Url>) -> Destination {
    match url.scheme() {
        "http" | "https" => {
            let host = url.host_str();
            let ours = host == Some("tauri.localhost")
                || host == Some(CHALLENGE_HOST)
                || site.is_none_or(|site| site.origin() == url.origin());
            if ours {
                Destination::App
            } else {
                Destination::System
            }
        }
        "tauri" | "asset" | "ipc" | "about" | "data" | "blob" => Destination::App,
        scheme if SYSTEM_SCHEMES.contains(&scheme) => Destination::System,
        _ => Destination::Nowhere,
    }
}

#[cfg(test)]
mod tests {
    use super::{Destination, destination, site_of};
    use tauri::Url;

    fn url(address: &str) -> Url {
        Url::parse(address).expect("an address")
    }

    #[test]
    fn the_site_is_the_csps_connect_src() {
        let csp = "default-src 'none'; connect-src https://example.com; script-src 'self'";
        assert_eq!(site_of(csp), Some(url("https://example.com")));
        assert_eq!(site_of("default-src 'none'"), None);
    }

    #[test]
    fn another_app_or_another_site_goes_to_the_system_and_the_site_stays() {
        let site = url("https://example.com");
        for address in [
            "tel:+15550100",
            "mailto:hello@example.com",
            "sms:?&body=Hello",
            "https://wa.me/?text=Hello",
            "https://www.facebook.com/sharer/sharer.php?u=x",
            "https://maps.app.goo.gl/abc",
            "http://example.com/",
        ] {
            assert_eq!(
                destination(&url(address), Some(&site)),
                Destination::System,
                "{address} to the system"
            );
        }
        for address in [
            "https://example.com/reset",
            "tauri://localhost/index.html",
            "http://tauri.localhost/index.html",
            "https://challenges.cloudflare.com/cdn-cgi/challenge-platform/x",
            "about:blank",
        ] {
            assert_eq!(
                destination(&url(address), Some(&site)),
                Destination::App,
                "{address} in the app"
            );
        }
        assert_eq!(
            destination(&url("https://wa.me/"), None),
            Destination::App,
            "no site known, the web stays"
        );
    }

    /// The system opens only the schemes the app names: a local file, an
    /// Android intent or a network share from an injected link opens
    /// nowhere (docs/security.md, the review of 2026-10-31).
    #[test]
    fn a_scheme_the_app_doesnt_name_goes_nowhere() {
        let site = url("https://example.com");
        for address in [
            "file:///etc/passwd",
            "intent://scan/#Intent;scheme=zxing;end",
            "smb://host/share",
            "javascript:alert(1)",
        ] {
            assert_eq!(
                destination(&url(address), Some(&site)),
                Destination::Nowhere,
                "{address} nowhere"
            );
        }
    }

    /// The opener's own script for links to a new tab stays off (`run`):
    /// it caught their click and asked the app over IPC, which the site may
    /// not, and such a link did nothing (an islands app on this stack,
    /// 2026-10-29). The plugin's `init` turns it on. Read from this file's
    /// code above its tests.
    #[test]
    fn the_opener_leaves_links_to_a_new_tab_to_on_navigation() {
        let code = include_str!("lib.rs")
            .split("#[cfg(test)]")
            .next()
            .unwrap_or_default();
        assert!(
            !code.contains("tauri_plugin_opener::init()"),
            "the opener set up by init(), its link script on"
        );
        assert!(
            code.contains(".open_js_links_on_click(false)"),
            "the opener's link script not turned off"
        );
    }

    /// On the desktops a link to a new tab goes through `new_window`,
    /// which `watched` wires to Tauri's hook for every window it builds,
    /// and the webview's own new window is refused whatever the link, the
    /// site's own opened in a window of the app's with the same hooks
    /// (an islands app on this stack, 2026-11-03: Windows' webview had
    /// done nothing with such a link). Read from this file's code above its
    /// tests.
    #[test]
    fn the_desktops_links_to_a_new_tab_go_through_new_window() {
        let code = include_str!("lib.rs")
            .split("#[cfg(test)]")
            .next()
            .unwrap_or_default();
        let body = |definition: &str| {
            code.split_once(definition)
                .and_then(|(_, rest)| rest.split_once("\n}\n"))
                .map(|(body, _)| body)
                .unwrap_or_default()
        };
        let watched = body("fn watched<");
        let gate = watched.find("#[cfg(desktop)]");
        let hook = watched.find(".on_new_window(");
        assert!(
            gate.zip(hook).is_some_and(|(gate, hook)| gate < hook)
                && watched.contains("new_window(&handle"),
            "the desktops' new-tab hook not wired to new_window in watched"
        );
        assert!(
            body("fn new_window(")
                .trim_end()
                .ends_with("NewWindowResponse::Deny"),
            "new_window lets the webview's own window through"
        );
    }

    /// A long press on a link shows no preview card in the app: the
    /// iPhone's and the Mac's webview offer one by default
    /// (`allowLinkPreview`, WKWebView's `allowsLinkPreview`), a browser's
    /// way that told the app was a website (an islands app on this stack,
    /// 2026-11-07).
    #[test]
    fn a_long_press_on_a_link_shows_no_preview() {
        let config = include_str!("../tauri.conf.json");
        let window = config
            .split_once("\"windows\"")
            .and_then(|(_, rest)| rest.split_once(']'))
            .map(|(window, _)| window)
            .expect("the window's config");
        assert!(
            window.contains("\"allowLinkPreview\": false"),
            "the window's link preview off:\n{window}"
        );
    }

    /// Every method of the activity Rust calls by name over JNI is kept in
    /// the Android release build, whose R8 removes what no Kotlin calls
    /// (`proguard-rules.pro`): each name a `call_method` here passes named
    /// in the keep rule and declared in the activity, and the rule among
    /// the release build's files.
    #[test]
    fn androids_release_keeps_every_method_rust_calls() {
        let source = include_str!("lib.rs");
        let call = concat!("call_", "method(");
        let mut called: Vec<&str> = source
            .split(call)
            .skip(1)
            .filter_map(|after| after.split('"').nth(1))
            .collect();
        called.sort_unstable();
        called.dedup();
        assert!(!called.is_empty(), "no call_method found");
        let rules = include_str!("../gen/android/app/proguard-rules.pro");
        let kept = rules
            .split("-keepclassmembers class com.example.app.MainActivity {")
            .nth(1)
            .and_then(|rest| rest.split('}').next())
            .expect("the activity's keep rule");
        let kotlin =
            include_str!("../gen/android/app/src/main/java/com/example/app/MainActivity.kt");
        for name in &called {
            assert!(
                kept.contains(&format!(" {name}(")),
                "{name} called over JNI and not kept: {kept}"
            );
            assert!(
                kotlin.contains(&format!("fun {name}(")),
                "{name} not in the activity"
            );
        }
        let gradle = include_str!("../gen/android/app/build.gradle.kts");
        assert!(
            gradle.contains("include(\"**/*.pro\")"),
            "the release build reads every .pro file"
        );
        // And by the signature Rust calls it with: the keep rule's and the
        // Kotlin's parameters and return the JNI signature's, a method R8
        // kept under another signature as missing as one not kept (a sister
        // project's, `/alignment` guards 126, 2026-12-14).
        let java = |code: u8| match code {
            b'I' => "int",
            b'Z' => "boolean",
            b'V' => "void",
            _ => "",
        };
        let kotlin_type = |java: &str| match java {
            "int" => "Int",
            "boolean" => "Boolean",
            "java.lang.String" => "String",
            _ => "",
        };
        let mut signed: Vec<(&str, &str)> = source
            .split(call)
            .skip(1)
            .filter_map(|after| {
                let mut quoted = after.split('"').skip(1).step_by(2);
                Some((quoted.next()?, quoted.next()?))
            })
            .collect();
        signed.sort_unstable();
        signed.dedup();
        assert_eq!(
            signed.len(),
            called.len(),
            "one signature a name: {signed:?}"
        );
        for (name, signature) in signed {
            let (parameters, returns) = signature
                .strip_prefix('(')
                .and_then(|rest| rest.split_once(')'))
                .unwrap_or_else(|| panic!("{name}: {signature} is no JNI signature"));
            let mut types = Vec::new();
            let mut rest = parameters;
            while let Some(code) = rest.bytes().next() {
                if code == b'L' {
                    let (class, after) = rest[1..]
                        .split_once(';')
                        .unwrap_or_else(|| panic!("{name}: {signature}"));
                    types.push(class.replace('/', "."));
                    rest = after;
                } else {
                    assert!(!java(code).is_empty(), "{name}: {signature}'s {code}");
                    types.push(java(code).to_owned());
                    rest = &rest[1..];
                }
            }
            let returns = java(returns.bytes().next().unwrap_or_default());
            let rule = format!("public {returns} {name}({});", types.join(", "));
            assert!(
                kept.contains(&rule),
                "{name} called as {signature}, not kept as {rule}: {kept}"
            );
            let declared: Vec<&str> = kotlin
                .split_once(&format!("fun {name}("))
                .and_then(|(_, rest)| rest.split_once(')'))
                .map(|(declared, _)| declared)
                .unwrap_or_default()
                .split(',')
                .filter_map(|parameter| parameter.split_once(':'))
                .map(|(_, kind)| kind.trim())
                .collect();
            let expected: Vec<&str> = types.iter().map(|class| kotlin_type(class)).collect();
            assert_eq!(declared, expected, "{name}'s Kotlin parameters");
            let after = kotlin
                .split_once(&format!("fun {name}("))
                .and_then(|(_, rest)| rest.split_once(')'))
                .map(|(_, after)| after.trim_start())
                .unwrap_or_default();
            assert!(
                returns == "void" && after.starts_with('{'),
                "{name} returns nothing in Kotlin, as Rust calls it"
            );
        }
    }

    /// Gradle's download is checked against its published sum, so a
    /// tampered one never builds the app: a version bump takes its sum with
    /// it (`https://services.gradle.org/distributions/<zip>.sha256`).
    #[test]
    fn gradles_download_is_checked() {
        let wrapper = include_str!("../gen/android/gradle/wrapper/gradle-wrapper.properties");
        assert!(
            wrapper.contains("distributionUrl=https\\://services.gradle.org/"),
            "Gradle's own address"
        );
        let sum = wrapper
            .lines()
            .find_map(|line| line.strip_prefix("distributionSha256Sum="))
            .expect("no distributionSha256Sum");
        assert!(
            sum.len() == 64 && sum.bytes().all(|byte| byte.is_ascii_hexdigit()),
            "a SHA-256: {sum}"
        );
    }

    /// Back reaches androidx's dispatcher on every Android the app runs on,
    /// where Tauri's `AppPlugin` takes it first: Android 13 to 15 only where
    /// the manifest asks, 16 and up by default. Without it Android 15's Back
    /// went to `onBackPressed` alone and sent the app away with a menu open
    /// (an islands app on this stack, 2026-11-22).
    #[test]
    fn android_takes_back_through_the_dispatcher() {
        let manifest = include_str!("../gen/android/app/src/main/AndroidManifest.xml");
        let application = manifest
            .split_once("<application")
            .and_then(|(_, rest)| rest.split_once('>'))
            .map(|(attributes, _)| attributes)
            .expect("the application");
        assert!(
            application.contains(r#"android:enableOnBackInvokedCallback="true""#),
            "{application}"
        );
    }

    /// Android's app asks for the internet and the network's state alone,
    /// the list pinned exactly (the maintainer's call, 2026-12-09): the
    /// second so the webview knows when the phone is offline and the start
    /// page says "No internet connection" rather than "not reachable", as
    /// Android's WebView follows the network only for an app that may read
    /// its state (Chromium's `StartupTasks`, 2026-11-30). A plugin's own are
    /// its, merged at the build.
    #[test]
    fn androids_app_asks_for_the_internet_and_the_networks_state_alone() {
        let manifest = include_str!("../gen/android/app/src/main/AndroidManifest.xml");
        let asked: Vec<&str> = manifest
            .split("<uses-permission")
            .skip(1)
            .filter_map(|rest| rest.split_once("android:name=\""))
            .filter_map(|(_, rest)| rest.split_once('"'))
            .map(|(name, _)| name)
            .collect();
        assert_eq!(
            asked,
            vec![
                "android.permission.INTERNET",
                "android.permission.ACCESS_NETWORK_STATE"
            ]
        );
    }

    /// Android's app declares no TV launcher, Tauri's template's two lines
    /// taken out: it is for phones and tablets alone, and no lane tests a
    /// TV (the maintainer's call, 2026-12-09, as an islands app on this
    /// stack has it).
    #[test]
    fn androids_app_declares_no_tv_launcher() {
        let manifest = include_str!("../gen/android/app/src/main/AndroidManifest.xml");
        for tv in [
            "android.software.leanback",
            "android.intent.category.LEANBACK_LAUNCHER",
            "android.hardware.type.television",
            "android:banner",
        ] {
            assert!(!manifest.contains(tv), "{tv}");
        }
        assert!(
            manifest.contains(r#"<category android:name="android.intent.category.LAUNCHER" />"#),
            "the phone's launcher stays"
        );
    }

    /// The text's size and Bold text followed in place, the page kept:
    /// `fontScale` and `fontWeightAdjustment` among the activity's
    /// `configChanges`, so Android keeps the activity, and its
    /// `onConfigurationChanged` handing the size to the webview, which reads
    /// it only at its making. The display size stays out: followed in place,
    /// WebView 124 and 134 kept the old width (an islands app on this stack).
    #[test]
    fn android_follows_the_text_size_in_place() {
        let manifest = include_str!("../gen/android/app/src/main/AndroidManifest.xml");
        let changes = manifest
            .split_once("android:configChanges=\"")
            .and_then(|(_, rest)| rest.split_once('"'))
            .map(|(changes, _)| changes)
            .unwrap_or_default();
        for (change, kept) in [
            ("fontScale", true),
            ("fontWeightAdjustment", true),
            ("density", false),
        ] {
            assert_eq!(
                changes.split('|').any(|listed| listed == change),
                kept,
                "{change} in the activity's configChanges: {changes}"
            );
        }
        assert!(
            activity_override("onConfigurationChanged")
                .contains("textZoom = (newConfig.fontScale * 100)"),
            "onConfigurationChanged hands the webview no text size"
        );
    }

    /// The body of the Android activity's `override fun <name>(`, up to its
    /// closing brace at the class's indent; empty when there is none.
    fn activity_override(name: &str) -> &'static str {
        let activity =
            include_str!("../gen/android/app/src/main/java/com/example/app/MainActivity.kt");
        activity
            .split_once(&format!("override fun {name}("))
            .and_then(|(_, rest)| rest.split_once("\n  }\n"))
            .map(|(body, _)| body)
            .unwrap_or_default()
    }

    /// Android tells the page of Bold text from its first page and at every
    /// switch: the word on the user agent at the webview's making, and
    /// again with the open page marked in place when it changes
    /// (docs/decisions.md). Without either, the page stays as it was and
    /// only an app lane would see it.
    #[test]
    fn android_tells_the_page_of_bold_text() {
        assert!(
            activity_override("onWebViewCreate").contains("userAgentString = appAgent("),
            "onWebViewCreate sets no app agent"
        );
        let changed = activity_override("onConfigurationChanged");
        for wanted in [
            "userAgentString = appAgent(",
            "inPage(\"boldText\", \"${bold(newConfig)}\")",
        ] {
            assert!(
                changed.contains(wanted),
                "onConfigurationChanged lacks {wanted}"
            );
        }
    }

    /// Back with no page left sends the app to the background, never ends
    /// the activity and its process (the Back test, 2026-11-19 and, under
    /// Tauri 2.13, 2026-12-14): from Android 16 the system's own callback,
    /// registered before the activity starts; below it `toBackground`,
    /// added before Tauri's so it comes last; and Tauri's own fallback
    /// through `onBackPressed`. A remade activity from Tauri's template
    /// would bring the end back, seen only by an app lane.
    #[test]
    fn back_on_the_first_page_sends_the_app_to_the_background() {
        let activity =
            include_str!("../gen/android/app/src/main/java/com/example/app/MainActivity.kt");
        assert!(
            activity.contains(
                "private val systemsBack = Build.VERSION.SDK_INT >= Build.VERSION_CODES.BAKLAVA\n"
            ),
            "systemsBack from Android 16"
        );
        let start = activity_override("onCreate");
        let systems = start.find(concat!(
            "    if (systemsBack) {\n",
            "      onBackInvokedDispatcher.registerOnBackInvokedCallback(\n",
            "        OnBackInvokedDispatcher.PRIORITY_DEFAULT,\n",
            "        SystemOnBackInvokedCallbacks.moveTaskToBackCallback(this),\n",
            "      )\n",
            "    }\n",
        ));
        let added = start.find("onBackPressedDispatcher.addCallback(this, toBackground)\n");
        let created = start.find("super.onCreate(savedInstanceState)");
        assert!(
            matches!(
                (systems, added, created),
                (Some(systems), Some(added), Some(created)) if systems < created && added < created
            ),
            "Android 16's callback and toBackground before the activity's own start: {start}"
        );
        let callback = activity
            .split_once("private val toBackground = object : OnBackPressedCallback(!systemsBack) {")
            .and_then(|(_, rest)| rest.split_once("\n  }\n"))
            .map(|(body, _)| body.split_whitespace().collect::<Vec<_>>())
            .unwrap_or_default();
        assert_eq!(
            callback,
            [
                "override",
                "fun",
                "handleOnBackPressed()",
                "{",
                "moveTaskToBack(true)",
                "}"
            ],
            "toBackground"
        );
        assert_eq!(
            activity_override("onBackPressed").trim(),
            ") {\n    toBackground.handleOnBackPressed()",
            "onBackPressed hands Tauri's fallback to toBackground"
        );
    }

    /// Back in an activity Android remade goes to the page before, by the
    /// app's own callback (Tauri's is the first activity's alone): added
    /// after `toBackground`, so it goes before it, and before the activity's
    /// own start, so Tauri's goes first where there is one; on only while
    /// the page can go back.
    #[test]
    fn a_remade_activitys_back_goes_to_the_page_before() {
        let start = activity_override("onCreate");
        let at = |line: &str| {
            start
                .find(line)
                .unwrap_or_else(|| panic!("no {line}: {start}"))
        };
        let own = at("onBackPressedDispatcher.addCallback(this, pageBack)");
        assert!(at("onBackPressedDispatcher.addCallback(this, toBackground)") < own);
        assert!(own < at("super.onCreate(savedInstanceState)"));
        let history = activity_override("onWebViewHistoryChanged");
        for line in [
            "super.onWebViewHistoryChanged(webView)",
            "pageBack.isEnabled = webView.canGoBack()",
        ] {
            assert!(history.contains(line), "no {line}: {history}");
        }
    }

    /// A remade activity (the display size) takes its old webview off and
    /// destroys it, whatever ended it: Tauri leaves it running, hidden, its
    /// page loaded (tauri #16668, open; the probe of 2026-12-07).
    #[test]
    fn a_remade_activity_destroys_its_webview() {
        let destroyed = activity_override("onDestroy");
        let taken = destroyed
            .split_once("webView?.let { view ->")
            .map(|(_, rest)| rest)
            .expect("onDestroy takes the webview");
        assert!(
            taken.contains("removeView(view)") && taken.contains("view.destroy()"),
            "{destroyed}"
        );
        assert!(destroyed.contains("webView = null"), "{destroyed}");
        assert!(
            !destroyed
                .lines()
                .any(|line| line.contains("if (") && line.contains("destroy()")),
            "the destroy is unconditional: {destroyed}"
        );
    }

    /// The activity keeps its page and ends cleanly: the cookies written to
    /// disk when it goes out of sight (a sign-in lost on a fast end), and
    /// the process ended at a final end by `killProcess`, never `exit()`,
    /// which crashed the WebView's render thread in `libhwui` 1 run in 10
    /// (an islands app on this stack, 2026-11-19).
    #[test]
    fn the_activity_keeps_its_page_and_ends_cleanly() {
        assert!(
            activity_override("onStop").contains("CookieManager.getInstance().flush()"),
            "onStop flushes no cookies"
        );
        assert!(
            activity_override("onDestroy")
                .contains("if (!isChangingConfigurations) Process.killProcess(Process.myPid())"),
            "onDestroy ends no process"
        );
        let activity =
            include_str!("../gen/android/app/src/main/java/com/example/app/MainActivity.kt");
        let exits: Vec<&str> = activity
            .lines()
            .map(|line| line.split("//").next().unwrap_or_default())
            .filter(|code| code.contains("exit("))
            .collect();
        assert!(exits.is_empty(), "{exits:?}");
    }

    /// The launch looks like the start page it opens on, by day and at
    /// night: Android's window and splash, and the iPhone's launch screen,
    /// in the start page's surface (`--surface`, offline/index.html, which
    /// is always light), never the system's dark at night.
    #[test]
    fn the_launch_is_the_start_pages_surface() {
        let page = include_str!("../offline/index.html");
        let surface = page
            .split_once("--surface: #")
            .and_then(|(_, rest)| rest.get(..6))
            .expect("the start page's --surface")
            .to_ascii_uppercase();
        let colors = include_str!("../gen/android/app/src/main/res/values/colors.xml");
        assert!(
            colors.contains(&format!(
                r##"<color name="start_surface">#FF{surface}</color>"##
            )),
            "Android's start_surface is the start page's #{surface}"
        );
        for themes in [
            include_str!("../gen/android/app/src/main/res/values/themes.xml"),
            include_str!("../gen/android/app/src/main/res/values-night/themes.xml"),
        ] {
            for item in [
                "android:windowBackground",
                "android:windowSplashScreenBackground",
            ] {
                let line = themes
                    .lines()
                    .find(|line| line.contains(&format!(r#"<item name="{item}""#)))
                    .unwrap_or_else(|| panic!("no {item}: {themes}"));
                assert!(
                    line.trim_end().ends_with(">@color/start_surface</item>"),
                    "{item} in start_surface: {line}"
                );
            }
        }
        let storyboard = include_str!("../gen/apple/LaunchScreen.storyboard");
        assert!(
            !storyboard.contains("systemBackgroundColor"),
            "the iPhone's launch follows the system's dark"
        );
        let color = storyboard
            .split_once(r#"<color key="backgroundColor" "#)
            .and_then(|(_, rest)| rest.split_once("/>"))
            .map(|(attributes, _)| attributes)
            .expect("the launch screen's background colour");
        // Each channel as a fraction, however many decimals Xcode writes,
        // within half a step of the start page's.
        for (name, at) in [("red", 0), ("green", 2), ("blue", 4)] {
            let wanted =
                f64::from(u8::from_str_radix(&surface[at..at + 2], 16).expect("a hex colour"))
                    / 255.0;
            let found: f64 = color
                .split_once(&format!(r#"{name}=""#))
                .and_then(|(_, rest)| rest.split_once('"'))
                .and_then(|(value, _)| value.parse().ok())
                .unwrap_or_else(|| panic!("no {name} in {color}"));
            assert!(
                (found - wanted).abs() < 0.5 / 255.0,
                "the iPhone's launch {name} {found}, the start page's #{surface}"
            );
        }
    }

    /// Android's release app sends nothing in plain HTTP, only the debug
    /// builds may, and the app lanes' release, signed with the debug key no
    /// store takes: the manifest takes the value from Gradle, off by
    /// default. And the activity is a task of its own, opened once, so
    /// another app's cannot take its place there (task hijacking, OWASP
    /// MASTG); a manifest Tauri writes again would lose them (a sister
    /// project's, `/alignment` guards 119, 2026-12-14).
    #[test]
    fn androids_release_speaks_no_plain_http_in_a_task_of_its_own() {
        let gradle = include_str!("../gen/android/app/build.gradle.kts");
        // A block, to the brace at its opening's indent.
        let block = |opening: &str| {
            let indent = &opening[..opening.len() - opening.trim_start().len()];
            gradle
                .split_once(opening)
                .and_then(|(_, rest)| rest.split_once(&format!("\n{indent}}}\n")))
                .map(|(block, _)| block)
                .unwrap_or_else(|| panic!("build.gradle.kts: no {opening}"))
        };
        let placeholder =
            |on: bool| format!("manifestPlaceholders[\"usesCleartextTraffic\"] = \"{on}\"");
        assert!(
            block("    defaultConfig {").contains(&placeholder(false)),
            "plain HTTP not off by default"
        );
        assert!(
            block("        getByName(\"debug\") {").contains(&placeholder(true)),
            "plain HTTP not on for debug"
        );
        let release = block("        getByName(\"release\") {");
        let (before, rest) = release
            .split_once("            if (forTests) {")
            .expect("the release's test arm");
        let (for_tests, after) = rest.split_once("} else {").expect("the release's own arm");
        assert!(
            before.contains("providers.environmentVariable(\"E2E_APP_RELEASE\").orNull == \"1\""),
            "the test arm not read from E2E_APP_RELEASE alone: {before}"
        );
        assert!(
            for_tests.contains(&placeholder(true))
                && for_tests.contains("signingConfigs.getByName(\"debug\")"),
            "the tests' release not on plain HTTP with the debug key: {for_tests}"
        );
        assert!(
            !before.contains("usesCleartextTraffic") && !after.contains("usesCleartextTraffic"),
            "the release build sets plain HTTP outside the tests' arm"
        );
        assert_eq!(
            gradle.matches(&placeholder(true)).count(),
            2,
            "plain HTTP on for another build than debug and the tests' release"
        );
        let manifest = include_str!("../gen/android/app/src/main/AndroidManifest.xml");
        assert_eq!(
            manifest.matches("android:usesCleartextTraffic=").count(),
            1,
            "{manifest}"
        );
        assert!(
            manifest.contains(r#"android:usesCleartextTraffic="${usesCleartextTraffic}""#),
            "the manifest does not take Gradle's value"
        );
        let activity = manifest
            .split("<activity")
            .skip(1)
            .filter_map(|rest| rest.split_once('>'))
            .map(|(attributes, _)| attributes)
            .find(|attributes| attributes.contains(r#"android:name=".MainActivity""#))
            .expect("the main activity");
        for attribute in [
            r#"android:taskAffinity="""#,
            r#"android:launchMode="singleTask""#,
        ] {
            assert!(activity.contains(attribute), "{attribute} in {activity}");
        }
    }

    /// Of Android's components only the activity, which the launcher
    /// opens, is open to other apps; every component says which it is, the
    /// file provider granting a file by its own URI alone (a sister
    /// project's, `/alignment` guards 122, 2026-12-14).
    #[test]
    fn only_the_activity_is_open_to_other_apps() {
        let manifest = include_str!("../gen/android/app/src/main/AndroidManifest.xml");
        let mut open = Vec::new();
        for kind in ["activity", "provider", "service", "receiver"] {
            for tag in manifest
                .split(&format!("<{kind}"))
                .skip(1)
                .filter_map(|rest| rest.split_once('>'))
                .map(|(attributes, _)| attributes)
                .filter(|attributes| !attributes.contains(r#"tools:node="remove""#))
            {
                let attribute = |name: &str| {
                    tag.split_once(&format!("{name}=\""))
                        .and_then(|(_, rest)| rest.split_once('"'))
                        .map(|(value, _)| value)
                };
                let name = attribute("android:name").unwrap_or_else(|| panic!("{tag}"));
                match attribute("android:exported") {
                    Some("true") => open.push(name),
                    Some("false") => {}
                    other => panic!("{kind} {name}: exported {other:?}"),
                }
                if name == "androidx.core.content.FileProvider" {
                    assert_eq!(attribute("android:grantUriPermissions"), Some("true"));
                }
            }
        }
        assert_eq!(open, vec![".MainActivity"]);
    }

    /// The Android app compiles against and targets one system, Android 17
    /// (SDK 37), the system of its lane, `app-android-17`; its release is
    /// shrunk by R8 (a sister project's, `/alignment` guards 124,
    /// 2026-12-14).
    #[test]
    fn androids_app_targets_one_system_and_its_release_is_shrunk() {
        let gradle = include_str!("../gen/android/app/build.gradle.kts");
        let number = |key: &str| {
            gradle
                .lines()
                .find_map(|line| line.trim().strip_prefix(key))
                .and_then(|value| value.trim().parse::<u32>().ok())
                .unwrap_or_else(|| panic!("build.gradle.kts: no {key}"))
        };
        assert_eq!(
            (number("compileSdk = "), number("targetSdk = ")),
            (37, 37),
            "the app's compileSdk and targetSdk"
        );
        let shrink = gradle
            .split_once("getByName(\"release\") {")
            .and_then(|(_, rest)| rest.split_once("optimization {"))
            .and_then(|(_, rest)| rest.split_once('}'))
            .map(|(block, _)| block.trim())
            .expect("the release's optimization");
        assert_eq!(shrink, "enable = true", "the release not shrunk");
    }

    /// Android's launcher icon, an adaptive one: each of its layers is
    /// there, the foreground in every density, the background a colour,
    /// so the launcher draws no blank layer (a sister project's,
    /// `/alignment` guards 125, 2026-12-14).
    #[test]
    fn androids_adaptive_icon_has_each_of_its_layers() {
        let manifest = include_str!("../gen/android/app/src/main/AndroidManifest.xml");
        assert!(
            manifest.contains("android:icon=\"@mipmap/ic_launcher\""),
            "the manifest's icon"
        );
        let icon =
            include_str!("../gen/android/app/src/main/res/mipmap-anydpi-v26/ic_launcher.xml");
        assert!(icon.contains("<adaptive-icon"), "not an adaptive icon");
        let layer = |layer: &str| {
            icon.split_once(&format!("<{layer} android:drawable=\"@"))
                .and_then(|(_, rest)| rest.split_once('"'))
                .map(|(reference, _)| reference)
                .unwrap_or_else(|| panic!("no {layer} layer"))
        };
        let res =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("gen/android/app/src/main/res");
        let foreground = layer("foreground")
            .strip_prefix("mipmap/")
            .expect("the foreground a mipmap");
        for density in ["mdpi", "hdpi", "xhdpi", "xxhdpi", "xxxhdpi"] {
            let folder = res.join(format!("mipmap-{density}"));
            assert!(
                folder.join(format!("{foreground}.png")).is_file()
                    || folder.join(format!("{foreground}.xml")).is_file(),
                "mipmap-{density}: no {foreground}"
            );
        }
        let background = layer("background")
            .strip_prefix("color/")
            .expect("the background a colour");
        let colours = std::fs::read_dir(res.join("values"))
            .expect("res/values")
            .filter_map(|entry| std::fs::read_to_string(entry.ok()?.path()).ok())
            .any(|values| values.contains(&format!("<color name=\"{background}\">#")));
        assert!(colours, "res/values: no colour {background}");
    }

    /// Nothing of the Android app's in a backup or carried to a new phone:
    /// its webview keeps the session's cookie. `allowBackup` off, and
    /// Android 12's rules, whose transfer ignores it; a manifest Tauri
    /// writes again would lose both.
    #[test]
    fn the_android_apps_data_stays_off_backups() {
        let manifest = include_str!("../gen/android/app/src/main/AndroidManifest.xml");
        for wanted in [
            "android:allowBackup=\"false\"",
            "android:dataExtractionRules=\"@xml/data_extraction_rules\"",
        ] {
            assert!(manifest.contains(wanted), "the manifest's {wanted}");
        }
        let rules = include_str!("../gen/android/app/src/main/res/xml/data_extraction_rules.xml");
        for section in ["cloud-backup", "device-transfer"] {
            let body = rules
                .split_once(&format!("<{section}>"))
                .and_then(|(_, rest)| rest.split_once(&format!("</{section}>")))
                .map(|(body, _)| body)
                .unwrap_or_else(|| panic!("no {section} in the rules"));
            for domain in [
                "root",
                "file",
                "database",
                "sharedpref",
                "external",
                "device_root",
            ] {
                assert!(
                    body.contains(&format!("<exclude domain=\"{domain}\" path=\".\" />")),
                    "{section} leaves out {domain}"
                );
            }
        }
    }

    /// The phones' release library is stripped by Cargo's profile, before
    /// Gradle sees it: Tauri's Android template strips nothing itself, its
    /// `keepDebugSymbols` reaching every build type (tauri#15884) and
    /// Gradle given no NDK (tauri#16173), so without this line the symbols
    /// would ship in the store's bundle.
    #[test]
    fn the_phones_release_library_is_stripped_by_cargo() {
        let manifest = include_str!("../Cargo.toml");
        let release = manifest
            .split_once("[profile.release]")
            .map(|(_, rest)| rest.split("\n[").next().unwrap_or_default())
            .expect("a release profile");
        assert!(
            release.lines().any(|line| line.trim() == "strip = true"),
            "strip = true in [profile.release]:\n{release}"
        );
    }

    /// The iPhone's app declares no encryption of its own, so App Store
    /// Connect asks nothing at an upload: the key in `Info.ios.plist`, and
    /// in the `Info.plist` an iOS build merges it into, committed as the
    /// build writes it.
    #[test]
    fn the_iphones_app_declares_no_encryption_of_its_own() {
        let key = "<key>ITSAppUsesNonExemptEncryption</key>";
        for (file, plist) in [
            ("Info.ios.plist", include_str!("../Info.ios.plist")),
            (
                "gen/apple/app-native_iOS/Info.plist (an iOS build merges it)",
                include_str!("../gen/apple/app-native_iOS/Info.plist"),
            ),
        ] {
            let after = plist
                .split_once(key)
                .map(|(_, after)| after.trim_start())
                .unwrap_or_default();
            assert!(after.starts_with("<false/>"), "{file}: {key} false");
        }
    }

    /// The iPhone's app says why it opens the camera: the account's picture
    /// field offers "Take Photo", and iOS ends an app that opens the camera
    /// without the sentence. The same one in `Info.ios.plist` and in the
    /// `Info.plist` an iOS build merges it into, with no character the
    /// build writes another way (`'` as `&apos;`).
    #[test]
    fn the_iphones_app_says_why_it_opens_the_camera() {
        let key = "NSCameraUsageDescription";
        let said = plist_string(include_str!("../Info.ios.plist"), key);
        assert!(
            said.is_some_and(|said| !said.trim().is_empty() && !said.contains(['\'', '"', '&'])),
            "Info.ios.plist: {key}"
        );
        assert_eq!(
            plist_string(include_str!("../gen/apple/app-native_iOS/Info.plist"), key),
            said,
            "the committed Info.plist says another"
        );
    }

    /// The iPhone's app is on the scene lifecycle, one window, its delegate
    /// tao's class by name: the same manifest in `Info.ios.plist` and in the
    /// `Info.plist` an iOS build merges it into.
    #[test]
    fn the_iphones_app_declares_its_one_scene() {
        let manifest = |plist: &'static str| {
            plist
                .split_once("<key>UIApplicationSceneManifest</key>")
                .and_then(|(_, after)| after.split_once("\n\t</dict>"))
                .map(|(scenes, _)| scenes)
        };
        let scenes = manifest(include_str!("../Info.ios.plist")).expect("a scene manifest");
        let (_, windows) = scenes
            .split_once("<key>UIApplicationSupportsMultipleScenes</key>")
            .expect("whether it takes more than one window");
        assert!(windows.trim_start().starts_with("<false/>"), "{windows}");
        assert!(scenes.contains("<key>UIWindowSceneSessionRoleApplication</key>"));
        assert_eq!(
            plist_string(scenes, "UISceneDelegateClassName"),
            Some("TaoSceneDelegate")
        );
        assert_eq!(
            manifest(include_str!("../gen/apple/app-native_iOS/Info.plist")),
            Some(scenes),
            "the committed Info.plist says another"
        );
    }

    /// A page's script gets no camera, microphone or other permission, in
    /// every window `watched` builds: with no hook wry grants what Apple's
    /// webview asks, and the sentence above lets the iPhone ask. Read from
    /// this file's code above its tests.
    #[test]
    fn a_page_that_asks_for_a_permission_is_refused() {
        let code = include_str!("lib.rs")
            .split("#[cfg(test)]")
            .next()
            .unwrap_or_default();
        assert!(
            code.contains(".on_permission_request(|_, _| PermissionResponse::Deny)"),
            "watched refuses no permission"
        );
    }

    /// The Linux app is bundled by the Mac's own Tauri CLI: the build box
    /// installs the version docs/prerequisites.md names.
    #[test]
    fn the_linux_boxs_cli_is_the_macs() {
        let install = "cargo install --locked tauri-cli --version ";
        let version = |text: &'static str| {
            text.split_once(install)
                .and_then(|(_, rest)| rest.split_whitespace().next())
        };
        let mac = version(include_str!("../../docs/prerequisites.md"));
        assert!(mac.is_some(), "docs/prerequisites.md: no `{install}…`");
        assert_eq!(version(include_str!("../linux/Dockerfile")), mac);
    }

    /// The iPhone's app tells App Store Connect why it uses the APIs Apple
    /// asks a reason for: each category with its one reason in the app's
    /// privacy manifest, and the manifest among the Xcode target's
    /// resources, so the upload is not refused.
    #[test]
    fn the_iphones_app_declares_the_apis_apple_asks_reasons_for() {
        let manifest = include_str!("../gen/apple/app-native_iOS/PrivacyInfo.xcprivacy");
        for (category, reason) in [
            ("FileTimestamp", "C617.1"),
            ("SystemBootTime", "35F9.1"),
            ("ActiveKeyboards", "54BD.1"),
        ] {
            let category = format!("<string>NSPrivacyAccessedAPICategory{category}</string>");
            let reasons = manifest
                .split_once(&category)
                .and_then(|(_, after)| after.split_once("</array>"))
                .map(|(reasons, _)| reasons)
                .unwrap_or_default();
            assert_eq!(manifest.matches(&category).count(), 1, "{category}");
            assert_eq!(
                reasons.matches("<string>").count(),
                1,
                "{category}: one reason"
            );
            assert!(
                reasons.contains(&format!("<string>{reason}</string>")),
                "{category}: {reason}"
            );
        }
        let xcode = include_str!("../gen/apple/app-native.xcodeproj/project.pbxproj");
        assert!(
            xcode.contains("/* PrivacyInfo.xcprivacy in Resources */"),
            "the app's manifest a resource"
        );
    }

    /// Every iPhone icon is a PNG without an alpha channel: App Store
    /// Connect refuses an App Store icon that has one, and Tauri's icon tool
    /// writes them with one (`cargo xtask opaque`, docs/development.md, Icons).
    #[test]
    fn the_iphones_icons_have_no_alpha_channel() {
        let icons = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("gen/apple/Assets.xcassets/AppIcon.appiconset");
        let mut seen = 0;
        for entry in std::fs::read_dir(&icons)
            .expect("the iPhone's icons")
            .flatten()
        {
            let path = entry.path();
            if path.extension().is_none_or(|extension| extension != "png") {
                continue;
            }
            let bytes = std::fs::read(&path).expect("an icon");
            // The PNG header's colour type, IHDR's tenth byte: 2 is red,
            // green and blue alone, 6 the same with alpha.
            assert_eq!(
                bytes.get(25),
                Some(&2),
                "{} has no alpha channel",
                path.display()
            );
            seen += 1;
        }
        assert!(seen > 0, "the iPhone's icons");
    }

    /// A key's value in one of `tauri.conf.json`'s bundle blocks
    /// (`"iOS": { … }`), as written, its quotes off.
    fn bundle_value<'a>(config: &'a str, platform: &str, key: &str) -> &'a str {
        config
            .split_once(&format!("\"{platform}\": {{"))
            .and_then(|(_, rest)| rest.split_once('}'))
            .and_then(|(block, _)| block.split_once(&format!("\"{key}\": ")))
            .and_then(|(_, value)| value.split([',', '\n']).next())
            .map(|value| value.trim().trim_matches('"'))
            .unwrap_or_else(|| panic!("{platform}'s {key} in tauri.conf.json"))
    }

    /// The Mac app installs from macOS 14.5, the first whose own WebKit is
    /// Safari 17.5's, the site's floor (the `iphone-low` lane's iOS 17.5);
    /// an older Mac's webview is whatever Safari it was given. As an islands
    /// app on this stack has it.
    #[test]
    fn the_macs_floor_is_the_sites_webkit() {
        let config = include_str!("../tauri.conf.json");
        assert_eq!(
            bundle_value(config, "macOS", "minimumSystemVersion"),
            "14.5"
        );
    }

    /// The oldest system each phone installs the app on, one a platform
    /// (the maintainer's call, 2026-12-08, as an islands app on this stack
    /// has it): iOS 26 (2025), Android 15 (2024, API 35, whose own webview,
    /// Chrome 124, is the site's floor, the low bar's). Written in
    /// tauri.conf.json and in the generated projects alike.
    #[test]
    fn each_platforms_oldest_system_is_one_in_every_file() {
        let config = include_str!("../tauri.conf.json");
        let ios = bundle_value(config, "iOS", "minimumSystemVersion");
        let android = bundle_value(config, "android", "minSdkVersion");
        assert_eq!((ios, android), ("26.0", "35"));
        let project = include_str!("../gen/apple/project.yml");
        assert_eq!(
            project.matches(&format!("iOS: {ios}\n")).count(),
            1,
            "project.yml's"
        );
        let targets: Vec<&str> = include_str!("../gen/apple/app-native.xcodeproj/project.pbxproj")
            .lines()
            .filter(|line| line.contains("IPHONEOS_DEPLOYMENT_TARGET"))
            .collect();
        assert!(!targets.is_empty(), "the Xcode project's targets");
        for line in targets {
            assert!(line.ends_with(&format!("= {ios};")), "{line}");
        }
        // The Podfile's iOS target and the app mark's package, 15.0 and
        // unread until 2026-12-09.
        let podfile = include_str!("../gen/apple/Podfile");
        assert_eq!(
            podfile.matches("platform :ios, '").count(),
            1,
            "the Podfile's iOS platforms"
        );
        assert!(
            podfile.contains(&format!("platform :ios, '{ios}'")),
            "the Podfile's iOS platform"
        );
        let package = include_str!("../app-mark/ios/Package.swift");
        assert!(
            package.contains(&format!(".iOS(\"{ios}\")")),
            "app-mark/ios/Package.swift's platform"
        );
        let gradle = include_str!("../gen/android/app/build.gradle.kts");
        assert!(gradle.contains(&format!("minSdk = {android}\n")), "minSdk");
    }

    /// A file of a crate's own sources in Cargo's registry, at the version
    /// `Cargo.lock` holds.
    fn crate_source(name: &str, path: &str) -> String {
        let version = include_str!("../Cargo.lock")
            .split_once(&format!("name = \"{name}\"\nversion = \""))
            .and_then(|(_, rest)| rest.split_once('"'))
            .map(|(version, _)| version)
            .unwrap_or_else(|| panic!("{name} in Cargo.lock"));
        let cargo = std::env::var("CARGO_HOME").map_or_else(
            |_| std::path::PathBuf::from(std::env::var("HOME").expect("HOME")).join(".cargo"),
            std::path::PathBuf::from,
        );
        let file = std::fs::read_dir(cargo.join("registry/src"))
            .expect("Cargo's registry")
            .filter_map(Result::ok)
            .map(|index| index.path().join(format!("{name}-{version}/{path}")))
            .find(|file| file.exists())
            .unwrap_or_else(|| panic!("{name} {version}'s {path} not in Cargo's registry"));
        std::fs::read_to_string(&file).unwrap_or_else(|e| panic!("{}: {e}", file.display()))
    }

    /// The methods a Kotlin class overrides, by name, in its order.
    fn overrides(source: &str) -> Vec<String> {
        source
            .split("override fun ")
            .skip(1)
            .filter_map(|rest| rest.split_once('(').map(|(name, _)| name.trim().to_owned()))
            .collect()
    }

    /// Every method wry's webview client overrides is passed on by the
    /// app's guard around it (`RenderGuard.kt`), and only the dead
    /// renderer's added: a method wry overrides later and the guard
    /// missed would be lost, the default answering in its place (a link
    /// the app hands the system loaded in the webview, a page's load never
    /// told). And the activity puts the guard on wry's webview. As an
    /// islands app on this stack holds it.
    #[test]
    fn the_render_guard_passes_on_all_of_wrys_client() {
        // The client's own body, its file holding a stream class after it.
        let source = crate_source("wry", "src/android/kotlin/RustWebViewClient.kt");
        let client = source
            .split_once("class RustWebViewClient(")
            .and_then(|(_, rest)| rest.split_once("\n}\n"))
            .map(|(body, _)| body)
            .unwrap_or_default();
        let mut wry = overrides(client);
        assert!(!wry.is_empty(), "no override read in wry's client");
        let guard = overrides(include_str!(
            "../gen/android/app/src/main/java/com/example/app/RenderGuard.kt"
        ));
        let (gone, mut passed): (Vec<_>, Vec<_>) = guard
            .into_iter()
            .partition(|name| name == "onRenderProcessGone");
        assert_eq!(gone.len(), 1, "the guard handles no dead renderer");
        wry.sort();
        passed.sort();
        assert_eq!(passed, wry, "the guard's passed-on methods are not wry's");
        assert!(
            activity_override("setContentView").contains("guarded("),
            "MainActivity's setContentView puts no guard on wry's webview"
        );
    }

    /// No script is written in the Kotlin, the Swift or the Objective-C:
    /// Android's activity runs the page's scripts through its one helper,
    /// `inPage`, and the iOS app mark its one, `name`, both from the files
    /// in in-page/; every native file read, the app's own plugins' too (the
    /// app mark's Swift read nowhere until 2026-12-09), every way of
    /// running a script counted (as an islands app on this stack).
    #[test]
    fn no_script_is_written_in_the_kotlin_or_the_swift() {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let mut folders = vec![
            root.join("gen/android/app/src/main/java"),
            root.join("gen/apple/Sources"),
            root.join("app-mark/ios/Sources"),
        ];
        let mut files = Vec::new();
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(&folder)
                .expect("a native folder")
                .flatten()
            {
                let path = entry.path();
                // wry's own Kotlin, written at every build and ignored by git.
                if path.ends_with("generated") {
                    continue;
                }
                if path.is_dir() {
                    folders.push(path);
                } else if path.extension().is_some_and(|extension| {
                    ["kt", "swift", "m", "mm"].contains(&extension.to_str().unwrap_or_default())
                }) {
                    files.push(path);
                }
            }
        }
        let helpers = ["MainActivity.kt", "AppMarkPlugin.swift"];
        for helper in helpers {
            assert!(
                files.iter().any(|path| path.ends_with(helper)),
                "{helper} not read: {files:?}"
            );
        }
        for path in files {
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or_default()
                .to_owned();
            let source = std::fs::read_to_string(&path).expect("a native file");
            let code: String = source
                .lines()
                .filter(|line| !line.trim_start().starts_with("//"))
                .collect::<Vec<_>>()
                .join("\n");
            let runs: usize = [
                "evaluateJavascript(",
                "evaluateJavaScript(",
                "callAsyncJavaScript(",
                "WKUserScript(",
                "\"javascript:",
            ]
            .iter()
            .map(|way| code.matches(way).count())
            .sum();
            let allowed = usize::from(helpers.contains(&name.as_str()));
            assert_eq!(runs, allowed, "{name} runs a script {runs} times");
            for written in ["dispatchEvent(", "document.", "location.", "navigator."] {
                assert!(!code.contains(written), "{name} writes {written}");
            }
        }
    }

    /// No config grants the page a capability: Tauri takes capabilities
    /// written inline in the config, and merges a platform's config over
    /// the main one, so the app has one config and no capabilities at all,
    /// no command allowed to any page (a sister project's, `/alignment`
    /// guards 111, 2026-12-14).
    #[test]
    fn no_config_grants_the_page_a_capability() {
        let config: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).expect("JSON");
        assert!(
            config["app"]["security"].get("capabilities").is_none(),
            "capabilities written inline in tauri.conf.json"
        );
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        assert!(
            !folder.join("capabilities").exists(),
            "a capabilities folder"
        );
        let mut configs: Vec<String> = std::fs::read_dir(folder)
            .expect("src-tauri/")
            .filter_map(Result::ok)
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| name.to_lowercase().starts_with("tauri."))
            .collect();
        configs.sort_unstable();
        assert_eq!(configs, vec!["tauri.conf.json"], "another Tauri config");
    }

    /// The apps take no URL scheme of their own, which any other app could
    /// open them with: Android's manifest names none, and no plist a URL
    /// type (a sister project's, `/alignment` guards 123, 2026-12-14).
    #[test]
    fn the_apps_take_no_scheme_of_their_own() {
        let manifest = include_str!("../gen/android/app/src/main/AndroidManifest.xml");
        assert!(!manifest.contains("android:scheme="), "an Android scheme");
        for (path, text) in [
            ("Info.ios.plist", include_str!("../Info.ios.plist")),
            (
                "app-native_iOS/Info.plist",
                include_str!("../gen/apple/app-native_iOS/Info.plist"),
            ),
            ("project.yml", include_str!("../gen/apple/project.yml")),
        ] {
            assert!(!text.contains("CFBundleURLTypes"), "{path}: a URL type");
        }
    }

    /// A store's build keeps its webview closed to a debugger: `devtools`
    /// is a feature of its own, which only the app lanes' release asks for
    /// (`cargo xtask app-for`), no default turning it on and `tauri` taking no
    /// feature by itself (a sister project's, `/alignment` guards 128 and
    /// policy 37, 2026-12-14).
    #[test]
    fn a_store_build_has_no_devtools() {
        let manifest = include_str!("../Cargo.toml");
        let section = |name: &str| {
            manifest
                .split_once(&format!("\n[{name}]\n"))
                .map(|(_, rest)| rest.split("\n[").next().unwrap_or_default())
                .unwrap_or_else(|| panic!("Cargo.toml: no [{name}]"))
        };
        let code = |text: &'static str| {
            text.lines()
                .map(str::trim)
                .filter(|line| !line.is_empty() && !line.starts_with('#'))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            code(section("features")),
            vec![r#"devtools = ["tauri/devtools"]"#]
        );
        let tauri: Vec<&str> = code(section("dependencies"))
            .into_iter()
            .filter(|line| line.starts_with("tauri ="))
            .collect();
        assert_eq!(tauri.len(), 1, "{tauri:?}");
        assert!(tauri[0].contains("features = []"), "{}", tauri[0]);
    }

    /// The app's own Rust, its tests left out, read as one text.
    fn app_code() -> String {
        [
            include_str!("lib.rs"),
            include_str!("../app-mark/src/lib.rs"),
        ]
        .map(|source| source.split("#[cfg(test)]").next().unwrap_or_default())
        .concat()
    }

    /// Android's activity asked in one place, through the webview's JNI
    /// handle once (a sister project's, eight copies until its review of
    /// 2026-11-20; `/alignment` guards 114, 2026-12-14).
    #[test]
    fn android_is_asked_in_one_place() {
        let asked = ["jni_handle", "().exec("].concat();
        assert_eq!(app_code().matches(&asked).count(), 1, "{asked} again");
    }

    /// Every Swift command the plugin's Rust calls by its name is a method
    /// of its Swift (`@objc public func`), as Android's every JNI name is
    /// held (`androids_release_keeps_every_method_rust_calls`): a rename or
    /// a typo is refused at run time alone (a sister project's, `/alignment`
    /// guards 163, 2026-12-14).
    #[test]
    fn every_swift_command_the_rust_calls_is_the_swifts() {
        let rust = include_str!("../app-mark/src/lib.rs");
        let swift = include_str!("../app-mark/ios/Sources/AppMarkPlugin.swift");
        let called: Vec<&str> = rust
            .split("run_mobile_plugin::<")
            .skip(1)
            .filter_map(|after| after.split_once(">(").map(|(_, rest)| rest.trim_start()))
            .filter_map(|after| after.strip_prefix('"')?.split_once('"'))
            .map(|(name, _)| name)
            .collect();
        assert!(!called.is_empty(), "no call found");
        for name in called {
            assert!(
                swift.contains(&format!("@objc public func {name}(")),
                "the Rust calls {name}, no such Swift method"
            );
        }
    }

    /// A Swift call answers before it waits on the main thread: no
    /// `DispatchQueue.main.sync`, and no `invoke.resolve` or
    /// `invoke.reject` inside a main queue's block, which a command waiting
    /// on that thread for its answer would freeze the app on (a sister
    /// project's freeze of 2026-11-13; `/alignment` guards 164,
    /// 2026-12-14).
    #[test]
    fn no_swift_call_answers_from_the_main_queue() {
        let mut found = Vec::new();
        for (file, source) in [(
            "AppMarkPlugin.swift",
            include_str!("../app-mark/ios/Sources/AppMarkPlugin.swift"),
        )] {
            if source.contains("DispatchQueue.main.sync") {
                found.push(format!("{file}: DispatchQueue.main.sync"));
            }
            let mains = ["DispatchQueue.main.", "MainActor.run", "Task { @MainActor"]
                .into_iter()
                .flat_map(|main| source.match_indices(main));
            for (at, _) in mains {
                let rest = &source[at..];
                // The block opened on the call's own line, a trailing closure.
                let Some(open) = rest.find('{').filter(|&open| !rest[..open].contains('\n')) else {
                    continue;
                };
                let mut depth = 0_usize;
                let mut end = rest.len();
                for (i, c) in rest[open..].char_indices() {
                    match c {
                        '{' => depth += 1,
                        '}' => {
                            depth -= 1;
                            if depth == 0 {
                                end = open + i;
                                break;
                            }
                        }
                        _ => {}
                    }
                }
                let block = &rest[open..end];
                if block.contains("invoke.resolve") || block.contains("invoke.reject") {
                    let line = source[..at].lines().count() + 1;
                    found.push(format!("{file}:{line}: answers inside the main queue"));
                }
            }
        }
        assert!(found.is_empty(), "{}", found.join("\n"));
    }

    /// The iPhone's backup takes nothing of the app's, as Android's
    /// (`the_android_apps_data_stays_off_backups`): the plugin marks, at
    /// every start, the folders that hold the standard defaults and the
    /// webview's store and cookies (the session) as kept out of it (a
    /// sister project's, `/alignment` guards 162, 2026-12-14).
    #[test]
    fn the_iphones_backup_takes_nothing_of_the_apps() {
        let swift = include_str!("../app-mark/ios/Sources/AppMarkPlugin.swift");
        let start = swift
            .split_once("override init() {")
            .and_then(|(_, rest)| rest.split_once("\n  }\n"))
            .map(|(body, _)| body)
            .expect("the plugin's init");
        assert!(
            start.contains("AppMarkPlugin.keepOutOfBackup()"),
            "not at the start: {start}"
        );
        for marked in [
            r#"["Preferences", "WebKit", "Cookies"]"#,
            "values.isExcludedFromBackup = true",
            "try folder.setResourceValues(values)",
        ] {
            assert!(swift.contains(marked), "the plugin lacks {marked}");
        }
    }

    /// The string a plist gives `key`.
    fn plist_string<'a>(plist: &'a str, key: &str) -> Option<&'a str> {
        plist
            .split_once(&format!("<key>{key}</key>"))
            .and_then(|(_, rest)| rest.trim_start().strip_prefix("<string>"))
            .and_then(|rest| rest.split_once("</string>"))
            .map(|(value, _)| value)
    }

    /// The app's name, `productName` in tauri.conf.json.
    fn product_name() -> String {
        let config: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).expect("JSON");
        config["productName"]
            .as_str()
            .expect("the app's name")
            .to_owned()
    }

    /// The iPhone's app is named in ASCII, its file and executable the
    /// Xcode project's `PRODUCT_NAME`, the same as Tauri's: a letter
    /// outside ASCII kept iOS's notification service from matching the
    /// process to its app (a sister project's, 2026-11-05; `/alignment`
    /// guards 133, 2026-12-14).
    #[test]
    fn the_iphones_app_is_named_in_ascii_as_tauri_names_it() {
        let name = product_name();
        assert!(name.is_ascii(), "{name}");
        let project = include_str!("../gen/apple/project.yml");
        assert!(
            project.contains(&format!("PRODUCT_NAME: {name}\n")),
            "project.yml's PRODUCT_NAME is {name}"
        );
        let named: Vec<&str> = include_str!("../gen/apple/app-native.xcodeproj/project.pbxproj")
            .lines()
            .map(str::trim)
            .filter(|line| line.starts_with("PRODUCT_NAME = \"") && !line.contains("$("))
            .collect();
        assert!(!named.is_empty(), "the Xcode project names its app");
        assert!(
            named
                .iter()
                .all(|line| *line == format!("PRODUCT_NAME = \"{name}\";")),
            "{named:?}"
        );
    }

    /// The name under the icon is the app's, and the app is for iOS and
    /// iPadOS alone (`LSRequiresIPhoneOS`), asking only the arm64 and Metal
    /// every device on iOS 26 has (a sister project's, `/alignment` guards
    /// 134, 2026-12-14).
    #[test]
    fn the_iphones_app_carries_its_name_and_asks_only_what_every_iphone_has() {
        let app = include_str!("../gen/apple/app-native_iOS/Info.plist");
        assert_eq!(
            plist_string(app, "CFBundleDisplayName"),
            Some(product_name().as_str()),
            "the name under the icon"
        );
        assert!(app.contains("<key>LSRequiresIPhoneOS</key>\n\t<true/>"));
        assert!(app.contains(
            "<key>UIRequiredDeviceCapabilities</key>\n\t<array>\n\t\t<string>arm64</string>\n\t\t<string>metal</string>\n\t</array>"
        ));
    }

    /// The name under Android's icon is the iPhone's: `app_name` and
    /// `main_activity_title`, which the home screen shows, in Android's
    /// strings, each quoted there. And the iPhone's launch screen is the
    /// app's own storyboard, in the spec and the plist alike.
    #[test]
    fn both_phones_show_one_name_and_the_iphone_its_own_launch_screen() {
        let plist = include_str!("../gen/apple/app-native_iOS/Info.plist");
        let name = plist_string(plist, "CFBundleDisplayName").expect("the iPhone's name");
        let strings = include_str!("../gen/android/app/src/main/res/values/strings.xml");
        for key in ["app_name", "main_activity_title"] {
            assert!(
                strings.contains(&format!(r#"<string name="{key}">"{name}"</string>"#)),
                "Android's {key} is not {name}: {strings}"
            );
        }
        let screen = "LaunchScreen";
        assert_eq!(plist_string(plist, "UILaunchStoryboardName"), Some(screen));
        let spec = include_str!("../gen/apple/project.yml");
        assert!(spec.contains(&format!("UILaunchStoryboardName: {screen}\n")));
        assert!(spec.contains(&format!("path: {screen}.storyboard\n")));
    }

    /// A page Android could not load opens the start page with the one word
    /// it reads, `#failed` (`RenderGuard.kt`; offline/start.js): another
    /// word would open the site again at once, and fail again, for good.
    #[test]
    fn the_start_page_reads_the_word_a_failed_load_opens_it_with() {
        let guard = include_str!("../gen/android/app/src/main/java/com/example/app/RenderGuard.kt");
        assert!(guard.contains(r##"view.loadUrl("$back#failed")"##));
        let start = include_str!("../offline/start.js");
        assert!(start.contains(r##"location.hash === "#failed""##));
    }

    /// The iPhone's entitlements hold nothing: no push, no passkeys, no
    /// links, until the app needs one, its line then written here (a sister
    /// project's, `/alignment` guards 135, 2026-12-14).
    #[test]
    fn the_iphones_entitlements_hold_nothing() {
        let entitlements = include_str!("../gen/apple/app-native_iOS/app-native_iOS.entitlements");
        assert!(entitlements.contains("<dict/>"), "{entitlements}");
        assert!(!entitlements.contains("<key>"), "{entitlements}");
    }

    /// The Xcode project, which builds, signs the app as the spec XcodeGen
    /// writes it from says: its entitlements file, its id and the config's
    /// team (none in the template), in the debug build and the release
    /// alike (a sister project's, `/alignment` guards 136, 2026-12-14).
    #[test]
    fn the_xcode_project_signs_the_app_as_the_spec_says() {
        let config: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).expect("JSON");
        let team = config["bundle"]["iOS"]["developmentTeam"]
            .as_str()
            .unwrap_or_default();
        let id = config["identifier"].as_str().expect("the app's id");
        let entitlements = include_str!("../gen/apple/project.yml")
            .split_once("entitlements:\n")
            .and_then(|(_, rest)| rest.lines().next())
            .and_then(|line| line.trim().strip_prefix("path: "))
            .expect("the spec's entitlements");
        let setting = |block: &str, key: &str| -> String {
            block
                .lines()
                .find_map(|line| line.trim().strip_prefix(&format!("{key} = ")))
                .map(|value| value.trim_end_matches(';').trim_matches('"').to_owned())
                .unwrap_or_default()
        };
        let signed: Vec<(String, String, String)> =
            include_str!("../gen/apple/app-native.xcodeproj/project.pbxproj")
                .split("isa = XCBuildConfiguration;")
                .skip(1)
                .map(|rest| rest.split("\n\t\t\tname = ").next().unwrap_or_default())
                .filter(|block| block.contains("CODE_SIGN_ENTITLEMENTS = "))
                .map(|block| {
                    (
                        setting(block, "CODE_SIGN_ENTITLEMENTS"),
                        setting(block, "PRODUCT_BUNDLE_IDENTIFIER"),
                        setting(block, "DEVELOPMENT_TEAM"),
                    )
                })
                .collect();
        let expected = (entitlements.to_owned(), id.to_owned(), team.to_owned());
        assert_eq!(
            signed,
            vec![expected.clone(), expected],
            "the Xcode project's signing"
        );
    }

    /// Tauri's Podfile names no pod, so its generator never runs `pod
    /// install` and no build reads its iOS and macOS lines; a pod added
    /// fails this until the Podfile says the app's iOS and its one target
    /// (a sister project's, `/alignment` guards 132, 2026-12-14).
    #[test]
    fn the_podfile_names_no_pod() {
        let pods: Vec<&str> = include_str!("../gen/apple/Podfile")
            .lines()
            .map(str::trim_start)
            .filter(|line| line.starts_with("pod "))
            .collect();
        assert!(pods.is_empty(), "{pods:?}");
        assert!(
            !std::path::Path::new(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/gen/apple/app-native.xcworkspace"
            ))
            .exists(),
            "a CocoaPods workspace"
        );
    }
}

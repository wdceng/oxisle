//! The page's scroll through moves in place: each history entry keeps its
//! page's, Back's page is put where its entry kept it, and a link's page
//! starts at its top ([`super::Navigation`]).

use std::cell::Cell;

use leptos::{
    prelude::*,
    wasm_bindgen::{JsCast, JsValue},
};
use web_sys::{
    ScrollBehavior, ScrollRestoration, ScrollToOptions,
    js_sys::{Object, Reflect},
};

/// The key a history entry's state keeps its page's scroll under, beside
/// htmx's own keys.
const SCROLL_KEY: &str = "pageScroll";

/// htmx's mark on an entry it restores in place, written with the scroll:
/// htmx 4.0.1 replaces a state without it, the scroll with it
/// (docs/decisions.md, 2026-11-03).
const HTMX_KEY: &str = "htmx";

thread_local! {
    /// Where the page Back or Forward is bringing back was scrolled, until
    /// htmx has swapped it in, its request failed, or another move was sent.
    static RESTORING: Cell<Option<f64>> = const { Cell::new(None) };
}

/// The page's scroll the page's own: the browser's restoration off, so
/// Back never scrolls the page still showing; and a page loaded whole on an
/// entry that kept its scroll (a reload) scrolled there, unless the visitor
/// has scrolled already.
pub(super) fn take_scroll_over() {
    if let Ok(history) = window().history() {
        let _ = history.set_scroll_restoration(ScrollRestoration::Manual);
    }
    if let Some(top) = kept_scroll()
        && window().scroll_y().is_ok_and(|y| y == 0.0)
    {
        scroll_to(top);
    }
}

/// Where the current history entry's page was scrolled, if it kept it.
fn kept_scroll() -> Option<f64> {
    let state = window().history().ok()?.state().ok()?;
    Reflect::get(&state, &JsValue::from_str(SCROLL_KEY))
        .ok()?
        .as_f64()
}

/// The current entry keeps the page's scroll in its state, htmx's own keys
/// and its mark ([`HTMX_KEY`]) kept beside it (Back restores only the
/// entries htmx marked). Best effort: a browser that refuses the write
/// keeps the entry as it was.
pub(super) fn keep_scroll() {
    let (Ok(history), Ok(y)) = (window().history(), window().scroll_y()) else {
        return;
    };
    let kept = Object::new();
    if let Some(state) = history
        .state()
        .ok()
        .and_then(|state| state.dyn_into::<Object>().ok())
    {
        Object::assign(&kept, &state);
    }
    if Reflect::set(&kept, &JsValue::from_str(SCROLL_KEY), &JsValue::from_f64(y)).is_ok()
        && Reflect::set(&kept, &JsValue::from_str(HTMX_KEY), &JsValue::TRUE).is_ok()
    {
        let _ = history.replace_state(&kept, "");
    }
}

/// Back or Forward asks for its page (`htmx:before:history:restore`): the
/// entry is the current one already, its scroll read before the page comes.
pub(super) fn restore_begins() {
    RESTORING.set(Some(kept_scroll().unwrap_or(0.0)));
}

/// Whether Back's or Forward's page is on its way.
pub(super) fn restoring() -> bool {
    RESTORING.get().is_some()
}

/// Back's or Forward's page won't come in place: the scroll kept for it let
/// go. Whether one was on its way.
pub(super) fn let_restore_go() -> bool {
    RESTORING.take().is_some()
}

/// Back's or Forward's page is in: scrolled where its entry kept it.
/// Whether it was such a page.
pub(super) fn put_back() -> bool {
    let kept = RESTORING.take();
    if let Some(top) = kept {
        scroll_to(top);
    }
    kept.is_some()
}

/// A move's new page, which htmx's swap puts at its top (`show:top`, the
/// shell's `hx-boost`), asked there again a frame later where it isn't
/// ([`super::Jobs::top`]): iOS's WebKit drops a scroll right after the swap
/// now and then, and the new page showed at its foot; the second always
/// takes (an islands app on this stack, a probe on the iPhone, 2026-11-03).
/// An address with a `#` is left where it went. A refused form's field below
/// the window's foot is brought to its middle instead: at the top of a long
/// page nothing would say the form was refused.
pub(super) fn to_the_top() {
    if let Some(top) = focused_field_below() {
        scroll_to(top);
        return;
    }
    let anchored = window()
        .location()
        .hash()
        .is_ok_and(|hash| !hash.is_empty());
    if !anchored && window().scroll_y().is_ok_and(|y| y != 0.0) {
        scroll_to(0.0);
    }
}

/// The scroll that brings the field the new page focuses (`autofocus`) to
/// the window's middle, where it is out of sight with the page at its top.
fn focused_field_below() -> Option<f64> {
    let field = document()
        .active_element()
        .filter(|active| active.has_attribute("autofocus"))?;
    let window_height = window().inner_height().ok()?.as_f64()?;
    let place = field.get_bounding_client_rect();
    let top = place.top() + window().scroll_y().ok()?;
    (top + place.height() > window_height).then(|| top - (window_height - place.height()) / 2.0)
}

/// The page scrolled to `top` at once, never a smooth glide from wherever
/// the swap left it.
fn scroll_to(top: f64) {
    let options = ScrollToOptions::new();
    options.set_top(top);
    options.set_behavior(ScrollBehavior::Instant);
    window().scroll_to_with_scroll_to_options(&options);
}

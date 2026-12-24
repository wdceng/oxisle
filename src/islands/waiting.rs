//! A move that never loaded, said: the network gone or htmx's time run out,
//! the page stays as it was and a line over it says so, read out, until the
//! next move starts or a move's page arrives ([`super::Navigation`]): two
//! links' moves run side by side, so one may fail while the other is on its
//! way (htmx queues by the element). Before, the link was loaded plainly and
//! the browser showed its own offline page; in the app's webview that is the
//! system's error page (docs/decisions.md, 2026-12-02). Back's page has a
//! limit to its wait here too ([`back_asked`]).

use std::time::Duration;

use leptos::{prelude::*, wasm_bindgen::JsValue};
use web_sys::js_sys::Reflect;

use super::{
    LEAVING_WAIT, LEFT, PAGE_ANNOUNCE, PAGE_NOT_LOADED, into_region, move_sender, restore_failed,
    with_jobs,
};

/// A request of htmx's on its way (`ctx`, its context): a failed move's
/// line gone as the next move starts.
pub(super) fn asked(ctx: &JsValue) {
    if into_region(ctx) {
        not_loaded(false);
    }
}

/// A move's page arrived, a link's or Back's (`arrive`): a failed move's
/// line gone with the page it was about.
pub(super) fn arrived() {
    not_loaded(false);
}

/// The page left (`pagehide`): a failed move's line hidden, or called off
/// still waiting, so the page left, kept for Back, never shows it.
pub(super) fn left() {
    not_loaded(false);
}

/// A move the network lost or that ran out of time: its line shown and read
/// out once [`LEAVING_WAIT`] has passed, the line kept off when the page is
/// being left, and [`left`] hiding it when the next page is slow. A move
/// alone ([`move_sender`]): a form's post says so under its button
/// (`BusyForm`, views/layout.rs), an element with its own request keeps its
/// own handling.
pub(super) fn move_failed(ctx: &JsValue) {
    if into_region(ctx) && move_sender(ctx).is_some() {
        with_jobs(|jobs| jobs.not_loaded.after(LEAVING_WAIT));
    }
}

/// Back's or Forward's page asked for: given htmx's own wait
/// (`defaultTimeout`, 60 s) to come, then [`back_out_of_time`]. htmx 4.0.2
/// replaces the request it made with Back's own, its `abort` lost, so its
/// wait ends nothing there; this goes once htmx's does (htmx #4274).
pub(super) fn back_asked() {
    let wait = ["htmx", "config", "defaultTimeout"]
        .iter()
        .try_fold(JsValue::from(window()), |of, name| {
            Reflect::get(&of, &JsValue::from_str(name)).ok()
        })
        .and_then(|wait| wait.as_f64())
        // None, or 0: no limit, as htmx reads it.
        .filter(|wait| *wait > 0.0)
        .and_then(|ms| Duration::try_from_secs_f64(ms / 1000.0).ok());
    with_jobs(|jobs| match wait {
        Some(wait) => jobs.back.after(wait),
        None => jobs.back.cancel(),
    });
}

/// Back's page didn't come in time: loaded plainly ([`restore_failed`]),
/// unless it came, another move took its place or the page is being left.
pub(super) fn back_out_of_time() {
    if !LEFT.get() {
        restore_failed();
    }
}

/// The line of a failed move shown, its wait over ([`move_failed`]).
pub(super) fn shown() {
    not_loaded(true);
}

/// The line shown, its words read out by the live region, or hidden, its
/// wait called off.
fn not_loaded(shown: bool) {
    if !shown {
        with_jobs(|jobs| jobs.not_loaded.cancel());
    }
    let Some(line) = document().get_element_by_id(PAGE_NOT_LOADED) else {
        return;
    };
    let _ = line.toggle_attribute_with_force("hidden", !shown);
    if shown && let Some(region) = document().get_element_by_id(PAGE_ANNOUNCE) {
        region.set_text_content(line.text_content().as_deref());
    }
}

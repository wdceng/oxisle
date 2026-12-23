//! Of the moves on their way at once, the last one asked for wins: a link
//! pressed after another, Back after a link. htmx queues by the element, so
//! they run side by side, and it drops a late answer only where its target
//! left the page; Back keeps the region's element, and of two links the
//! first page in would take the second link's target away
//! ([`super::Navigation`]). A part swapped inside the region is no move and
//! is left alone.

use std::cell::Cell;

use leptos::wasm_bindgen::JsValue;
use web_sys::js_sys::Reflect;

use super::into_region;

/// The number a move carries on htmx's request (`ctx`), in the order the
/// moves were asked for.
const MOVE_KEY: &str = "pageMove";

/// The header of htmx's own request for Back or Forward.
const RESTORE_HEADER: &str = "HX-History-Restore-Request";

thread_local! {
    /// The last number given to a move.
    static GIVEN: Cell<f64> = const { Cell::new(0.0) };
    /// The number of the last move sent.
    static LATEST: Cell<f64> = const { Cell::new(0.0) };
}

/// A move asked for (`htmx:config:request`): it takes its number now, so
/// one htmx queues behind the same link's request keeps its place.
pub(super) fn asked(ctx: &JsValue) {
    if into_region(ctx) {
        let next = GIVEN.get() + 1.0;
        GIVEN.set(next);
        let _ = Reflect::set(ctx, &JsValue::from_str(MOVE_KEY), &JsValue::from_f64(next));
    }
}

/// A move sent (`htmx:before:request`). A press htmx drops (a second one on
/// a form) never comes here, so the form's first answer still counts.
pub(super) fn sent(ctx: &JsValue) {
    if let Some(number) = number(ctx) {
        LATEST.set(LATEST.get().max(number));
    }
}

/// Whether another move was sent after the one `ctx` is: its page is one
/// the visitor no longer waits for.
pub(super) fn outdated(ctx: &JsValue) -> bool {
    number(ctx).is_some_and(|number| number < LATEST.get())
}

/// Whether htmx's request `ctx` is Back's or Forward's.
pub(super) fn is_restore(ctx: &JsValue) -> bool {
    ["request", "headers", RESTORE_HEADER]
        .iter()
        .try_fold(ctx.clone(), |of, name| {
            Reflect::get(&of, &JsValue::from_str(name)).ok()
        })
        .is_some_and(|value| value.is_string())
}

/// The number [`asked`] gave the move `ctx` is, none for any other request.
fn number(ctx: &JsValue) -> Option<f64> {
    Reflect::get(ctx, &JsValue::from_str(MOVE_KEY))
        .ok()?
        .as_f64()
}

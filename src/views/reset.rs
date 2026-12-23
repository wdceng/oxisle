//! The password-reset page the forgot-password mail links to
//! (controllers/reset.rs): the form, and what it says after a post. Plain
//! HTML, no island: the form posts and the server answers with a page.

use leptos::prelude::*;

use crate::{
    controllers::reset::PATH,
    models::users::{PASSWORD_MAX, PASSWORD_MIN, RESET_TOKEN_EXPIRATION_MIN},
    views::{
        layout::{BUTTON, BusyForm, FIELD, LABEL, LEAD, Notice, RefusedForm, TITLE, refused_field},
        pages,
    },
};

/// The `id` of the line saying why the password was refused.
const PASSWORD_PROBLEM: &str = "password-problem";

/// The form: the token from the mail's link in a hidden field, and the new
/// password. `problem` is what the server refused last time, if anything;
/// then the field is `autofocus`, so the focus stays in it for the next
/// try: htmx focuses it in the swapped-in page, and `Navigation` leaves an
/// `autofocus` field alone instead of focusing `<main>`.
///
/// Refused, the field is marked and points at its line (`refused_field`),
/// both cleared once it passes the browser's own check (`minlength`); a
/// first visit marks nothing. No new password's field has a `maxlength`:
/// it would cut a longer one pasted, silently; the server refuses it.
///
/// Sent as every form is (`BusyForm`): a second press sends nothing, where
/// it would find the token used up and swap "expired" over "changed".
#[component]
pub fn ResetForm(token: String, problem: Option<String>) -> impl IntoView {
    let refused = problem.is_some();
    view! {
        <h1 class=TITLE>{pages::NEW_PASSWORD}</h1>
        <p class=LEAD>
            {format!("{PASSWORD_MIN} to {PASSWORD_MAX} characters. Any characters work.")}
        </p>
        <RefusedForm id=PASSWORD_PROBLEM problem>
            <BusyForm action=PATH>
                <input type="hidden" name="token" value=token />
                <label for="password" class=LABEL>"New password"</label>
                <input
                    id="password"
                    name="password"
                    type="password"
                    autocomplete="new-password"
                    autofocus=refused
                    required
                    {..refused_field(refused, PASSWORD_PROBLEM)}
                    minlength=PASSWORD_MIN
                    class=FIELD
                />
                <button type="submit" class=BUTTON>
                    "Save the new password"
                </button>
            </BusyForm>
        </RefusedForm>
    }
}

/// After a good post: the password is changed.
#[component]
pub fn ResetDone() -> impl IntoView {
    view! {
        <Notice heading=pages::PASSWORD_CHANGED lead="Sign in with the new one from now on." />
    }
}

/// The link's token is unknown, used or expired.
#[component]
pub fn ResetExpired() -> impl IntoView {
    let lead = format!(
        "A reset link works once, for {RESET_TOKEN_EXPIRATION_MIN} minutes. Ask for a new one.",
    );
    view! { <Notice heading=pages::RESET_LINK_EXPIRED lead /> }
}

//! The sign-up page (controllers/register.rs): the form, and what it says
//! after. Plain HTML, no island: the form posts and the server answers with
//! a page, as the sign-in page's does.

use leptos::prelude::*;

use crate::{
    controllers::{login, register::PATH},
    models::users::{EMAIL_VERIFICATION_EXPIRATION_HOURS, PASSWORD_MAX, PASSWORD_MIN, SignUpField},
    views::{
        layout::{
            BUTTON, BusyForm, FIELD, LABEL, LEAD, NextSteps, Notice, RefusedForm, TITLE,
            refused_field,
        },
        pages,
    },
};

/// The `id` of the line saying why the sign-up was refused.
const SIGN_UP_PROBLEM: &str = "sign-up-problem";

/// The form: the name, the email and the password. `problem` is what the
/// server refused last time, if anything, and in which field; then the
/// name and email typed come back and the line is above the form, an
/// alert. The refused field is marked (`refused_field`) and has the focus
/// (`autofocus`). Sent as every form is (`BusyForm`).
#[component]
pub fn RegisterForm(
    name: String,
    email: String,
    problem: Option<(SignUpField, String)>,
) -> impl IntoView {
    let refused_one = problem.as_ref().map(|(field, _)| *field);
    let refused = move |field: SignUpField| refused_one == Some(field);
    let problem = problem.map(|(_, line)| line);
    view! {
        <h1 class=TITLE>{pages::SIGN_UP}</h1>
        <p class=LEAD>
            {format!("A password of {PASSWORD_MIN} to {PASSWORD_MAX} characters. Any characters work.")}
        </p>
        <RefusedForm id=SIGN_UP_PROBLEM problem>
            <BusyForm action=PATH>
                <label for="name" class=LABEL>"Name"</label>
                <input
                    id="name"
                    name="name"
                    type="text"
                    autocomplete="name"
                    autofocus=refused(SignUpField::Name)
                    required
                    {..refused_field(refused(SignUpField::Name), SIGN_UP_PROBLEM)}
                    value=name
                    class=FIELD
                />
                <label for="email" class=format!("mt-6 {LABEL}")>"Email"</label>
                <input
                    id="email"
                    name="email"
                    type="email"
                    autocomplete="email"
                    autofocus=refused(SignUpField::Email)
                    required
                    {..refused_field(refused(SignUpField::Email), SIGN_UP_PROBLEM)}
                    value=email
                    class=FIELD
                />
                <label for="password" class=format!("mt-6 {LABEL}")>"Password"</label>
                <input
                    id="password"
                    name="password"
                    type="password"
                    autocomplete="new-password"
                    autofocus=refused(SignUpField::Password)
                    required
                    {..refused_field(refused(SignUpField::Password), SIGN_UP_PROBLEM)}
                    minlength=PASSWORD_MIN
                    maxlength=PASSWORD_MAX
                    class=FIELD
                />
                <button type="submit" class=BUTTON>
                    "Sign up"
                </button>
            </BusyForm>
        </RefusedForm>
        <NextSteps links=vec![(login::PATH, "Have an account? Sign in")] />
    }
}

/// After a sign-up the rules took: the same words whether the address was
/// new or taken.
#[component]
pub fn RegisterSent() -> impl IntoView {
    let lead = format!(
        "We sent a link to the address you gave. Open it within {EMAIL_VERIFICATION_EXPIRATION_HOURS} hours to finish signing up. No mail? Look in the spam folder.",
    );
    view! { <Notice heading=pages::CHECK_YOUR_MAIL lead /> }
}

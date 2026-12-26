//! The accounts in a browser, as a visitor goes through them: signing up
//! with the welcome mail's link, signing in in place, a wrong password
//! refused, an admin's mailed code, and the account page's dialog, opened
//! again after a refusal, and photo. The request tests prove what the
//! server answers (tests/requests/); these, what the page does with it
//! under htmx and Alpine. Each test signs up an account of its own
//! ([`mailbox`]), its mails read from the lane's Mailpit.

use std::time::Duration;

use app_e2e::{NEWER_BUILD, PASSWORD, browse, dialog_open, mailbox, opener};
use serde_json::Value;

/// A visitor signs up, verifies through the mail's link, and signs in: the
/// form sent in place (the shell's boost), htmx following the answer's
/// redirect, and the session's cookie, set in htmx's answer, signing the
/// next page in.
#[tokio::test]
async fn a_visitor_signs_up_and_signs_in_in_place() {
    browse(|page| async move {
        let email = mailbox("visitor");
        page.sign_up("Ana", &email).await?;
        page.open("/login").await?;
        page.mark().await?;
        page.type_into("#email", &email).await?;
        page.type_into("#password", PASSWORD).await?;
        page.press("form[action='/login'] button[type=submit]")
            .await?;
        page.until("the home page", "return location.pathname === '/'")
            .await?;
        page.ready().await?;
        assert!(page.in_place().await?, "signed in without a page load");
        page.open("/account").await?;
        assert!(
            page.says(&email).await?,
            "the account page, signed in as the new account"
        );
        Ok(())
    })
    .await;
}

/// A wrong password is said in the region: "Error: " first in the title,
/// the field marked and the focus back in it for the next try, the mark
/// cleared once it's changed.
#[tokio::test]
async fn a_wrong_password_is_refused_in_the_region() {
    browse(|page| async move {
        let email = mailbox("refused");
        // The refusal's 400, which Chrome logs.
        page.allow_failed_load(400, "/login");
        page.sign_up("Ana", &email).await?;
        page.open("/login").await?;
        page.mark().await?;
        page.type_into("#email", &email).await?;
        page.type_into("#password", "not the password").await?;
        page.press("form[action='/login'] button[type=submit]")
            .await?;
        page.until(
            "the refusal's title",
            "return document.title.startsWith('Error: ')",
        )
        .await?;
        assert!(page.in_place().await?, "refused in place");
        assert_eq!(
            page.eval("return document.getElementById('password').getAttribute('aria-invalid')")
                .await?,
            Value::from("true"),
            "the password field marked"
        );
        page.until(
            "the focus back in the password",
            "return document.activeElement?.id === 'password'",
        )
        .await?;
        // Changed, the mark and the line go together, as every form's do.
        page.eval(
            "const field = document.getElementById('password');
             field.value = 'another try';
             field.dispatchEvent(new Event('change', { bubbles: true }))",
        )
        .await?;
        page.until(
            "the refusal's line and mark gone",
            "const line = document.getElementById('sign-in-problem');
             return document.getElementById('password').getAttribute('aria-invalid') !== 'true'
                 && !!line && getComputedStyle(line).visibility === 'hidden'",
        )
        .await?;
        Ok(())
    })
    .await;
}

/// An admin's sign-in asks for the code mailed after the password: the
/// code's page, the code read from the mail and typed, then signed in.
#[tokio::test]
async fn an_admin_signs_in_with_the_mailed_code() {
    browse(|page| async move {
        let email = mailbox("admin");
        page.sign_up("Ana", &email).await?;
        page.make_admin(&email).await?;
        page.sign_in(&email, PASSWORD).await?;
        assert_eq!(page.path().await?, "/login/code", "the code asked for");
        let code = page.mailed_code(&email).await?;
        page.type_into("#code", &code).await?;
        page.press("form[action='/login/code'] button[type=submit]")
            .await?;
        page.until("the home page", "return location.pathname === '/'")
            .await?;
        page.open("/account").await?;
        assert!(page.says(&email).await?, "signed in as the admin");
        Ok(())
    })
    .await;
}

/// The account's deletion is asked in a modal dialog: the focus in it, on
/// Cancel, and Cancel closes it with the account kept.
#[tokio::test]
async fn the_accounts_deletion_is_asked_in_a_dialog() {
    browse(|page| async move {
        let email = mailbox("dialog");
        page.sign_up("Ana", &email).await?;
        page.sign_in(&email, PASSWORD).await?;
        page.open("/account").await?;
        page.press(&opener("delete-account")).await?;
        let open = dialog_open("delete-account");
        page.until("the dialog open", &open).await?;
        page.until(
            "the focus on Cancel",
            "return document.activeElement?.matches('#delete-account [data-cancel]')",
        )
        .await?;
        page.press("#delete-account [data-cancel]").await?;
        page.until("the dialog closed", &open.replace("return ", "return !"))
            .await?;
        assert_eq!(page.path().await?, "/account", "still on the account page");
        Ok(())
    })
    .await;
}

/// The dialog drawn while the sign-in was fresh, with no password field,
/// sent after its fifteen minutes ran out: refused, it opens again by
/// itself, modal, its line in it and the focus in the field it now has;
/// the password then deletes the account.
#[tokio::test]
async fn a_refused_deletion_opens_its_dialog_again() {
    browse(|page| async move {
        let email = mailbox("deletion");
        page.sign_up("Ana", &email).await?;
        page.sign_in(&email, PASSWORD).await?;
        page.open("/account").await?;
        page.proof_run_out(&email).await?;
        page.press(&opener("delete-account")).await?;
        let open = dialog_open("delete-account");
        page.until("the dialog open", &open).await?;
        page.allow_failed_load(400, "/account/delete");
        page.press("#delete-account button[type=submit]").await?;
        page.until_saying(
            "the dialog open again, its line in it, the focus in its field",
            "return !!document.querySelector('#delete-account:modal #delete-problem')
                 && document.activeElement?.id === 'delete-password'",
            Some(
                "return { open: document.getElementById('delete-account')?.matches('dialog:modal'),
                          line: document.getElementById('delete-problem')?.textContent,
                          focus: document.activeElement?.id }",
            ),
            Duration::from_secs(10),
        )
        .await?;
        page.type_into("#delete-password", PASSWORD).await?;
        page.press("#delete-account button[type=submit]").await?;
        page.until(
            "the account deleted",
            "return location.pathname === '/account/deleted'",
        )
        .await
    })
    .await;
}

/// `picture(width, height, type)` for a script: a promise of a drawn
/// picture of noise, which no format makes small.
const PICTURE: &str = "const picture = (width, height, type) => new Promise((done) => {
         const canvas = document.createElement('canvas');
         canvas.width = width; canvas.height = height;
         const drawing = canvas.getContext('2d');
         const noise = drawing.createImageData(width, height);
         for (let i = 0; i < noise.data.length; i++) {
             noise.data[i] = i % 4 === 3 ? 255 : (Math.random() * 256) | 0;
         }
         drawing.putImageData(noise, 0, 0);
         canvas.toBlob(done, type, 0.8);
     });
     ";

/// A large picture chosen for the avatar is shrunk in the browser before it
/// goes (src/islands/shrink.rs): the field then holds a JPEG under the
/// bytes it is brought under, and the server makes the avatar from it.
#[tokio::test]
async fn a_chosen_photo_is_shrunk_before_it_goes() {
    browse(|page| async move {
        let email = mailbox("photo");
        page.sign_up("Ana", &email).await?;
        page.sign_in(&email, PASSWORD).await?;
        page.open("/account").await?;
        // A drawn picture of noise, 2400 by 1600, a PNG of several MB, put
        // in the field as a person's choice is, and its change sent.
        let chosen = "picture(2400, 1600, 'image/png')
                 .then((blob) => choose(new File([blob], 'big.png', { type: 'image/png' })))";
        page.eval(&[PICTURE, CHOOSE, chosen].concat()).await?;
        page.until(
            "the photo shrunk to a JPEG under 1 MB",
            "const file = document.getElementById('avatar').files[0];
             return !!file && file.name === 'big.jpg' && file.type === 'image/jpeg'
                 && file.size < 1000000",
        )
        .await?;
        page.press("form[action='/account/avatar'] button[type=submit]")
            .await?;
        page.until("the avatar shown", AVATAR_SHOWN).await?;
        assert!(
            page.says("Your picture is changed.").await?,
            "the picture said to be changed"
        );
        Ok(())
    })
    .await;
}

/// Whether the page shows an avatar.
const AVATAR_SHOWN: &str = "return !!document.querySelector('img[src^=\"/uploads/avatars/\"]')";

/// `choose(file)` for a script: `file` put in the avatar's field as a
/// person's choice is, its change sent.
const CHOOSE: &str = "const choose = (file) => {
         const chosen = new DataTransfer();
         chosen.items.add(file);
         const field = document.getElementById('avatar');
         field.files = chosen.files;
         field.dispatchEvent(new Event('change', { bubbles: true }));
     };
     ";

/// A form whose picture still shrinks is not sent: Enter, or a press,
/// meanwhile sends nothing (`shrink::holds`, src/islands/shrink.rs), and
/// the form is free once it's done, the next press sending the small one.
#[tokio::test]
async fn a_form_whose_picture_still_shrinks_is_not_sent() {
    browse(|page| async move {
        let email = mailbox("held");
        page.sign_up("Ana", &email).await?;
        page.sign_in(&email, PASSWORD).await?;
        page.open("/account").await?;
        page.count_posts().await?;
        // The form sent in the same breath as the choice, well before a
        // picture this large is read.
        let held = "return picture(2400, 1600, 'image/png').then((blob) => {
                 choose(new File([blob], 'big.png', { type: 'image/png' }));
                 const { form } = document.getElementById('avatar');
                 const marked = form.hasAttribute('data-shrinking');
                 form.requestSubmit();
                 return marked;
             })";
        assert_eq!(
            page.eval(&[PICTURE, CHOOSE, held].concat()).await?,
            Value::Bool(true),
            "the form sent while its picture shrinks"
        );
        page.until(
            "the picture shrunk, the form neither held nor busy",
            "const field = document.getElementById('avatar');
             return field.files[0]?.name === 'big.jpg' && !field.form.hasAttribute('data-shrinking')
                 && field.form.getAttribute('aria-busy') !== 'true'",
        )
        .await?;
        // Long enough for a post queued behind the shrink to have gone.
        tokio::time::sleep(Duration::from_secs(1)).await;
        assert_eq!(page.posts().await?, Some(0), "nothing sent meanwhile");
        page.press("form[action='/account/avatar'] button[type=submit]")
            .await?;
        page.until("the avatar shown", AVATAR_SHOWN).await?;
        assert_eq!(page.posts().await?, Some(1), "one press, one post");
        Ok(())
    })
    .await;
}

/// A phone's upright photo is stored on its side, its EXIF saying how to
/// turn it: shrunk, it goes upright, for the JPEG a canvas makes has no
/// EXIF left to turn it by (src/islands/shrink.rs). A JPEG drawn half red,
/// half blue, side by side, marked "turn a quarter clockwise" (orientation
/// 6): in the field after it, red over blue, taller than wide.
#[tokio::test]
async fn a_phones_upright_photo_is_shrunk_upright() {
    browse(|page| async move {
        let email = mailbox("upright");
        page.sign_up("Ana", &email).await?;
        page.sign_in(&email, PASSWORD).await?;
        page.open("/account").await?;
        // The segment after the JPEG's first two bytes: APP1, "Exif", and
        // big-endian TIFF with the one tag 0x0112, orientation, 6.
        let turned = "const canvas = document.createElement('canvas');
             canvas.width = 1600; canvas.height = 800;
             const drawing = canvas.getContext('2d');
             drawing.fillStyle = 'red'; drawing.fillRect(0, 0, 800, 800);
             drawing.fillStyle = 'blue'; drawing.fillRect(800, 0, 800, 800);
             const exif = new Uint8Array([0xff, 0xe1, 0, 34, 0x45, 0x78, 0x69, 0x66, 0, 0,
                 0x4d, 0x4d, 0, 42, 0, 0, 0, 8, 0, 1,
                 0x01, 0x12, 0, 3, 0, 0, 0, 1, 0, 6, 0, 0, 0, 0, 0, 0]);
             return new Promise((done) => canvas.toBlob(done, 'image/jpeg', 0.9)).then((blob) => {
                 choose(new File([blob.slice(0, 2), exif, blob.slice(2)], 'phone.jpg', { type: 'image/jpeg' }));
                 return document.getElementById('avatar').form.hasAttribute('data-shrinking');
             })";
        assert_eq!(
            page.eval(&[CHOOSE, turned].concat()).await?,
            Value::Bool(true),
            "the photo being shrunk"
        );
        page.until(
            "the photo shrunk",
            "return !document.getElementById('avatar').form.hasAttribute('data-shrinking')",
        )
        .await?;
        let seen = page
            .eval(
                "return createImageBitmap(document.getElementById('avatar').files[0], { imageOrientation: 'none' })
                     .then((photo) => {
                         const canvas = document.createElement('canvas');
                         canvas.width = photo.width; canvas.height = photo.height;
                         const drawing = canvas.getContext('2d', { willReadFrequently: true });
                         drawing.drawImage(photo, 0, 0);
                         const colour = (part) => {
                             const [red, , blue] = drawing.getImageData(photo.width / 2, photo.height * part, 1, 1).data;
                             return red > 200 && blue < 60 ? 'red' : blue > 200 && red < 60 ? 'blue' : 'neither';
                         };
                         return { width: photo.width, height: photo.height, top: colour(0.25), foot: colour(0.75) };
                     })",
            )
            .await?;
        assert_eq!(
            seen,
            serde_json::json!({ "width": 512, "height": 1024, "top": "red", "foot": "blue" }),
            "the photo upright, at the shrink's side"
        );
        Ok(())
    })
    .await;
}

/// Signed out in place, Back shows no account page: its request is
/// answered as signed out (401), so it loads plainly, and the browser is
/// sent to the sign-in.
#[tokio::test]
async fn back_after_signing_out_shows_no_account() {
    browse(|page| async move {
        let email = mailbox("signed-out");
        page.sign_up("Ana", &email).await?;
        page.sign_in(&email, PASSWORD).await?;
        page.open("/").await?;
        page.mark().await?;
        page.move_to("header a[href='/login']", "/account").await?;
        assert!(page.says(&email).await?, "the account page before");
        page.press("form[action='/logout'] button[type=submit]")
            .await?;
        page.until(
            "signed out, the sign-in page",
            "return location.pathname === '/login' && !!document.querySelector('form[action=\"/login\"]')",
        )
        .await?;
        page.settled().await?;
        assert!(page.in_place().await?, "signed out in place");
        page.allow_failed_load(401, "/account");
        page.eval("history.back()").await?;
        page.until(
            "the sign-in page loaded plainly",
            "return window.__e2eMark !== true && location.pathname === '/login'
                 && document.readyState === 'complete'",
        )
        .await?;
        assert!(!page.says(&email).await?, "nothing of the account");
        Ok(())
    })
    .await;
}

/// A chosen picture the shrink can't better goes as it was, and of two
/// chosen one after the other the last goes (src/islands/shrink.rs): a
/// JPEG already within its side and bytes is left as it is, a file the
/// browser can't read as a picture (an iPhone's HEIC in Chrome) stays the
/// original for the server to judge, and an earlier run still working puts
/// nothing in the field. Each time the form's buttons are out of use while
/// it works, and back in use once it's done.
#[tokio::test]
async fn a_picture_the_shrink_cant_better_goes_as_it_was_and_the_last_chosen_goes() {
    browse(|page| async move {
        let email = mailbox("pictures");
        page.sign_up("Ana", &email).await?;
        page.sign_in(&email, PASSWORD).await?;
        page.open("/account").await?;
        // Each time the buttons go out of use and back, counted; a picture
        // put in the field as a person's choice is, its change sent.
        let watched = "window.__held = 0; window.__freed = 0;
             window.__picture = picture;
             const button = document.querySelector(\"form[action='/account/avatar'] button[type=submit]\");
             // A change of state, not of the attribute: a second picture
             // sets `aria-disabled` again on a button already out of use.
             const out = () => button.getAttribute('aria-disabled') === 'true';
             let held = out();
             new MutationObserver(() => {
                 if (out() === held) return;
                 held = out();
                 if (held) window.__held++; else window.__freed++;
             }).observe(button, { attributes: true, attributeFilter: ['aria-disabled'] });
             window.__choose = (...files) => {
                 const field = document.getElementById('avatar');
                 for (const file of files) {
                     const chosen = new DataTransfer();
                     chosen.items.add(file);
                     field.files = chosen.files;
                     field.dispatchEvent(new Event('change', { bubbles: true }));
                 }
             }";
        page.eval(&[PICTURE, watched].concat()).await?;
        let field = "document.getElementById('avatar').files[0]";
        let button = "document.querySelector(\"form[action='/account/avatar'] button[type=submit]\")";
        // Released: the buttons back in use, the form's mark gone, so the
        // busy look with it (style/tailwind.css).
        let done = |freed: u32| {
            format!(
                "return window.__held === {freed} && window.__freed === {freed}
                    && !{button}.hasAttribute('aria-disabled')
                    && !{button}.form.hasAttribute('data-shrinking')"
            )
        };

        // A small JPEG, left as it is.
        page.eval(
            "window.__picture(400, 300, 'image/jpeg').then((blob) => {
                 window.__small = blob.size;
                 window.__choose(new File([blob], 'small.jpg', { type: 'image/jpeg' }));
             })",
        )
        .await?;
        page.until("the small JPEG looked at", &done(1)).await?;
        assert_eq!(
            page.eval(&format!(
                "return {field}.name === 'small.jpg' && {field}.size === window.__small"
            ))
            .await?,
            Value::Bool(true),
            "the small JPEG left as it was"
        );

        // No picture the browser can read: the original stays.
        page.eval(
            "window.__choose(new File([new Uint8Array([0, 1, 2, 3])], 'phone.heic', { type: 'image/heic' }))",
        )
        .await?;
        page.until("the unreadable file looked at", &done(2)).await?;
        assert_eq!(
            page.eval(&format!("return {field}.name")).await?,
            Value::from("phone.heic"),
            "the unreadable file left as it was"
        );

        // Two large pictures, one right after the other: the second goes,
        // the buttons back in use once both are done.
        page.eval(
            "Promise.all([window.__picture(2400, 1600, 'image/png'), window.__picture(2400, 1600, 'image/png')])
                 .then(([first, second]) => window.__choose(
                     new File([first], 'first.png', { type: 'image/png' }),
                     new File([second], 'second.png', { type: 'image/png' })))",
        )
        .await?;
        page.until("both pictures shrunk", &done(3)).await?;
        assert_eq!(
            page.eval(&format!("return {field}.name")).await?,
            Value::from("second.jpg"),
            "the last chosen goes"
        );
        Ok(())
    })
    .await;
}

/// Two forms on one page hold apart (src/islands/shrink.rs): a large
/// picture chosen in one, then at once a small JPEG in the other, each
/// form marked with its own run while it works, and each released by its
/// own, the large one shrunk into its field. A run counted for the whole
/// page left the first form held for good, its picture never put. The
/// second form is the test's own, a copy of the avatar's field, since a
/// page of the starter has one.
#[tokio::test]
async fn two_forms_shrink_and_are_released_apart() {
    browse(|page| async move {
        let email = mailbox("two-forms");
        page.sign_up("Ana", &email).await?;
        page.sign_in(&email, PASSWORD).await?;
        page.open("/account").await?;
        let both = "const avatar = document.getElementById('avatar');
                 const form = document.createElement('form');
                 form.id = 'e2e-second';
                 const field = document.createElement('input');
                 field.type = 'file'; field.id = 'e2e-second-field';
                 field.setAttribute('data-shrink', avatar.getAttribute('data-shrink'));
                 field.setAttribute('data-shrink-under', avatar.getAttribute('data-shrink-under'));
                 const button = document.createElement('button');
                 button.type = 'submit'; button.textContent = 'Send';
                 form.append(field, button);
                 form.addEventListener('submit', (event) => event.preventDefault());
                 document.querySelector('main').append(form);
                 const choose = (field, file) => {
                     const chosen = new DataTransfer();
                     chosen.items.add(file);
                     field.files = chosen.files;
                     field.dispatchEvent(new Event('change', { bubbles: true }));
                 };
                 return Promise.all([picture(2400, 1600, 'image/png'), picture(400, 300, 'image/jpeg')])
                     .then(([large, small]) => {
                         window.__small = small.size;
                         choose(field, new File([large], 'large.png', { type: 'image/png' }));
                         choose(avatar, new File([small], 'small.jpg', { type: 'image/jpeg' }));
                         const marks = [form, avatar.form].map((held) => held.getAttribute('data-shrinking'));
                         return { marks, disabled: [button, avatar.form.querySelector('button[type=submit]')]
                             .map((button) => button.getAttribute('aria-disabled') === 'true') };
                     })";
        let held = page.eval(&[PICTURE, both].concat()).await?;
        page.until(
            "both forms released, each with its own picture",
            "const second = document.getElementById('e2e-second');
             const avatar = document.getElementById('avatar');
             const large = second.querySelector('input').files[0];
             const small = avatar.files[0];
             return !second.hasAttribute('data-shrinking') && !avatar.form.hasAttribute('data-shrinking')
                 && !second.querySelector('button').hasAttribute('aria-disabled')
                 && !avatar.form.querySelector('button[type=submit]').hasAttribute('aria-disabled')
                 && !!large && large.name === 'large.jpg' && large.type === 'image/jpeg'
                 && !!small && small.name === 'small.jpg' && small.size === window.__small",
        )
        .await?;
        // As they worked, read right after both were chosen.
        assert_eq!(
            held["disabled"],
            serde_json::json!([true, true]),
            "both forms' buttons out of use while they work"
        );
        let marks = held["marks"].as_array().cloned().unwrap_or_default();
        assert!(
            marks.len() == 2 && marks.iter().all(Value::is_string) && marks[0] != marks[1],
            "each form marked with a run of its own while it works: {held}"
        );
        Ok(())
    })
    .await;
}

/// Signed in, the header's sign-in on the home page (which links it to
/// everyone) leads to the account, in place, the address the account's
/// (`Guest`, controllers/signed.rs).
#[tokio::test]
async fn the_sign_in_leads_a_signed_in_person_to_the_account() {
    browse(|page| async move {
        let email = mailbox("guest");
        page.sign_up("Ana", &email).await?;
        page.sign_in(&email, PASSWORD).await?;
        page.open("/").await?;
        page.mark().await?;
        page.move_to("header a[href='/login']", "/account").await?;
        assert!(page.in_place().await?, "the account without a page load");
        assert!(page.says(&email).await?, "the account page, as the account");
        Ok(())
    })
    .await;
}

/// A newer build's answer to a sign-in, whose post led on to a page, loads
/// that page plainly: the post's redirect was followed, so a GET goes
/// again, never the post (`newer_build`, src/islands.rs). The made answer
/// keeps the post's address ([`Page::answer_with`]), so the page loaded is
/// `/login`, already signed in, which sends on to the account.
#[tokio::test]
async fn a_newer_builds_answer_to_a_sign_in_loads_its_page_plainly() {
    browse(|page| async move {
        let email = mailbox("newer");
        page.sign_up("Ana", &email).await?;
        page.open("/login").await?;
        page.mark().await?;
        page.answer_with("/login", NEWER_BUILD).await?;
        page.type_into("#email", &email).await?;
        page.type_into("#password", PASSWORD).await?;
        page.press("form[action='/login'] button[type=submit]")
            .await?;
        page.until(
            "a page loaded plainly",
            "return window.__e2eMark !== true && document.readyState === 'complete'",
        )
        .await?;
        page.ready().await?;
        page.open("/account").await?;
        assert_eq!(page.path().await?, "/account", "signed in by the one post");
        Ok(())
    })
    .await;
}

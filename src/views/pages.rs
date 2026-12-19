//! Each page's name, said as its title and its heading, and as a link to
//! it where one names it. A button's words stay the button's.

/// The sign-in (views/login.rs).
pub const SIGN_IN: &str = "Sign in";

/// The sign-in's code step (views/login.rs).
pub const SIGN_IN_CODE: &str = "Your sign-in code";

/// The reset link's form (views/reset.rs).
pub const NEW_PASSWORD: &str = "Choose a new password";

/// `/verify` without a token: the welcome mail sent again
/// (views/verify.rs).
pub const RESEND_WELCOME: &str = "Send the welcome mail again";

/// After a deletion (views/account.rs).
pub const ACCOUNT_DELETED: &str = "Your account is deleted";

/// After a post that mails a link: signing up, the forgotten password,
/// the welcome mail again (views/register.rs, forgot.rs, verify.rs).
pub const CHECK_YOUR_MAIL: &str = "Check your mail";

/// After a new password from the reset link (views/reset.rs).
pub const PASSWORD_CHANGED: &str = "Your password is changed";

/// A reset link run out or used (views/reset.rs).
pub const RESET_LINK_EXPIRED: &str = "This link has expired";

/// After the welcome mail's link (views/verify.rs).
pub const EMAIL_VERIFIED: &str = "Your email is verified";

/// A welcome mail's link run out or used (views/verify.rs).
pub const VERIFY_LINK_GONE: &str = "This link no longer works";

/// Signing up (views/register.rs).
pub const SIGN_UP: &str = "Sign up";

/// The forgotten password's form (views/forgot.rs), and the sign-in's link
/// to it.
pub const FORGOT_PASSWORD: &str = "Forgot your password?";

/// The page the welcome mail's link opens (views/verify.rs).
pub const VERIFY_EMAIL: &str = "Verify your email";

/// The account page (views/account.rs), and the signed-in page's link to
/// it.
pub const ACCOUNT: &str = "Your account";

/// The page not found (views/not_found.rs).
pub const NOT_FOUND: &str = "Page not found";

/// What the page not found says, its lead and its description alike.
pub const NOT_FOUND_SAYS: &str = "The page you asked for does not exist or has moved.";

/// The 429 page (views/too_many_requests.rs).
pub const TOO_MANY_REQUESTS: &str = "Too many requests";

/// The template's parts, for the browser tests (views/parts.rs).
pub const PARTS: &str = "Parts";

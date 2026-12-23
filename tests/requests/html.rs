//! A refused form, tested one way: the refused field alone marked, focused,
//! pointing at its line and cleared with it, or nothing refused. As an
//! islands app on this stack tests it (2026-12-08); the markup is
//! `RefusedForm` and `refused_field` and the forms in `src/views/`.

use std::collections::BTreeSet;

/// Each start tag in `body`, its text between `<` and `>`, a `>` inside
/// quotes kept: the request tests' one reader of a page's tags.
pub(super) fn start_tags(body: &str) -> impl Iterator<Item = &str> {
    body.split('<').skip(1).filter_map(|rest| {
        if rest.starts_with('/') || rest.starts_with('!') {
            return None;
        }
        let mut quoted = false;
        let end = rest.char_indices().find_map(|(at, c)| match c {
            '"' => {
                quoted = !quoted;
                None
            }
            '>' if !quoted => Some(at),
            _ => None,
        })?;
        Some(&rest[..end])
    })
}

/// `value` as the browser reads it, its character references turned back
/// into the characters the server escaped.
fn unescaped(value: &str) -> String {
    value
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

/// Every attribute of a tag's text, `(name, value)`, the value as the
/// browser reads it, empty where it has none; double-quoted as the server
/// writes them, single-quoted or bare read too.
pub(super) fn attributes(tag: &str) -> Vec<(&str, String)> {
    let mut found = Vec::new();
    let mut rest = tag
        .split_once(char::is_whitespace)
        .map_or("", |(_, attributes)| attributes);
    while let Some(at) = rest.find(|c: char| !c.is_whitespace() && c != '/') {
        rest = &rest[at..];
        let end = rest
            .find(|c: char| c == '=' || c.is_whitespace())
            .unwrap_or(rest.len());
        let name = &rest[..end];
        rest = &rest[end..];
        let value = match rest.strip_prefix('=') {
            Some(after) => {
                let (value, after) = match after.chars().next() {
                    Some(quote @ ('"' | '\'')) => {
                        after[1..].split_once(quote).unwrap_or((&after[1..], ""))
                    }
                    _ => after.split_once(char::is_whitespace).unwrap_or((after, "")),
                };
                rest = after;
                value
            }
            None => "",
        };
        if !name.is_empty() {
            found.push((name, unescaped(value)));
        }
    }
    found
}

/// The value of `tag`'s attribute `name` (`""` for a bare one), the name
/// whole: `aria-invalid` is not `x-bind:aria-invalid`.
fn attribute(tag: &str, name: &str) -> Option<String> {
    attributes(tag)
        .into_iter()
        .find_map(|(named, value)| (named == name).then_some(value))
}

/// The ids of the fields `body` marks refused (`aria-invalid="true"`).
fn marked_refused(body: &str) -> BTreeSet<String> {
    start_tags(body)
        .filter(|tag| attribute(tag, "aria-invalid").as_deref() == Some("true"))
        .filter_map(|tag| attribute(tag, "id"))
        .collect()
}

/// That `body` refuses the field `id` alone: marked, focused, pointing at
/// the alert `line`, which is there.
pub fn assert_field_refused(body: &str, id: &str, line: &str) {
    assert_eq!(
        marked_refused(body),
        BTreeSet::from([id.to_owned()]),
        "the fields marked refused: {body}"
    );
    let field = start_tags(body)
        .find(|tag| attribute(tag, "id").as_deref() == Some(id))
        .unwrap_or_else(|| panic!("no field #{id}: {body}"));
    assert!(
        attribute(field, "autofocus").is_some(),
        "#{id} not focused: {field}"
    );
    assert!(
        attribute(field, "aria-describedby").is_some_and(|ids| ids.split(' ').any(|it| it == line)),
        "#{id} not described by #{line}: {field}"
    );
    // Cleared with its line once it passes, as every refused field is.
    assert_eq!(
        attribute(field, "x-bind:aria-invalid").as_deref(),
        Some("invalid"),
        "#{id}: {field}"
    );
    assert!(
        attribute(field, "x-on:change").is_some(),
        "#{id} not cleared on change: {field}"
    );
    let shown = start_tags(body)
        .find(|tag| attribute(tag, "id").as_deref() == Some(line))
        .unwrap_or_else(|| panic!("no line #{line}: {body}"));
    assert_eq!(
        attribute(shown, "role").as_deref(),
        Some("alert"),
        "#{line}: {shown}"
    );
    assert_eq!(
        attribute(shown, "x-bind:class").as_deref(),
        Some("{ invisible: !invalid }"),
        "#{line}: {shown}"
    );
}

/// That `body` refuses nothing: no field marked, none pointing at a line,
/// no problem line.
pub fn assert_none_refused(body: &str) {
    assert!(
        marked_refused(body).is_empty(),
        "a field marked refused: {body}"
    );
    for tag in start_tags(body) {
        assert!(
            attribute(tag, "aria-describedby").is_none(),
            "a field pointing at a line: {tag}"
        );
        assert!(
            !attribute(tag, "id").is_some_and(|id| id.ends_with("-problem")),
            "a problem line: {tag}"
        );
    }
}

/// A page refusing `email`, `name` left alone.
const REFUSED_PAGE: &str = r#"<p id="sign-up-problem" role="alert" x-bind:class="{ invisible: !invalid }">Invalid email</p><form x-data="{ a: 1 > 0 }"><input id="name" name="name"><input id="email" name="email" autofocus aria-invalid="true" aria-describedby="sign-up-problem" x-on:change="invalid = !$el.checkValidity()" x-bind:aria-invalid="invalid"></form>"#;

/// An attribute is read by its name, never by its word in another's value.
#[test]
fn a_word_in_a_value_is_no_attribute() {
    let field = r#"input placeholder="Your id here" id="email" required"#;
    assert_eq!(attribute(field, "id").as_deref(), Some("email"));
    assert_eq!(attribute(field, "required").as_deref(), Some(""));
    assert_eq!(attribute(field, "here"), None);
}

#[test]
fn the_refusal_is_read_from_the_page() {
    assert_eq!(
        marked_refused(REFUSED_PAGE),
        BTreeSet::from(["email".to_owned()])
    );
    assert_field_refused(REFUSED_PAGE, "email", "sign-up-problem");
}

#[test]
#[should_panic(expected = "the fields marked refused")]
fn another_field_refused_fails() {
    assert_field_refused(REFUSED_PAGE, "name", "sign-up-problem");
}

#[test]
#[should_panic(expected = "not focused")]
fn a_refused_field_without_the_focus_fails() {
    assert_field_refused(
        &REFUSED_PAGE.replace(" autofocus", ""),
        "email",
        "sign-up-problem",
    );
}

#[test]
#[should_panic(expected = "no line")]
fn a_refused_field_without_its_line_fails() {
    let without = REFUSED_PAGE.replace(r#"<p id="sign-up-problem""#, r#"<p id="gone""#);
    assert_field_refused(&without, "email", "sign-up-problem");
}

#[test]
#[should_panic(expected = "not cleared on change")]
fn a_refused_field_that_never_clears_fails() {
    assert_field_refused(
        &REFUSED_PAGE.replace(r#" x-on:change="invalid = !$el.checkValidity()""#, ""),
        "email",
        "sign-up-problem",
    );
}

#[test]
#[should_panic(expected = "a field marked refused")]
fn a_refusing_page_is_not_one_refusing_nothing() {
    assert_none_refused(REFUSED_PAGE);
}

#[test]
fn a_page_refusing_nothing_passes() {
    assert_none_refused(
        r#"<div x-data="{ invalid: false }"><form><input id="email" name="email"></form></div>"#,
    );
}

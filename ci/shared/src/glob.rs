//! The settings' globs, matched as the shell's `case` matches them: `*`
//! any run of characters (a `/` too), `?` one, `[…]` one of a set (`!` or
//! `^` first: none of it), `\` the next character as it is.

/// Whether `text` matches `pattern`.
pub fn matches(pattern: &str, text: &str) -> bool {
    let pattern: Vec<char> = pattern.chars().collect();
    let text: Vec<char> = text.chars().collect();
    let (mut p, mut t) = (0, 0);
    // The last `*` and where its run of text began, to try one longer.
    let mut star: Option<(usize, usize)> = None;
    while t < text.len() {
        match pattern.get(p) {
            Some('*') => {
                star = Some((p, t));
                p += 1;
                continue;
            }
            Some(_) => {
                if let Some(width) = one(&pattern[p..], text[t]) {
                    p += width;
                    t += 1;
                    continue;
                }
            }
            None => {}
        }
        match star {
            Some((at, from)) => {
                p = at + 1;
                t = from + 1;
                star = Some((at, from + 1));
            }
            None => return false,
        }
    }
    pattern[p..].iter().all(|&c| c == '*')
}

/// Whether the pattern's first item takes `c`: its width where it does.
fn one(pattern: &[char], c: char) -> Option<usize> {
    match pattern.first()? {
        '?' => Some(1),
        '\\' => (pattern.get(1) == Some(&c)).then_some(2),
        '[' => set(pattern, c).unwrap_or((pattern[0] == c).then_some(1)),
        &own => (own == c).then_some(1),
    }
}

/// A `[…]` set: `Some(answer)` where it closes, `None` where it is a plain `[`.
fn set(pattern: &[char], c: char) -> Option<Option<usize>> {
    let mut at = 1;
    let negated = matches!(pattern.get(at), Some('!' | '^'));
    if negated {
        at += 1;
    }
    let mut found = false;
    let mut first = true;
    while let Some(&item) = pattern.get(at) {
        if item == ']' && !first {
            return Some((found != negated).then_some(at + 1));
        }
        first = false;
        if pattern.get(at + 1) == Some(&'-') && pattern.get(at + 2).is_some_and(|&end| end != ']') {
            found |= (item..=pattern[at + 2]).contains(&c);
            at += 3;
        } else {
            found |= item == c;
            at += 1;
        }
    }
    None
}

/// Whether `path` matches one of `globs`.
pub fn any(globs: &[&str], path: &str) -> bool {
    globs.iter().any(|glob| matches(glob, path))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_glob_matches_as_case_does() {
        for (pattern, text, said) in [
            ("*.md", "README.md", true),
            ("*.md", "docs/a.md", true),
            ("docs/*", "docs/a/b.md", true),
            ("docs/*", "docsx/a", false),
            ("style/*", "style/", true),
            ("src/views/*", "src/views.rs", false),
            ("a?c", "abc", true),
            ("a?c", "ac", false),
            ("*", "", true),
            ("", "", true),
            ("", "a", false),
            ("[ab]x", "bx", true),
            ("[!ab]x", "bx", false),
            ("[a-c]x", "cx", true),
            ("[x", "[x", true),
            (r"\*", "*", true),
            (r"\*", "a", false),
            ("*a*b", "xaxxb", true),
            ("*a*b", "xaxxbx", false),
            (".claude/*", ".claude/review.md", true),
        ] {
            assert_eq!(matches(pattern, text), said, "{pattern} {text}");
        }
    }
}

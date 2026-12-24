//! `categories <libapp.a> <the app's binary>`: every Objective-C category
//! method the app's static library holds is in the built iPhone app. A
//! static link drops an archive member no symbol is asked of, a category's
//! with it, and a call to its method then aborts the app on its first
//! launch. The methods are compared, not the categories: the linker merges
//! a category into its class and its record loses its name, its methods
//! keep theirs. Run by `app-for` after every iPhone build.

use std::{collections::BTreeSet, ffi::OsString, fmt, path::Path};

use crate::{steps, words};

const USAGE: &str = "usage: cargo xtask categories <libapp.a> <the app's binary>";

/// Why the two were not compared, or what the app lost.
pub enum Refusal {
    /// Nothing to compare: a file missing, or the app's names stripped.
    Unread(String),
    /// The library holds no category methods (or was read wrong).
    Empty(String),
    /// Methods in the library and not in the app.
    Missing {
        library: String,
        methods: Vec<String>,
    },
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unread(why) | Self::Empty(why) => f.write_str(why),
            Self::Missing { library, methods } => write!(
                f,
                "category methods in {library} but not in the app, a call to any of them aborts it:\n{}",
                methods.join("\n")
            ),
        }
    }
}

/// The word: silent where nothing is missing; the methods missing, 1;
/// nothing to compare (a library with none too) or a wrong call, 2.
pub fn word(args: &[OsString]) -> u8 {
    let texts = words::texts(args).unwrap_or_default();
    let [library, binary] = texts.as_slice() else {
        eprintln!("{USAGE}");
        return 2;
    };
    match check(Path::new(library), Path::new(binary)) {
        Ok(()) => 0,
        Err(refusal) => {
            eprintln!("shared-ci categories: {refusal}");
            match refusal {
                Refusal::Unread(_) | Refusal::Empty(_) => 2,
                Refusal::Missing { .. } => 1,
            }
        }
    }
}

/// The library's category methods against the binary's; a library with
/// none is said, never passed in silence.
pub fn check(library: &Path, binary: &Path) -> Result<(), Refusal> {
    if !library.is_file() {
        return Err(Refusal::Unread(format!(
            "no library at {}",
            library.display()
        )));
    }
    if !binary.is_file() {
        return Err(Refusal::Unread(format!(
            "no binary at {}",
            binary.display()
        )));
    }
    let held = methods(library)?;
    if held.is_empty() {
        return Err(Refusal::Empty(format!(
            "no category methods read from {}",
            library.display()
        )));
    }
    // None at all in the app is a binary stripped of their names, which
    // says nothing of the link.
    let linked = methods(binary)?;
    if linked.is_empty() {
        return Err(Refusal::Unread(format!(
            "no category methods read from {}: its symbols stripped, nothing to compare",
            binary.display()
        )));
    }
    let missing: Vec<String> = held.difference(&linked).cloned().collect();
    if missing.is_empty() {
        Ok(())
    } else {
        Err(Refusal::Missing {
            library: library.display().to_string(),
            methods: missing,
        })
    }
}

/// A file's category methods as nm names them, `+[Class(Category)
/// selector]`. nm exits non-zero on an archive member with no symbols of
/// its own, which says nothing of the rest: its status is not read, but a
/// file it lists nothing of was not read at all.
fn methods(path: &Path) -> Result<BTreeSet<String>, Refusal> {
    let listed = steps::command("nm")
        .arg("-m")
        .arg(path)
        .output()
        .map_err(|e| Refusal::Unread(format!("nm did not run: {e}")))?;
    if listed.stdout.is_empty() {
        return Err(Refusal::Unread(format!(
            "nm listed nothing of {}: {}",
            path.display(),
            String::from_utf8_lossy(&listed.stderr).trim()
        )));
    }
    Ok(category_methods(&String::from_utf8_lossy(&listed.stdout)))
}

/// Every `[+-][Class(Category) selector]` in `text`.
fn category_methods(text: &str) -> BTreeSet<String> {
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let mut found = BTreeSet::new();
    for (start, _) in text.match_indices(['+', '-']) {
        let rest = &text[start + 1..];
        let Some(rest) = rest.strip_prefix('[') else {
            continue;
        };
        let class_end = rest.find(|c: char| !word(c)).unwrap_or(rest.len());
        let Some(after_class) = rest[class_end..].strip_prefix('(') else {
            continue;
        };
        let category_end = after_class
            .find(|c: char| !word(c))
            .unwrap_or(after_class.len());
        let Some(selector) = after_class[category_end..].strip_prefix(") ") else {
            continue;
        };
        let Some(selector_end) = selector.find([']', '\n']) else {
            continue;
        };
        if !selector[selector_end..].starts_with(']') {
            continue;
        }
        let end = text.len() - selector.len() + selector_end + 1;
        found.insert(text[start..end].to_owned());
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nms_lines_give_their_category_methods_alone() {
        let text = "0000 (__TEXT,__text) non-external -[NSData(GULGzip) gul_data]\n\
                    0001 (__TEXT,__text) non-external +[FIRApp configure]\n\
                    0002 (__TEXT,__text) non-external -[NSData(Gzip) un zipped:with:]\n\
                    0003 -[broken(";
        let found: Vec<String> = category_methods(text).into_iter().collect();
        assert_eq!(
            found,
            [
                "-[NSData(GULGzip) gul_data]",
                "-[NSData(Gzip) un zipped:with:]"
            ]
        );
    }
}

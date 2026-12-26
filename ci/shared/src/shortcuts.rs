//! `check`'s part for the phones' Swift and Kotlin: no shortcut gets round
//! a check.
//!
//! Every tracked or new `.swift`, `.kt` and `.kts` on disk, Tauri's own
//! `gen/android/buildSrc/` left out, read as text: its words in code alone
//! (comments, strings and literals passed over, the code inside a `"${…}"`
//! or a `\(…)` read), its comments' words in comments alone. What is forced
//! (`x!`, `as!`, `try!`, a `T!` but a function's parameter, `x!!`) is
//! refused in the apps' code and allowed in tests (a folder whose name ends
//! in `Tests`, Gradle's `src/test` and `src/androidTest`). A check
//! silenced or an unsafe word needs its reason on a line of its own right
//! above, one line each: `// shortcut kept: <why>`. A comment or a
//! `.swift-format-ignore` that hides code from `swift format` is refused
//! everywhere. Not by Apple's rules (`NeverForceUnwrap` and its two): they
//! pass over all that stands under an `as` and inside a variable's body.

use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

use crate::nextest;

/// The line above a word that says why it stays, its reason after it.
const KEPT: &str = "// shortcut kept: ";

/// The file that hides others from `swift format`.
const IGNORE_FILE: &str = ".swift-format-ignore";

/// Swift's words a value follows, so a `/` after one opens a regex.
const BEFORE_A_VALUE: &[&str] = &[
    "return", "in", "case", "where", "if", "while", "guard", "try", "await", "else", "throw", "is",
    "as", "do", "switch", "repeat", "for", "defer",
];

/// The marks Swift's operators are made of.
const OPERATOR: &str = "/=-+!*%<>&|^~?";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Language {
    Swift,
    Kotlin,
}

impl Language {
    fn of(file: &str) -> Option<Self> {
        match Path::new(file).extension()?.to_str()? {
            "swift" => Some(Self::Swift),
            "kt" | "kts" => Some(Self::Kotlin),
            _ => None,
        }
    }

    /// Refused without its reason above it, each as its words in code.
    fn needs_a_reason(self) -> &'static [&'static [&'static str]] {
        match self {
            Self::Swift => &[
                &["@", "unchecked"],
                &["nonisolated", "(", "unsafe", ")"],
                &["unowned", "(", "unsafe", ")"],
                &["unsafeBitCast"],
                &["@", "preconcurrency"],
                &["assumeIsolated"],
                &["@", "diagnose"],
            ],
            Self::Kotlin => &[&["Suppress"], &["SuppressLint"], &["SuppressWarnings"]],
        }
    }
}

/// What the project's Swift and Kotlin among `files` holds that it may not,
/// each `file:line: what`; `None` where there is no such file.
pub fn check(root: &Path, files: &[String]) -> Option<Vec<String>> {
    let mut files: Vec<(&str, Language)> = files
        .iter()
        .filter(|file| !format!("/{file}").contains("/gen/android/buildSrc/"))
        .filter_map(|file| Some((file.as_str(), Language::of(file)?)))
        .filter(|(file, _)| root.join(file).is_file())
        .collect();
    files.sort_unstable_by_key(|(file, _)| *file);
    files.dedup();
    if files.is_empty() {
        return None;
    }
    let mut found = Vec::new();
    for (file, language) in &files {
        match nextest::text_of(&root.join(file)) {
            Some(text) => found.extend(
                finds(&text, *language, in_tests(file, *language))
                    .into_iter()
                    .map(|(line, what)| format!("{file}:{line}: {what}")),
            ),
            None => found.push(format!("{file}: not read")),
        }
    }
    let swift = files
        .iter()
        .filter(|(_, language)| *language == Language::Swift)
        .map(|(file, _)| *file);
    for ignore in ignore_files(root, swift) {
        found.push(format!(
            "{}: it hides files from swift format; delete it",
            ignore.strip_prefix(root).unwrap_or(&ignore).display()
        ));
    }
    Some(found)
}

/// Whether a file is a test's: under a folder whose name ends in `Tests`
/// (Swift), in Gradle's `src/test` or `src/androidTest` (Kotlin), never a
/// package of that name in another source set (`src/main/java/…`).
fn in_tests(file: &str, language: Language) -> bool {
    let mut folders: Vec<&str> = file.split('/').collect();
    folders.pop();
    match language {
        Language::Swift => folders.iter().any(|folder| folder.ends_with("Tests")),
        Language::Kotlin => (0..folders.len())
            .filter(|&at| folders[at] == "src")
            .find_map(|at| match folders.get(at + 1..)? {
                ["test" | "androidTest", ..] => Some(true),
                [_, "java" | "kotlin", ..] => Some(false),
                _ => None,
            })
            .unwrap_or(false),
    }
}

/// Every ignore file on disk beside a Swift file or above it, the disk's
/// top included, as `swift format` looks for them.
fn ignore_files<'a>(root: &Path, swift: impl Iterator<Item = &'a str>) -> BTreeSet<PathBuf> {
    let folders: BTreeSet<PathBuf> = swift
        .flat_map(|file| {
            root.join(file)
                .ancestors()
                .skip(1)
                .map(Path::to_owned)
                .collect::<Vec<_>>()
        })
        .collect();
    folders
        .into_iter()
        .map(|folder| folder.join(IGNORE_FILE))
        .filter(|ignore| ignore.is_file())
        .collect()
}

/// What a file holds that it may not: each find's line and what it is.
fn finds(text: &str, language: Language, test: bool) -> Vec<(usize, String)> {
    let mut reader = Reader::new(text, language);
    let read = reader.code(None);
    let Reader {
        words, comments, ..
    } = reader;
    let mut refused = Vec::new();
    // Each needs its reason above it.
    let mut silenced: Vec<(usize, String)> = Vec::new();

    if !test {
        let parameters = parameters(&words);
        for (at, word) in words.iter().enumerate() {
            if word.text == "unsafelyUnwrapped" || word.forced && !parameters.contains(&at) {
                refused.push((
                    word.line,
                    format!(
                        "`{}`: forced; a missing value, a wrong type or an error crashes here, so take that case too",
                        word.text
                    ),
                ));
            }
        }
    }
    for (at, word) in words.iter().enumerate() {
        for shape in language.needs_a_reason() {
            if starts_with(&words[at..], shape)
                && !(language == Language::Kotlin && plainly_imported(&words, at))
            {
                silenced.push((word.line, shape.concat()));
            }
        }
    }

    let mut kept = BTreeSet::new();
    for comment in &comments {
        if comment.alone
            && comment
                .text
                .strip_prefix(KEPT)
                .is_some_and(|why| !why.trim().is_empty())
        {
            kept.insert(comment.line);
        }
        for (down, line) in comment.text.lines().enumerate() {
            let at = comment.line + down;
            match language {
                Language::Swift => {
                    if line.contains("swift-format-ignore") {
                        refused.push((
                            at,
                            "`swift-format-ignore`: it hides code from swift format".to_owned(),
                        ));
                    }
                }
                Language::Kotlin => {
                    for word in ["noinspection", "ktlint-disable"] {
                        if line.contains(word) {
                            silenced.push((at, word.to_owned()));
                        }
                    }
                }
            }
        }
    }

    // A line's words take the kept lines right above it, one each.
    silenced.sort();
    let mut taken = (0, 0);
    for (line, word) in silenced {
        taken = if taken.0 == line {
            (line, taken.1 + 1)
        } else {
            (line, 1)
        };
        let has_its_own =
            line > taken.1 && (line - taken.1..line).all(|above| kept.contains(&above));
        if !has_its_own {
            refused.push((
                line,
                format!("`{word}`: say why on a line of its own right above, `{KEPT}<why>`"),
            ));
        }
    }
    if let Err(line) = read {
        refused.push((
            line,
            "opened here and never closed: nothing after it was read".to_owned(),
        ));
    }
    refused.sort();
    refused
}

/// Whether the words begin with these.
fn starts_with(words: &[Word], shape: &[&str]) -> bool {
    words.len() >= shape.len() && words.iter().zip(shape).all(|(word, own)| word.text == *own)
}

/// Whether the word ends an `import a.b.Word`, given no other name by `as`.
fn plainly_imported(words: &[Word], at: usize) -> bool {
    let mut first = at;
    while first >= 2 && words[first - 1].text == "." {
        first -= 2;
    }
    first >= 1
        && words[first - 1].text == "import"
        && words.get(at + 1).is_none_or(|next| next.text != "as")
}

/// The words in the types of the parameters Swift's functions declare,
/// where a `T!` is as Apple's own headers have it (`WKNavigation!`); not in
/// their default values.
fn parameters(words: &[Word]) -> BTreeSet<usize> {
    let mut types = BTreeSet::new();
    let text = |at: usize| words.get(at).map_or("", |word| word.text.as_str());
    for at in 0..words.len() {
        let mut open = match text(at) {
            "func" => at + 2,
            // `.init(…)` is a call.
            "init" if at == 0 || text(at - 1) != "." => match text(at + 1) {
                "!" | "?" => at + 2,
                _ => at + 1,
            },
            "subscript" => at + 1,
            _ => continue,
        };
        if text(open).starts_with('<') {
            let mut depth = 0_usize;
            while open < words.len() {
                if text(open) != "->" {
                    depth += text(open).matches('<').count();
                    depth = depth.saturating_sub(text(open).matches('>').count());
                }
                open += 1;
                if depth == 0 {
                    break;
                }
            }
        }
        if text(open) != "(" {
            continue;
        }
        // A default's own commas stand in its marks or its `Box<A, B>`.
        let (mut depth, mut default, mut angles) = (0_usize, false, 0_usize);
        for at in open..words.len() {
            match text(at) {
                "(" | "[" | "{" => depth += 1,
                ")" | "]" | "}" => depth -= 1,
                "=" if depth == 1 => (default, angles) = (true, 0),
                "," if depth == 1 && angles == 0 => default = false,
                _ if !default => {
                    types.insert(at);
                }
                "->" => {}
                other => {
                    angles += other.matches('<').count();
                    angles = angles.saturating_sub(other.matches('>').count());
                }
            }
            if depth == 0 {
                break;
            }
        }
    }
    types
}

/// A word of the code: a name, a number, an operator or one mark.
struct Word {
    text: String,
    line: usize,
    /// Swift's `!` right after a value or a type, Kotlin's `!!`.
    forced: bool,
}

struct Comment {
    text: String,
    line: usize,
    /// Nothing before it on its line.
    alone: bool,
}

/// A source file read to its words and its comments.
struct Reader {
    text: Vec<char>,
    at: usize,
    line: usize,
    language: Language,
    words: Vec<Word>,
    comments: Vec<Comment>,
    /// The line a value ended on, where the last thing read was one: a `/`
    /// after it on that line divides it.
    value: Option<usize>,
    /// Where the last comment ended.
    commented: usize,
}

impl Reader {
    fn new(text: &str, language: Language) -> Self {
        Self {
            // Both compilers end a line at a lone `\r` too, and pass over
            // the mark some editors put first.
            text: text
                .trim_start_matches('\u{feff}')
                .replace("\r\n", "\n")
                .replace('\r', "\n")
                .chars()
                .collect(),
            at: 0,
            line: 1,
            language,
            words: Vec::new(),
            comments: Vec::new(),
            value: None,
            commented: 0,
        }
    }

    fn peek(&self, ahead: usize) -> Option<char> {
        self.text.get(self.at + ahead).copied()
    }

    fn starts(&self, with: &str) -> bool {
        with.chars()
            .enumerate()
            .all(|(ahead, c)| self.peek(ahead) == Some(c))
    }

    /// How many characters in a row, `ahead` from here, are as asked.
    fn run(&self, ahead: usize, is: impl Fn(char) -> bool) -> usize {
        (ahead..)
            .take_while(|&ahead| self.peek(ahead).is_some_and(&is))
            .count()
    }

    fn row(&self, ahead: usize, c: char) -> usize {
        self.run(ahead, |own| own == c)
    }

    fn skip(&mut self, count: usize) {
        for _ in 0..count {
            if self.peek(0) == Some('\n') {
                self.line += 1;
            }
            self.at += 1;
        }
    }

    /// A word read, whether it ends a value, whether it is forced.
    fn word(&mut self, length: usize, value: bool, forced: bool) {
        let end = (self.at + length).min(self.text.len());
        self.words.push(Word {
            text: self.text[self.at..end].iter().collect(),
            line: self.line,
            forced,
        });
        self.skip(length);
        self.value = value.then_some(self.line);
    }

    /// The code from here to the file's end, or to the mark that closes
    /// `inside`; else the line of what was opened and never closed.
    fn code(&mut self, inside: Option<(char, char)>) -> Result<(), usize> {
        let from = self.line;
        let mut depth = 0_usize;
        let swift = self.language == Language::Swift;
        self.value = None;
        // A script's first line (`#!/usr/bin/env swift`) is no code.
        if self.at == 0 && self.starts("#!") {
            self.skip(self.run(0, |c| c != '\n'));
        }
        while let Some(c) = self.peek(0) {
            if let Some((open, close)) = inside {
                if c == open {
                    depth += 1;
                } else if c == close {
                    if depth == 0 {
                        self.word(1, true, false);
                        return Ok(());
                    }
                    depth -= 1;
                }
            }
            match c {
                '/' if self.starts("//") || self.starts("/*") => self.comment()?,
                '/' if swift && self.is_regex() => self.regex(0)?,
                '"' => self.string(0)?,
                '#' if swift => {
                    let hashes = self.row(0, '#');
                    match self.peek(hashes) {
                        Some('"') => self.string(hashes)?,
                        Some('/') => self.regex(hashes)?,
                        _ => self.skip(hashes),
                    }
                }
                '$' if !swift && self.peek(self.row(0, '$')) == Some('"') => {
                    self.string(self.row(0, '$'))?;
                }
                '\'' if !swift => self.character()?,
                '`' => self.quoted_name()?,
                '!' if !swift && self.starts("!!") => self.word(2, true, true),
                c if swift && OPERATOR.contains(c) => self.operator(c),
                c if in_name(c) => self.name(),
                c if c.is_whitespace() => self.skip(1),
                c => self.word(1, ")]}".contains(c), false),
            }
        }
        if inside.is_some() { Err(from) } else { Ok(()) }
    }

    fn name(&mut self) {
        let length = self.run(0, in_name);
        let name: String = self.text[self.at..self.at + length].iter().collect();
        let member = self.words.last().is_some_and(|before| before.text == ".");
        self.word(
            length,
            member || !BEFORE_A_VALUE.contains(&name.as_str()),
            false,
        );
    }

    /// Swift's `!` or `?` right after a value or a type, one mark whatever
    /// follows it (`a!=b` is `a! = b`), else the operator from here.
    fn operator(&mut self, mark: char) {
        if matches!(mark, '!' | '?') && self.follows() {
            let of_what_comes = self
                .words
                .last()
                .is_some_and(|before| matches!(before.text.as_str(), "try" | "as"));
            self.word(1, !of_what_comes, mark == '!');
            return;
        }
        // A `/` further in may open a regex: `!/a/.matches(b)`.
        let mut length = 1 + self.run(1, |c| c != '/' && OPERATOR.contains(c));
        // `Array<Int>!`, a type's own `!` and no operator's.
        if mark == '>'
            && self.follows()
            && self.peek(length - 1) == Some('!')
            && self
                .peek(length)
                .is_none_or(|c| c.is_whitespace() || ")]},;:.{/".contains(c))
        {
            length -= 1;
        }
        self.word(length, false, false);
    }

    /// Whether something stands right before here, as Swift reads it: no
    /// space, no comment and no mark that opens or parts.
    fn follows(&self) -> bool {
        self.at > self.commented
            && self.at > 0
            && !self.text[self.at - 1].is_whitespace()
            && !"([{,;:".contains(self.text[self.at - 1])
    }

    /// A comment, `//` to its line's end or `/* */`, which nests.
    fn comment(&mut self) -> Result<(), usize> {
        let (from, line) = (self.at, self.line);
        let alone = self.text[..from]
            .iter()
            .rev()
            .take_while(|&&c| c != '\n')
            .all(|c| c.is_whitespace());
        if self.starts("//") {
            self.skip(self.run(0, |c| c != '\n'));
        } else {
            let mut depth = 0_usize;
            loop {
                if self.starts("/*") {
                    depth += 1;
                    self.skip(2);
                } else if self.starts("*/") {
                    depth -= 1;
                    self.skip(2);
                    if depth == 0 {
                        break;
                    }
                } else if self.peek(0).is_some() {
                    self.skip(1);
                } else {
                    return Err(line);
                }
            }
        }
        self.comments.push(Comment {
            text: self.text[from..self.at].iter().collect(),
            line,
            alone,
        });
        self.commented = self.at;
        Ok(())
    }

    /// A string after its `marks` (Swift's `#`, Kotlin's `$`), the code
    /// inside it read.
    fn string(&mut self, marks: usize) -> Result<(), usize> {
        let from = self.line;
        let swift = self.language == Language::Swift;
        let hashes = if swift { marks } else { 0 };
        self.skip(marks);
        let many = self.starts("\"\"\"") && !(hashes > 0 && self.closes_on_its_line(hashes));
        let quotes = if many { 3 } else { 1 };
        self.skip(quotes);
        while let Some(c) = self.peek(0) {
            match c {
                '\n' if !many => return Err(from),
                '"' if self.row(0, '"') >= quotes && self.row(quotes, '#') >= hashes => {
                    // Kotlin's last quotes before its `"""` are the string's.
                    let run = if many && !swift {
                        self.row(0, '"')
                    } else {
                        quotes
                    };
                    self.skip(run + hashes);
                    self.value = Some(self.line);
                    return Ok(());
                }
                '\\' if swift && self.row(1, '#') >= hashes => {
                    self.skip(1 + hashes);
                    match self.peek(0) {
                        Some('(') => {
                            self.word(1, false, false);
                            self.code(Some(('(', ')')))?;
                        }
                        Some('\n') | None => {}
                        Some(_) => self.skip(1),
                    }
                }
                '\\' if !swift && !many => {
                    self.skip(1);
                    if self.peek(0).is_some_and(|c| c != '\n') {
                        self.skip(1);
                    }
                }
                '$' if !swift => {
                    let dollars = self.row(0, '$');
                    self.skip(dollars);
                    if dollars >= marks.max(1) {
                        match self.peek(0) {
                            Some('{') => {
                                self.word(1, false, false);
                                self.code(Some(('{', '}')))?;
                            }
                            // A lone "`" after a `$` is the string's own.
                            Some('`')
                                if self.peek(1 + self.run(1, |c| c != '`' && c != '\n'))
                                    == Some('`') =>
                            {
                                self.quoted_name()?;
                            }
                            _ => {}
                        }
                    }
                }
                _ => self.skip(1),
            }
        }
        Err(from)
    }

    /// Whether Swift's `#"""` is one line's string that opens with quotes:
    /// a `"#` further on its line.
    fn closes_on_its_line(&self, hashes: usize) -> bool {
        (1..)
            .take_while(|&ahead| self.peek(ahead).is_some_and(|c| c != '\n'))
            .any(|ahead| self.peek(ahead) == Some('"') && self.row(ahead + 1, '#') >= hashes)
    }

    /// Whether Swift's `/` opens a regex: no value before it on its line,
    /// no name of an operator's own, and a `/` that closes it on the line,
    /// no space inside either and no `)` it did not open.
    fn is_regex(&self) -> bool {
        let names_it = self
            .words
            .last()
            .is_some_and(|before| matches!(before.text.as_str(), "func" | "operator"));
        if names_it
            || self.value == Some(self.line)
            || self.starts("/= ")
            || self
                .peek(1)
                .is_none_or(|c| c.is_whitespace() || ",)".contains(c))
        {
            return false;
        }
        let (mut groups, mut classes, mut spaced) = (0_usize, 0_usize, false);
        let mut ahead = 1;
        while let Some(c) = self.peek(ahead) {
            match c {
                '\n' => return false,
                '\\' => ahead += 1,
                '/' => return !spaced,
                '[' => classes += 1,
                ']' => classes = classes.saturating_sub(1),
                '(' if classes == 0 => groups += 1,
                ')' if classes == 0 && groups == 0 => return false,
                ')' if classes == 0 => groups -= 1,
                _ => {}
            }
            spaced = c.is_whitespace();
            ahead += 1;
        }
        false
    }

    /// Swift's regex literal, its hashes before its `/`.
    fn regex(&mut self, hashes: usize) -> Result<(), usize> {
        let from = self.line;
        self.skip(hashes + 1);
        while let Some(c) = self.peek(0) {
            match c {
                '/' if self.row(1, '#') >= hashes => {
                    self.skip(1 + hashes);
                    self.value = Some(self.line);
                    return Ok(());
                }
                '\\' => self.skip(2),
                _ => self.skip(1),
            }
        }
        Err(from)
    }

    /// Kotlin's `'x'` or `'\u0041'`.
    fn character(&mut self) -> Result<(), usize> {
        let from = self.line;
        self.skip(1);
        while let Some(c) = self.peek(0) {
            match c {
                '\n' => return Err(from),
                '\'' => {
                    self.skip(1);
                    return Ok(());
                }
                '\\' => self.skip(2),
                _ => self.skip(1),
            }
        }
        Err(from)
    }

    /// A name between backticks, one word whatever it holds.
    fn quoted_name(&mut self) -> Result<(), usize> {
        let from = self.line;
        self.skip(1);
        self.word(self.run(0, |c| c != '`' && c != '\n'), true, false);
        if self.peek(0) != Some('`') {
            return Err(from);
        }
        self.skip(1);
        Ok(())
    }
}

fn in_name(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

#[cfg(test)]
mod tests {
    use std::{env, fs};

    use super::*;

    /// The lines a text's finds are on.
    fn lines(text: &str, language: Language, test: bool) -> Vec<usize> {
        finds(text, language, test)
            .into_iter()
            .map(|(line, _)| line)
            .collect()
    }

    fn swift(text: &str) -> Vec<usize> {
        lines(text, Language::Swift, false)
    }

    fn kotlin(text: &str) -> Vec<usize> {
        lines(text, Language::Kotlin, false)
    }

    /// One find in the app, none in a test, and no reason keeps it.
    fn in_the_app_alone(text: &str, language: Language) {
        assert_eq!(lines(text, language, false).len(), 1, "{text}");
        assert!(lines(text, language, true).is_empty(), "{text}");
        let kept = text.replace('\n', "\n// shortcut kept: why\n");
        let kept = format!("// shortcut kept: why\n{kept}");
        assert_eq!(lines(&kept, language, false).len(), 1, "{kept}");
    }

    #[test]
    fn what_is_forced_is_refused_in_the_app_alone() {
        for text in [
            "let a = b!",
            "let a = b!.c",
            "let a = b![0]",
            "let a = b()!",
            "let a = b[0]! + 1",
            "let a = b { 1 }!",
            "let a = \"b\"!",
            "let a = `b`!",
            "let a = b as! C",
            "let a = b as!C",
            "let a = try! b()",
            "let a = b! as? C",
            "let a = b[\"c\"]! as Any",
            "let a = b.map { $0! } as [C]",
            "let a = \"\\(b!)\"",
            "let a = c[keyPath: \\.b!]",
            "let a = b?.c!",
            "let a = b()!.c",
            "let a = b.wholeMatch(of: /(?!c)/)!",
            "func a(_ b: Int?, _ c: Int) -> Bool { b!=c }",
            "var a: B!",
            "var a: Array<B>!",
            "var a: Array<Array<B>>! = nil",
            "var a: [B]!",
            "var a: Int { var b: C! = nil; return b.d }",
            "@IBOutlet var a: B!",
            "func a() -> B! { nil }",
            "init!(a: B) {}",
            "func a(b: Int = c!) {}",
            "func a(b: Int = c(d: e!), f: G) {}",
            "func a(b: C<D, E> = C<D, E>(f: g!)) {}",
            "func a(b: String = \"\\(c, d: 1) \\(e!)\") {}",
            "let a = yield/b!/2",
            "a\n  /= b!/2",
            "var a: Array<B>!// c",
            "let a = B.init(c: d!)",
            "a(b: c!)",
            "@Test func a() { b! }",
            "let a = b.unsafelyUnwrapped",
        ] {
            in_the_app_alone(text, Language::Swift);
        }
        for text in ["val a = b!!", "val a = b !!", "val a = b!!.c"] {
            in_the_app_alone(text, Language::Kotlin);
        }
        for text in [
            "let a = !b",
            "let a = !(!b)",
            "let a = [!b, !c]",
            "a(!b, c: !d)",
            "let a = b.wholeMatch(of: #/\\/(?!\\/)[A-Za-z0-9\\/_.~%?=&+\\-]*/#) != nil",
            "let a = b.wholeMatch(of: /\\/(?!\\/)[a-z!]*/) !== nil",
            "let a = b != c && !d || e !== f",
            "let a = b ? !c : !d",
            "let a = b /* c */ != d",
            "let a = b>!c",
            "prefix func !(a: B) -> C {}",
            "let a = b as? C",
            "let a = try? b()",
            "func a(_ b: WKWebView, didFinish c: WKNavigation!) {}",
            "func a<B: C<D>>(_ b: E!) {}",
            "func a(b: (C!) -> Void, d: [E]!) {}",
            "init(a: B!) {}",
            "init?(a: Array<B>!) {}",
            "func a(b: C<D, E> = C<D, E>(), f: G!) {}",
            "#!/usr/bin/env swift\nlet a = b",
            "let a = \"b!\" + #\"c!\"# // d!",
        ] {
            assert!(swift(text).is_empty(), "{text}");
        }
        assert!(kotlin("val a = b != c && !d && e !is F && g !in h").is_empty());
    }

    #[test]
    fn a_silenced_check_and_an_unsafe_word_need_their_reason_in_tests_too() {
        for (text, language) in [
            ("final class A: @unchecked Sendable {}", Language::Swift),
            ("nonisolated(unsafe) var a = 1", Language::Swift),
            ("nonisolated (unsafe) var a = 1", Language::Swift),
            ("unowned(unsafe) let a: B", Language::Swift),
            ("let a = unsafeBitCast(b, to: C.self)", Language::Swift),
            ("let a = `unsafeBitCast`(b, to: C.self)", Language::Swift),
            ("@preconcurrency import B", Language::Swift),
            ("MainActor.assumeIsolated { a() }", Language::Swift),
            (
                "@diagnose(Deprecated, as: ignored) func a() {}",
                Language::Swift,
            ),
            ("@Suppress(\"UNCHECKED_CAST\")", Language::Kotlin),
            ("@file:Suppress(\"A\")", Language::Kotlin),
            ("@get:Suppress(\"A\")", Language::Kotlin),
            ("@file:[JvmName(\"A\") Suppress(\"B\")]", Language::Kotlin),
            ("@kotlin.Suppress(\"A\")", Language::Kotlin),
            ("@`Suppress`(\"A\")", Language::Kotlin),
            ("import kotlin.Suppress as Quiet", Language::Kotlin),
            ("typealias Quiet = Suppress", Language::Kotlin),
            ("import a.B; @Suppress(\"A\") class C", Language::Kotlin),
            ("@SuppressLint(\"A\")", Language::Kotlin),
            ("@SuppressWarnings(\"A\")", Language::Kotlin),
            ("//noinspection A", Language::Kotlin),
            ("/* noinspection A */", Language::Kotlin),
            ("val a = 1 // ktlint-disable", Language::Kotlin),
        ] {
            for test in [false, true] {
                assert_eq!(lines(text, language, test), [1], "{text}");
                let kept = format!("  // shortcut kept: why\n{text}");
                assert!(lines(&kept, language, test).is_empty(), "{kept}");
            }
        }
        for text in [
            "import android.annotation.SuppressLint",
            "@OptIn(A::class)",
            "@Deprecated(\"why\")",
            "val a = b as C",
            "class SuppressLintRule",
            "fun `a Suppress in a name`() {}",
        ] {
            assert!(kotlin(text).is_empty(), "{text}");
        }
        for text in ["unowned let a: B", "nonisolated var a: B", "let unsafe = 1"] {
            assert!(swift(text).is_empty(), "{text}");
        }
    }

    #[test]
    fn a_reason_keeps_one_word_on_the_line_right_under_it() {
        let word = "@Suppress(\"A\")";
        for (text, said) in [
            (format!("// shortcut kept: \n{word}"), vec![2]),
            (format!("// shortcut kept:\n{word}"), vec![2]),
            (format!("// shell kept: why\n{word}"), vec![2]),
            (format!("/* // shortcut kept: why */\n{word}"), vec![2]),
            (format!("val a = 1 // shortcut kept: why\n{word}"), vec![2]),
            (
                format!("val a = \"\"\"\n// shortcut kept: why\"\"\"; {word}"),
                vec![2],
            ),
            (format!("// shortcut kept: why\n\n{word}"), vec![3]),
            (format!("// shortcut kept: why\n{word}\n{word}"), vec![3]),
            (format!("{word} // shortcut kept: why"), vec![1]),
            // Two words on a line, two reasons.
            (format!("// shortcut kept: why\n{word} {word}"), vec![2]),
            (
                format!("// shortcut kept: a\n// shortcut kept: b\n{word} {word}"),
                vec![],
            ),
            (
                format!("// shortcut kept: why\r\n{word}\r\n{word}\r\n"),
                vec![3],
            ),
            // The mark some editors put first is no part of the line.
            (format!("\u{feff}// shortcut kept: why\n{word}"), vec![]),
            // A reason silences nothing by itself.
            (
                "// shortcut kept: why //noinspection A\nval a = 1".to_owned(),
                vec![1],
            ),
        ] {
            assert_eq!(kotlin(&text), said, "{text}");
        }
    }

    #[test]
    fn an_ignore_comment_is_refused_in_swift_everywhere() {
        for text in [
            "// swift-format-ignore\nlet a = b",
            "// swift-format-ignore-file: NeverForceUnwrap",
            "/// swift-format-ignore",
            "/* a\n swift-format-ignore */",
            "let a = \"\\(b /* swift-format-ignore */)\"",
        ] {
            assert_eq!(swift(text).len(), 1, "{text}");
            assert_eq!(lines(text, Language::Swift, true).len(), 1, "{text}");
            let kept = format!("// shortcut kept: why\n{text}");
            assert_eq!(swift(&kept).len(), 1, "{kept}");
        }
        assert!(swift("let a = \"// swift-format-ignore\"").is_empty());
    }

    /// Kotlin's words in a comment, a string or a character are no code; the
    /// code after them, and in a `${…}`, is.
    #[test]
    fn kotlins_strings_and_comments_are_passed_over() {
        for text in [
            "// b!! @Suppress",
            "/* b!! /* c!! */ d!! */",
            "val a = \"b!!\"",
            "val a = \"$b!!\"",
            "val a = \"$`b\"c`!!\"",
            "val a = \"`$`\"",
            "val a = \"\\\"b!!\"",
            "val a = \"\\${b!!}\"",
            "val a = \"\"\"b!! \" \"\" @Suppress\\\"\"\"",
            "val a = \"\"\"b!!\"\"\"\"",
            "val a = $$\"${b!!}\"",
            "val a = $$\"\"\"${b!!}\"\"\"",
        ] {
            assert!(kotlin(text).is_empty(), "{text}");
            let after = format!("{text}\nval z = y!!");
            let line = after.lines().count();
            assert_eq!(kotlin(&after), [line], "{after}");
        }
        for text in [
            "val a = \"${b!!}\"",
            "val a = \"${ if (c) { \"}\" } else { b!! } }\"",
            "val a = \"$${b!!}\"",
            "val a = \"\"\"${b!!}\"\"\"",
            "val a = $$\"$${b!!}\"",
            "val a = '\"'; val c = b!!",
            "val a = '\\''; val c = b!!",
            "val a = '\\\\'; val c = b!!",
            "val a = '\\u0022'; val c = b!!",
            "val a = \"\"; val c = b!!",
            "/* /* */ */ val c = b!!",
            "/**/ val c = b!!",
            "// a\rval c = b!!",
        ] {
            assert_eq!(kotlin(text).len(), 1, "{text}");
        }
    }

    #[test]
    fn swifts_strings_regexes_and_comments_are_passed_over() {
        for text in [
            "// unsafeBitCast",
            "/* a /* b */ unsafeBitCast */",
            "let a = \"unsafeBitCast\"",
            "let a = \"\\\"unsafeBitCast\"",
            "let a = #\"\"unsafeBitCast\\(unsafeBitCast)\"#",
            "let a = #\"\"\"#",
            "let a = #\"\"\"unsafeBitCast\"#",
            "let a = \"\"\"\n  \"unsafeBitCast\" \\\"\"\" unsafeBitCast\n  \"\"\"",
            "let a = #\"\"\"\n  \"\"\" unsafeBitCast\n  \"\"\"#",
            "let a = /\"unsafeBitCast\\/\"/",
            "let a = b.wholeMatch(of: /\\/c\\/([a-z]+\")/)",
            "let a = #/ \"unsafeBitCast/b \"/#",
            "let a = ##/ /# unsafeBitCast /##",
            "let a = !/b\"/.matches(c)",
            "let a = try? /b\"/.firstMatch(in: c)",
            "let a = b ? /c\"/ : /d/",
            "let a = b(/[)\"]/)",
            "let a = b(/[)\\]\"']/)",
            "let a = b(/\"\\ /)",
            "Regex {\n  \"a\"\n  /b\"/\n}",
        ] {
            assert!(swift(text).is_empty(), "{text}");
            let after = format!("{text}\nlet z = unsafeBitCast(y, to: X.self)");
            let line = after.lines().count();
            assert_eq!(swift(&after), [line], "{after}");
        }
        for text in [
            "let a = \"\\(unsafeBitCast(b, to: C.self))\"",
            "let a = \"\\(d(\")\") + unsafeBitCast(b, to: C.self))\"",
            "let a = #\"\\#(unsafeBitCast(b, to: C.self))\"#",
            "let a = \"\"\"\n  \\(unsafeBitCast(b, to: C.self))\n  \"\"\"",
            "let a = b / c + unsafeBitCast(d, to: C.self) / e",
            "let a = b/unsafeBitCast(d, to: C.self)/e",
            "let a = b.reduce(1, /) + unsafeBitCast(d, to: C.self)/e",
            "a /= unsafeBitCast(b, to: C.self)/2",
            "a.repeat /= unsafeBitCast(b, to: C.self)/2",
            "a(/, unsafeBitCast(b, to: C.self)/d)",
            "static func /(a: B, c: D) -> E { unsafeBitCast(a, to: E.self)/c }",
            "let a = b(/[)\"]/); let c = unsafeBitCast(d, to: E.self); let f = b(/[)\"]/)",
            "let a = !/\"/.b(c); let d = unsafeBitCast(e, to: F.self); let g = !/\"/.b(c)",
        ] {
            assert_eq!(swift(text).len(), 1, "{text}");
        }
        assert!(swift("Button(\"a\") { b /= 2; print(\"\\(b)/8\") }").is_empty());
    }

    /// What is opened and never closed is red, never a file read half way.
    #[test]
    fn a_file_not_read_to_its_end_is_red() {
        for text in ["a\nval b = \"c", "a\n/* b", "a\n\"${b", "a\n'b", "a\n`b"] {
            assert_eq!(kotlin(text), [2], "{text}");
        }
        for text in [
            "a\nlet b = \"c",
            "a\n/* b",
            "a\n\"\\(b",
            "a\n#/b",
            "a\n#\"b\"",
        ] {
            assert_eq!(swift(text), [2], "{text}");
        }
    }

    #[test]
    fn a_tests_folder_is_known_by_its_name() {
        for (file, language, said) in [
            ("apple/Tests/A.swift", Language::Swift, true),
            ("apple/AppTests/Help/A.swift", Language::Swift, true),
            ("apple/App/ATests.swift", Language::Swift, false),
            ("apple/Tests Data/A.swift", Language::Swift, false),
            ("app/src/test/java/A.kt", Language::Kotlin, true),
            ("src/androidTest/A.kt", Language::Kotlin, true),
            ("src/phone/app/src/test/java/A.kt", Language::Kotlin, true),
            ("app/src/main/java/org/test/A.kt", Language::Kotlin, false),
            (
                "app/src/main/java/org/src/test/A.kt",
                Language::Kotlin,
                false,
            ),
            ("app/src/main/java/AppTests/A.kt", Language::Kotlin, false),
            ("test/A.kt", Language::Kotlin, false),
        ] {
            assert_eq!(in_tests(file, language), said, "{file}");
        }
    }

    /// Each file on disk is read, Tauri's own left out; an ignore file above
    /// a Swift file, which git need not know, is red by itself.
    #[test]
    fn the_projects_files_are_read_and_an_ignore_file_refused() {
        let root = env::temp_dir().join(format!("shortcuts-{}", std::process::id()));
        let write = |file: &str, text: &str| {
            let path = root.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        };
        let found = |files: &[&str]| {
            let files: Vec<String> = files.iter().map(|file| (*file).to_owned()).collect();
            check(&root, &files)
        };
        let forced = ": `!`: forced; a missing value, a wrong type or an error crashes here, so take that case too";
        write("app/A.swift", "let a = 1\nlet b = c!\n");
        write("AppTests/A.swift", "let b = c!\n");
        write("gen/android/buildSrc/A.kt", "val a = b!!\n");
        write("B.kt", "val a = b\n");
        assert_eq!(
            found(&["app/A.swift", "AppTests/A.swift", "B.kt"]),
            Some(vec![format!("app/A.swift:2{forced}")])
        );
        assert_eq!(found(&["B.kt"]), Some(Vec::new()));
        assert_eq!(
            found(&["gone.swift", "a.rs", "gen/android/buildSrc/A.kt"]),
            None
        );

        write(".swift-format-ignore", "*\n");
        assert_eq!(
            found(&["AppTests/A.swift"]),
            Some(vec![
                ".swift-format-ignore: it hides files from swift format; delete it".to_owned()
            ])
        );
        assert_eq!(found(&["B.kt"]), Some(Vec::new()));
        fs::remove_dir_all(&root).unwrap();
    }
}

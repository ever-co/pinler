// SPDX-License-Identifier: Apache-2.0
//! Settings written in a file, one `NAME=value` a line: the `.env` of an installation.
//!
//! A value in quotes is taken as it stands and may go over several lines, one without quotes ends at a ` #`.
//!
//! Compose reads the same file, and the values the setup writes mean the same to both. They differ where a value holds a
//! `$`: here it is a letter like any other, and Compose puts a variable in its place, unless the value stands in single
//! quotes. [`EnvFile::changed_by_compose`] names such values, so nobody finds out by a password that does not open.

use std::collections::{BTreeMap, BTreeSet};

use crate::env::Source;
use crate::secret::Secret;

/// What a file sets. Printing it shows the names only.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EnvFile {
    values: BTreeMap<String, Secret>,
    changed_by_compose: BTreeSet<String>,
}

/// A line that cannot be read. The line itself is not shown, it may hold a secret.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("line {0} is no NAME=value")]
pub struct WrongLine(
    /// Its number, from 1.
    pub usize,
);

impl EnvFile {
    /// Reads the text of a file. Of a name that stands there twice the last value counts.
    pub fn parse(text: &str) -> Result<Self, WrongLine> {
        let mut file = Self::default();
        let mut rest = text.strip_prefix('\u{feff}').unwrap_or(text);
        let mut line = 1;
        while !rest.is_empty() {
            let (setting, after) = first_setting(rest).ok_or(WrongLine(line))?;
            if let Some(Setting { name, value, quote }) = setting {
                if quote != Some('\'') && value.contains('$') {
                    file.changed_by_compose.insert(name.to_owned());
                } else {
                    file.changed_by_compose.remove(name);
                }
                file.values.insert(name.to_owned(), Secret::new(value));
            }
            let read = rest.len() - after.len();
            line += rest[..read].matches('\n').count();
            rest = after;
        }
        Ok(file)
    }

    /// The names it sets, in the order of the alphabet.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.values.keys().map(String::as_str)
    }

    /// The names whose value is another one where Compose reads the file.
    pub fn changed_by_compose(&self) -> impl Iterator<Item = &str> {
        self.changed_by_compose.iter().map(String::as_str)
    }
}

impl Source for EnvFile {
    fn get(&self, name: &str) -> Option<String> {
        self.values.get(name).map(|value| value.reveal().to_owned())
    }
}

/// A name, its value, and the quotes the value stands in.
struct Setting<'a> {
    name: &'a str,
    value: String,
    quote: Option<char>,
}

/// A setting, or nothing for a line without one, and what comes behind.
type Read<'a> = (Option<Setting<'a>>, &'a str);

fn first_setting(text: &str) -> Option<Read<'_>> {
    let (line, after) = text.split_once('\n').unwrap_or((text, ""));
    let said = line.trim();
    if said.is_empty() || said.starts_with('#') {
        return Some((None, after));
    }
    let (name, value) = line.split_once('=')?;
    let name = name.trim();
    let name = name.strip_prefix("export ").unwrap_or(name).trim_start();
    if !is_name(name) {
        return None;
    }
    let value = value.trim();
    let quote = value.chars().next().filter(|one| "\"'`".contains(*one));
    let Some(quote) = quote else {
        let value = without_comment(value).to_owned();
        let quote = None;
        return Some((Some(Setting { name, value, quote }), after));
    };
    let (_, quoted) = text.split_once(quote)?;
    let (value, behind) = quoted.split_once(quote)?;
    let (tail, after) = behind.split_once('\n').unwrap_or((behind, ""));
    let tail = tail.trim();
    if !tail.is_empty() && !tail.starts_with('#') {
        return None;
    }
    let value = if quote == '"' {
        value.replace("\\n", "\n")
    } else {
        value.to_owned()
    };
    let quote = Some(quote);
    Some((Some(Setting { name, value, quote }), after))
}

fn is_name(text: &str) -> bool {
    let starts_well = text.starts_with(|one: char| one.is_ascii_alphabetic() || one == '_');
    starts_well
        && text
            .chars()
            .all(|one| one.is_ascii_alphanumeric() || one == '_')
}

/// A `#` belongs to the value unless a space stands before it.
fn without_comment(value: &str) -> &str {
    let comment = value.find(" #").or_else(|| value.find("\t#"));
    let end = if value.starts_with('#') {
        0
    } else {
        comment.unwrap_or(value.len())
    };
    value[..end].trim_end()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> EnvFile {
        EnvFile::parse(text).expect("a readable file")
    }

    #[test]
    fn a_file_of_the_setup_is_read() {
        let file = read(concat!(
            "PINLER_API_KEYS='{\"local\":\"made-up\"}'\n",
            "PINLER_WEB_SESSION_SECRET=a-b_c\n",
            "PINLER_PUBLIC_URL=http://localhost:4311\n",
        ));
        assert_eq!(
            file.get("PINLER_API_KEYS").as_deref(),
            Some("{\"local\":\"made-up\"}")
        );
        assert_eq!(
            file.get("PINLER_WEB_SESSION_SECRET").as_deref(),
            Some("a-b_c")
        );
        assert_eq!(
            file.get("PINLER_PUBLIC_URL").as_deref(),
            Some("http://localhost:4311")
        );
        assert_eq!(file.get("PINLER_OTHER"), None);
    }

    #[test]
    fn a_value_that_compose_reads_in_another_way_is_named() {
        let file = read("A=x$y\nB=\"x$y\"\nC='x$y'\nD=plain\nE=x$y\nE='x$y'\n");
        assert_eq!(file.changed_by_compose().collect::<Vec<_>>(), ["A", "B"]);
        assert_eq!(file.get("A").as_deref(), Some("x$y"));
    }

    #[test]
    fn every_way_to_write_a_value() {
        for (line, value) in [
            ("A=x", "x"),
            ("  export A = x  ", "x"),
            ("A=", ""),
            ("A=x # why", "x"),
            ("A=# nothing", ""),
            ("A=x#y", "x#y"),
            ("A=a b=c", "a b=c"),
            ("A={\"k\":1}", "{\"k\":1}"),
            ("A=\"x # y\" # why", "x # y"),
            ("A='x\\ny'", "x\\ny"),
            ("A=\"x\\ny\"", "x\ny"),
            ("A=`it's`", "it's"),
            ("A=$HOME", "$HOME"),
            ("A=first\nA=last", "last"),
            ("\u{feff}A=x\r\n", "x"),
        ] {
            assert_eq!(read(line).get("A").as_deref(), Some(value), "{line}");
        }
    }

    #[test]
    fn a_value_in_quotes_goes_over_lines_and_the_next_setting_is_found() {
        let file = read("# a list\n\nA='{\n  \"k\": 1\n}'\nB=2");
        assert_eq!(file.get("A").as_deref(), Some("{\n  \"k\": 1\n}"));
        assert_eq!(file.names().collect::<Vec<_>>(), ["A", "B"]);
    }

    #[test]
    fn a_wrong_line_is_numbered_and_not_shown() {
        for (text, line) in [
            ("secret", 1),
            ("A=1\n\nmade-up secret\n", 3),
            ("A='1\n2'\n=3", 3),
            ("A='never ends", 1),
            ("A=\"x\" y", 1),
            ("1A=x", 1),
        ] {
            let wrong = EnvFile::parse(text).expect_err(text);
            assert_eq!(wrong, WrongLine(line), "{text}");
            assert!(!wrong.to_string().contains("secret"));
        }
    }

    #[test]
    fn no_value_is_printed() {
        let printed = format!("{:?}", read("PINLER_AUTH_SECRET=made-up"));
        assert!(!printed.contains("made-up"), "{printed}");
    }
}

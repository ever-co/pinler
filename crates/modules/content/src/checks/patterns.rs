// SPDX-License-Identifier: Apache-2.0
//! The patterns of the checks. Letters and digits are the plain ones, and case makes no difference where the old checks
//! made none.

use std::sync::LazyLock;

use regex::Regex;

/// A pattern of this module, read once. Its tests show that every one of them can be read.
pub(super) struct Pattern(LazyLock<Option<Regex>>);

macro_rules! patterns {
    ($($(#[$about:meta])* $name:ident = $text:expr;)+) => {
        $($(#[$about])* pub(super) static $name: Pattern = Pattern(LazyLock::new(|| Regex::new($text).ok()));)+
        #[cfg(test)]
        static EVERY: &[(&str, &Pattern)] = &[$((stringify!($name), &$name)),+];
    };
}

patterns! {
    /// `[text](target "title")`, the target in the first group.
    MARKDOWN_LINK = r#"\[[^\]]*\]\(\s*<?([^)\s>]+)>?(?:\s+["'][^"']*["'])?\s*\)"#;
    /// `<scheme:target>`, the address in the first group.
    AUTOMATIC_LINK = r"(?i)<([a-z][a-z0-9+.-]*:[^>\s]+)>";
    UNSAFE_TAG = r"(?i)<\s*(?:script|iframe|object|embed|style|form)(?-u:\b)";
    INLINE_HANDLER = r"(?i)<[^>]+\son[a-z]+\s*=";
    /// A share, an amount of money or a large number.
    FIGURE = r"(?i)[0-9]+(?:[.,][0-9]+)?\s?%|[$€£¥]\s?[0-9]|(?-u:\b)[0-9]+(?:[.,][0-9]+)?\s?(?:percent|million|billion)(?-u:\b)";
    BETWEEN_PARAGRAPHS = r"\n\s*\n";
    TOP_HEADING = r"(?mR)^#\s";
    SECTION_HEADING = r"(?mR)^##\s";
    SCHEME = r"(?i)^([a-z][a-z0-9+.-]*):";
    BARE_ADDRESS = r"^https?://\S+$";

    WHOLE_PAGE = r"(?i)<!doctype(?-u:\b)|<\s*(?:html|head|body)(?-u:\b)";
    OUTSIDE_SOURCE = r#"(?i)(?-u:\b)src\s*=\s*["']?\s*(?:https?:)?//"#;
    LINKED_FILE = r"(?i)<\s*link(?-u:\b)";
    IMPORTED_STYLE = r"(?i)@import(?-u:\b)";
    OUTSIDE_URL = r#"(?i)url\(\s*["']?\s*(?:https?:)?//"#;
    NETWORK_CALL = r"(?-u:\b)(?:fetch|XMLHttpRequest|WebSocket|EventSource|sendBeacon|(?:webkit)?RTCPeerConnection)(?-u:\b)|(?-u:\b)import\s*\(";
    STORAGE = r"(?-u:\b)(?:localStorage|sessionStorage|indexedDB)(?-u:\b)|document\.cookie";
    /// The address of the frame, however it is written, and an `open` that can name the frame itself.
    SCRIPTED_NAVIGATION = r#"(?-u:\b)location\s*(?:\??\.\s*(?:href|assign|replace)(?-u:\b)|(?:\?\.\s*)?\[|=(?:[^=]|$))|\.href\s*=(?:[^=]|$)|setAttribute\s*\(\s*["']href["']|(?-u:\b)(?:window|self|globalThis|frames|parent|top)\s*\??\.\s*open\s*\(|(?:^|[^.\w$])open\s*\(\s*["'`]"#;
    REFRESH_TAG = r#"(?i)(?-u:\b)http-equiv\s*=\s*["']?\s*refresh(?-u:\b)"#;
    OUTSIDE_LINK = r#"(?i)<\s*a(?-u:\b)[^>]*(?-u:\b)href\s*=\s*["']?\s*(?:https?:)?//"#;
    FORM = r"(?i)<\s*form(?-u:\b)";
    DIALOG = r"(?-u:\b)(?:alert|confirm|prompt)\s*\(";
}

impl Pattern {
    pub(super) fn is_in(&self, text: &str) -> bool {
        let pattern = self.0.as_ref();
        pattern.is_some_and(|pattern| pattern.is_match(text))
    }

    /// The first text it matches.
    pub(super) fn first<'a>(&self, text: &'a str) -> Option<&'a str> {
        let found = self.0.as_ref()?.find(text)?;
        Some(found.as_str())
    }

    /// The first group of every match.
    pub(super) fn groups<'a>(&self, text: &'a str) -> Vec<&'a str> {
        let matches = self
            .0
            .iter()
            .flat_map(|pattern| pattern.captures_iter(text));
        let groups = matches.filter_map(|found| found.get(1));
        groups.map(|group| group.as_str()).collect()
    }

    pub(super) fn split<'a>(&self, text: &'a str) -> Vec<&'a str> {
        let parts = self.0.as_ref().map(|pattern| pattern.split(text).collect());
        parts.unwrap_or_else(|| vec![text])
    }

    /// The text with each match written again.
    pub(super) fn rewrite(&self, text: &str, write: impl Fn(&str) -> String) -> String {
        let rewritten = self.0.as_ref().map(|pattern| {
            let write = |found: &regex::Captures<'_>| write(&found[0]);
            pattern.replace_all(text, write).into_owned()
        });
        rewritten.unwrap_or_else(|| text.to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_pattern_can_be_read() {
        for (name, pattern) in EVERY {
            assert!(pattern.0.is_some(), "{name}");
        }
    }
}

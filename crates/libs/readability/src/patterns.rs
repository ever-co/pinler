// SPDX-License-Identifier: Apache-2.0
//! The patterns of the steps. They are written for the same signs the old tool took for a space or a letter: `\s` there
//! holds the byte order mark and not U+0085, and letters without a class are those of ASCII.

use std::sync::LazyLock;

use regex::Regex;

pub(crate) type Pattern = LazyLock<Regex>;

const SPACE: &str = r"[[\s--\x{85}]\x{feff}]";
const NO_SPACE: &str = r"[^[\s--\x{85}]\x{feff}]";

#[expect(clippy::expect_used, reason = "patterns written in the code")]
fn pattern(written: &str) -> Regex {
    let parts: Vec<String> = written
        .split(r"\S")
        .map(|part| part.replace(r"\s", SPACE))
        .collect();
    Regex::new(&parts.join(NO_SPACE)).expect("a pattern")
}

macro_rules! patterns {
    ($($name:ident = $written:expr;)*) => {
        $(pub(crate) static $name: Pattern = LazyLock::new(|| pattern($written));)*
    };
}

patterns! {
    FENCED = r"(?s)```.*?```";
    FENCED_WITH_TILDES = r"(?s)~~~.*?~~~";
    RAW_TEXT_OPENING = r"<(?i-u:(?<script>script)|style)(?-u:\b)";
    SCRIPT_CLOSING = r"</(?i-u:script)\s*>";
    STYLE_CLOSING = r"</(?i-u:style)\s*>";
    LINE_BREAK = r"<(?i-u:br)\s*/?>";
    BLOCK_TAG = r"</?(?i-u:p|div|section|article|header|footer|aside|nav|main|li|ul|ol|h[1-6]|blockquote|pre|table|thead|tbody|tr|td|th|dl|dt|dd|figure|figcaption|hr)(?-u:\b)[^<>]*>";
    TAG = r"</?[a-zA-Z][^<>]*>";
    ENTITY = r"&(#[xX][0-9a-fA-F]+|#[0-9]+|[a-zA-Z]+);";
    IMAGE = r"!\[[^\]\[]*\]\((?:[^()]|\([^()]*\))*\)";
    LINK = r"\[([^\]\[]+)\]\((?:[^()]|\([^()]*\))*\)";
    REFERENCE = r"\[([^\]\[]+)\]\[[^\]\[]*\]";
    DEFINITION = r"^[ \t]*\[[^\]\n]+\]:\s*\S+[^\n\r\x{2028}\x{2029}]*";
    WEB_ADDRESS = r"(?-u:\b)(?i-u:https?://|www\.)\S+";
    QUOTE_MARKER = r"^\s*(?:>\s?)+";
    TABLE_DIVIDER = r"^\s*(?:\|\s*)?:?-{3,}:?\s*(?:\|\s*:?-{3,}:?\s*)*(?:\|\s*)?$";
    HEADING_MARKER = r"^\s{0,3}#{1,6}\s+";
    HEADING_END = r"\s#+\s*$";
    LIST_MARKER = r"^\s*(?:[-*+]|[0-9]+[.)])\s+";
    WORD = r"(?:\p{L}\.){2,}|[\p{L}\p{N}]+(?:['’-][\p{L}\p{N}]+|[.,]\p{N}[\p{L}\p{N}]*)*";
    SENTENCE_END = r#"[.!?]+["'”’)\]]*"#;
    INITIALS = r"^(?:\p{L}\.)*\p{L}$";
    PASSIVE = r"(?-u:\b)(?i-u:was|were|is|are|been|being|be)\s+([a-zA-Z]+(?i-u:ed))(?-u:\b)";
}

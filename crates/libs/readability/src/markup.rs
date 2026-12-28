// SPDX-License-Identifier: Apache-2.0
//! Takes the markup out of a text: code, scripts, comments, tags, entities, links and addresses.

use std::borrow::Cow;
use std::fmt::Write;

use ever_pinler_text_rules::characters::is_space;
use regex::Captures;

use crate::patterns::{
    BLOCK_TAG, DEFINITION, ENTITY, FENCED, FENCED_WITH_TILDES, IMAGE, LINE_BREAK, LINK, Pattern,
    RAW_TEXT_OPENING, REFERENCE, SCRIPT_CLOSING, STYLE_CLOSING, TAG, WEB_ADDRESS,
};

const PARAGRAPH: &str = "\n\n";
/// Half of a character of two units has no place in a text of Rust. An entity can write one, so it stands as one of
/// the 2,048 last private signs until the text is shown. Like the half itself, such a sign is no letter and no space.
const HALVES: u32 = 0x0010_f800;
const FIRST_HALF: u32 = 0xd800;

/// The text alone, with line feeds as its line ends.
pub(crate) fn without_markup(text: &str) -> String {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let text = replace(&FENCED, text, PARAGRAPH);
    let text = replace(&FENCED_WITH_TILDES, text, PARAGRAPH);
    let text = without_comments(&without_raw_text(&text));
    let text = replace(&LINE_BREAK, text, "\n");
    let text = replace(&BLOCK_TAG, text, PARAGRAPH);
    let text = replace(&TAG, text, "");
    let text = ENTITY
        .replace_all(&text, |entity: &Captures<'_>| decoded(entity))
        .into_owned();
    let text = replace(&IMAGE, with_whole_characters(text), " ");
    let text = replace(&LINK, text, "$1");
    let text = replace(&REFERENCE, text, "$1");
    let text = replace(&WEB_ADDRESS, without_definitions(&text), " ");
    without_emails(&text)
}

fn replace(pattern: &Pattern, text: String, with: &str) -> String {
    match pattern.replace_all(&text, with) {
        Cow::Borrowed(_) => text,
        Cow::Owned(replaced) => replaced,
    }
}

/// Scripts and styles go with their content. One that is never closed stays as it is, and so does every later one of the
/// same name, since no closing tag follows it either.
fn without_raw_text(text: &str) -> String {
    let mut kept = String::with_capacity(text.len());
    let mut position = 0;
    let mut has_script_end = true;
    let mut has_style_end = true;
    for opening in RAW_TEXT_OPENING.captures_iter(text) {
        let is_script = opening.name("script").is_some();
        let opening = opening.get_match();
        let (closing, has_end) = if is_script {
            (&SCRIPT_CLOSING, &mut has_script_end)
        } else {
            (&STYLE_CLOSING, &mut has_style_end)
        };
        if opening.start() < position || !*has_end {
            continue;
        }
        let Some(end) = closing.find_at(text, opening.end()) else {
            *has_end = false;
            continue;
        };
        kept.push_str(&text[position..opening.start()]);
        kept.push_str(PARAGRAPH);
        position = end.end();
    }
    kept.push_str(&text[position..]);
    kept
}

fn without_comments(text: &str) -> String {
    let mut kept = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, comment)) = rest.split_once("<!--") {
        let Some((_, after)) = comment.split_once("-->") else {
            break;
        };
        kept.push_str(before);
        kept.push(' ');
        rest = after;
    }
    kept.push_str(rest);
    kept
}

fn decoded(entity: &Captures<'_>) -> String {
    let name = entity[1].to_ascii_lowercase();
    let code = match name.strip_prefix('#') {
        Some(number) => number.strip_prefix('x').map_or_else(
            || number.parse().ok(),
            |hexadecimal| u32::from_str_radix(hexadecimal, 16).ok(),
        ),
        None => named(&name),
    };
    let sign = code.filter(|code| *code > 0).and_then(sign_of);
    sign.map_or_else(|| entity[0].to_owned(), String::from)
}

fn named(name: &str) -> Option<u32> {
    let sign = match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => ' ',
        _ => return None,
    };
    Some(u32::from(sign))
}

fn sign_of(code: u32) -> Option<char> {
    let is_half = (FIRST_HALF..0xe000).contains(&code);
    let code = if is_half {
        code - FIRST_HALF + HALVES
    } else {
        code
    };
    char::from_u32(code)
}

/// The half of a character a private sign stands for.
fn half_of(sign: char) -> Option<u16> {
    let place = u32::from(sign).checked_sub(HALVES)?;
    u16::try_from(FIRST_HALF + place).ok()
}

/// Two halves that came together are the character they make.
fn with_whole_characters(text: String) -> String {
    if !text.contains(|sign| half_of(sign).is_some()) {
        return text;
    }
    let mut units = Vec::with_capacity(text.len());
    let mut buffer = [0; 2];
    for sign in text.chars() {
        match half_of(sign) {
            Some(half) => units.push(half),
            None => units.extend_from_slice(sign.encode_utf16(&mut buffer)),
        }
    }
    let signs = char::decode_utf16(units);
    let whole = |sign: Result<char, std::char::DecodeUtf16Error>| {
        let half = |error: std::char::DecodeUtf16Error| sign_of(error.unpaired_surrogate().into());
        sign.map_or_else(half, Some)
    };
    signs.filter_map(whole).collect()
}

/// A text to show. A half that stayed alone is written as JSON writes it.
pub(crate) fn shown(text: &str) -> String {
    let mut shown = String::with_capacity(text.len());
    for sign in text.chars() {
        match half_of(sign) {
            Some(half) => {
                let _ = write!(shown, "\\u{half:x}");
            }
            None => shown.push(sign),
        }
    }
    shown
}

/// Drops the lines that only say where a link leads, such as `[1]: https://example.com`.
fn without_definitions(text: &str) -> String {
    let ends_line = |sign| matches!(sign, '\n' | '\r' | '\u{2028}' | '\u{2029}');
    let mut kept = String::with_capacity(text.len());
    let mut position = 0;
    let mut line = 0;
    loop {
        let mut search_from = line;
        if let Some(definition) = DEFINITION.find(&text[line..]) {
            kept.push_str(&text[position..line]);
            position = line + definition.end();
            search_from = position;
        }
        let Some(end) = text[search_from..].find(ends_line) else {
            break;
        };
        let end = search_from + end;
        line = end + text[end..].chars().next().map_or(1, char::len_utf8);
    }
    kept.push_str(&text[position..]);
    kept
}

fn without_emails(text: &str) -> String {
    let mut kept = String::with_capacity(text.len());
    let mut rest = text;
    while !rest.is_empty() {
        let token_end = rest.find(is_space).unwrap_or(rest.len());
        let (token, after) = rest.split_at(token_end);
        kept.push_str(if is_email(token) { " " } else { token });
        let space_end = after.find(|sign| !is_space(sign)).unwrap_or(after.len());
        kept.push_str(&after[..space_end]);
        rest = &after[space_end..];
    }
    kept
}

/// Like `name@example.com`: an @ after the first sign, then a point with signs on both sides.
fn is_email(token: &str) -> bool {
    let mut after_first = token.chars();
    after_first.next();
    let Some((_, domain)) = after_first.as_str().split_once('@') else {
        return false;
    };
    let mut after_first = domain.chars();
    after_first.next();
    let point = after_first.as_str().split_once('.');
    point.is_some_and(|(_, ending)| !ending.is_empty())
}

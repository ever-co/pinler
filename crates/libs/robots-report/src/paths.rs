// SPDX-License-Identifier: Apache-2.0
//! Paths and patterns in the one form in which they are compared.

use std::fmt::Write;

use ever_pinler_text_rules::characters::{is_space, trim};

/// The path and query a crawler requests: `https://example.com/cart?x#top` and `example.com/cart?x` both test
/// `/cart?x`. A first part counts as a host only when it has a dot and a path or a query follows.
pub(crate) fn requested(address: &str) -> String {
    let address = trim(address);
    let address = address.split('#').next().unwrap_or_default();
    let path = without_origin(address);
    if path.starts_with('/') {
        return path.to_owned();
    }
    format!("/{path}")
}

/// Whether this is the robots file itself, which every crawler may read.
pub(crate) fn is_robots_file(path: &str) -> bool {
    path.split('?').next() == Some("/robots.txt")
}

fn without_origin(address: &str) -> &str {
    let after_scheme = address
        .split_once(':')
        .filter(|(scheme, _)| is_scheme(scheme));
    let after_scheme = after_scheme
        .map(|(_, rest)| rest)
        .filter(|rest| rest.starts_with("//"));
    if let Some(rest) = after_scheme
        .or(Some(address))
        .and_then(|rest| rest.strip_prefix("//"))
    {
        let host_end = rest.find(['/', '?']).unwrap_or(rest.len());
        return &rest[host_end..];
    }
    let is_host_sign = |sign: char| sign.is_ascii_alphanumeric() || matches!(sign, '-' | '.');
    let host_end = address
        .find(|sign| !is_host_sign(sign))
        .unwrap_or(address.len());
    let (host, after_host) = address.split_at(host_end);
    let rest = without_port(after_host);
    if is_host(host) && rest.starts_with(['/', '?']) {
        return rest;
    }
    address
}

fn is_scheme(text: &str) -> bool {
    text.starts_with(|first: char| first.is_ascii_alphabetic())
        && text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"+.-".contains(&byte))
}

fn is_host(text: &str) -> bool {
    let Some((names, last)) = text.rsplit_once('.') else {
        return false;
    };
    let ends_in_letters = last.len() >= 2 && last.bytes().all(|byte| byte.is_ascii_alphabetic());
    ends_in_letters && names.split('.').all(|name| !name.is_empty())
}

fn without_port(text: &str) -> &str {
    let Some(port) = text.strip_prefix(':') else {
        return text;
    };
    let rest = port.trim_start_matches(|sign: char| sign.is_ascii_digit());
    if rest.len() == port.len() { text } else { rest }
}

/// Both sides are compared in this form: signs an address never carries as they are (spaces, quotes, letters outside
/// ASCII) as percent codes, codes of plain letters and digits decoded, and the remaining codes in capitals.
pub(crate) fn comparable(text: &str) -> String {
    let mut encoded = String::with_capacity(text.len());
    let mut buffer = [0; 4];
    for sign in text.chars() {
        if !is_raw(sign) {
            encoded.push(sign);
            continue;
        }
        for byte in sign.encode_utf8(&mut buffer).bytes() {
            push_code(&mut encoded, byte);
        }
    }
    in_one_case(&encoded)
}

fn is_raw(sign: char) -> bool {
    is_space(sign) || sign >= '\u{7f}' || "\"<>\\^`{|}".contains(sign)
}

fn push_code(text: &mut String, byte: u8) {
    let _ = write!(text, "%{byte:02X}");
}

fn in_one_case(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('%') {
        result.push_str(&rest[..start]);
        rest = &rest[start..];
        let Some(byte) = coded_byte(rest) else {
            result.push('%');
            rest = &rest[1..];
            continue;
        };
        let is_plain = byte.is_ascii_alphanumeric() || b"-._~".contains(&byte);
        if is_plain {
            result.push(char::from(byte));
        } else {
            push_code(&mut result, byte);
        }
        rest = &rest[3..];
    }
    result.push_str(rest);
    result
}

/// The byte of a percent code at the start of a text.
fn coded_byte(text: &str) -> Option<u8> {
    let digits = text.get(1..3)?;
    let are_digits = digits.bytes().all(|byte| byte.is_ascii_hexdigit());
    are_digits.then(|| u8::from_str_radix(digits, 16).ok())?
}

/// A pattern of a rule, ready to be compared.
#[derive(Debug)]
pub(crate) struct Pattern {
    /// How long the pattern is in the form it is compared in: the longest one decides.
    pub(crate) length: usize,
    reaches_end: bool,
    /// The text before the first star.
    first: String,
    /// The texts between two stars. A star right after a star adds nothing.
    middle: Vec<String>,
    /// The text after the last star. None: there is no star.
    last: Option<String>,
}

impl Pattern {
    pub(crate) fn of(written: &str) -> Self {
        let pattern = comparable(written);
        let body = pattern.strip_suffix('$');
        let mut parts = body.unwrap_or(&pattern).split('*');
        let first = parts.next().unwrap_or_default().to_owned();
        let last = parts.next_back().map(str::to_owned);
        let middle = parts.filter(|part| !part.is_empty());
        Self {
            length: pattern.len(),
            reaches_end: body.is_some(),
            first,
            middle: middle.map(str::to_owned).collect(),
            last,
        }
    }

    /// `*` stands for any text and a final `$` for the end. The parts between the stars are found from left to right,
    /// each at its first place, so one pass over the path decides.
    pub(crate) fn fits(&self, path: &str) -> bool {
        let Some(mut rest) = path.strip_prefix(self.first.as_str()) else {
            return false;
        };
        let Some(last) = &self.last else {
            return !self.reaches_end || rest.is_empty();
        };
        for part in &self.middle {
            let Some(found) = rest.find(part.as_str()) else {
                return false;
            };
            rest = &rest[found + part.len()..];
        }
        if self.reaches_end {
            return rest.ends_with(last.as_str());
        }
        rest.contains(last.as_str())
    }
}

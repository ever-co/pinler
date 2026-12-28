// SPDX-License-Identifier: Apache-2.0
//! What counts as an address.
//!
//! The checks of a request follow the rules of the `isEmail`, `isURL` and `isFQDN` functions of validator.js 13.15 (MIT,
//! see `CREDITS.md`), which the product used before: whoever could save an address must still be able to. They are wider
//! than what a page is searched for, see [`page_email`].

use std::net::{Ipv4Addr, Ipv6Addr};

use crate::characters::{is_space, trim};
use crate::length::utf16_units;

const EMAIL_LENGTH: usize = 254;
const MAILBOX_LENGTH: usize = 64;
const DOMAIN_LENGTH: usize = 254;
const WEB_ADDRESS_LENGTH: usize = 2084;
const LABEL_LENGTH: usize = 63;

/// Whether a request may give this text as an e-mail address.
pub fn is_email(text: &str) -> bool {
    let Some((mailbox, domain)) = text.rsplit_once('@') else {
        return false;
    };
    let too_long = utf16_units(text) > EMAIL_LENGTH
        || mailbox.len() > MAILBOX_LENGTH
        || domain.len() > DOMAIN_LENGTH;
    !too_long && is_domain_name(domain) && is_mailbox(mailbox)
}

fn is_mailbox(mailbox: &str) -> bool {
    if let Some(quoted) = mailbox.strip_prefix('"').filter(|_| mailbox.ends_with('"')) {
        return is_quoted_mailbox(quoted.strip_suffix('"').unwrap_or_default());
    }
    mailbox
        .split('.')
        .all(|part| !part.is_empty() && part.chars().all(is_mailbox_character))
}

fn is_mailbox_character(character: char) -> bool {
    let beyond_ascii = character != '\u{a0}' && is_allowed_beyond_ascii(character);
    character.is_ascii_alphanumeric() || "!#$%&'*+-/=?^_`{|}~".contains(character) || beyond_ascii
}

/// Letters and signs of the basic plane from U+00A0 on, without the private ones. An emoji stands outside that plane.
fn is_allowed_beyond_ascii(character: char) -> bool {
    matches!(character, '\u{a0}'..='\u{d7ff}' | '\u{f900}'..='\u{fdcf}' | '\u{fdf0}'..='\u{ffef}')
}

/// Between quotes nearly everything is allowed, a quote or a backslash only behind a backslash.
fn is_quoted_mailbox(quoted: &str) -> bool {
    let mut characters = quoted.chars();
    while let Some(character) = characters.next() {
        let allowed = match character {
            '\\' => characters.next().is_some_and(is_allowed_behind_backslash),
            '"' => false,
            '\u{1}'..='\u{7f}' => true,
            _ => is_allowed_beyond_ascii(character),
        };
        if !allowed {
            return false;
        }
    }
    true
}

fn is_allowed_behind_backslash(character: char) -> bool {
    let ascii = matches!(character, '\u{1}'..='\u{9}' | '\u{b}'..='\u{7f}');
    ascii || is_allowed_beyond_ascii(character)
}

/// Whether a request may give this text as the domain of a site: at least two parts, the last one without digits.
pub fn is_domain_name(text: &str) -> bool {
    let Some((_, top)) = text.rsplit_once('.') else {
        return false;
    };
    is_top_level(top) && text.split('.').all(is_label)
}

fn is_top_level(top: &str) -> bool {
    let lower = top.to_ascii_lowercase();
    let encoded = lower.strip_prefix("xn").is_some_and(|rest| {
        let plain = |character| matches!(character, 'a'..='z' | '0'..='9' | '-');
        rest.len() >= 2 && rest.chars().all(plain)
    });
    let letters = top.chars().all(is_top_level_character) && top.chars().count() >= 2;
    encoded || letters
}

fn is_top_level_character(character: char) -> bool {
    let sign = matches!(character, '\u{a0}' | '©');
    let beyond_ascii = !sign && !is_space(character) && is_allowed_beyond_ascii(character);
    character.is_ascii_alphabetic() || beyond_ascii
}

fn is_label(label: &str) -> bool {
    let hyphen_outside = label.starts_with('-') || label.ends_with('-');
    let sized = !label.is_empty() && utf16_units(label) <= LABEL_LENGTH;
    sized && !hyphen_outside && label.chars().all(is_label_character)
}

fn is_label_character(character: char) -> bool {
    let full_width = matches!(character, '\u{ff01}'..='\u{ff5e}');
    let beyond_ascii = character >= '\u{a1}' && !full_width;
    character.is_ascii_alphanumeric() || character == '-' || beyond_ascii
}

/// Whether a request may give this text as a web address with one of these protocols, named in lower case.
pub fn is_web_address(text: &str, protocols: &[&str]) -> bool {
    let has_gap = text.contains(|character| matches!(character, '<' | '>') || is_space(character));
    if text.is_empty() || has_gap || utf16_units(text) > WEB_ADDRESS_LENGTH {
        return false;
    }
    let address = text.split(['#', '?']).next().unwrap_or_default();
    let Some(after_protocol) = after_protocol(address, protocols) else {
        return false;
    };
    let place = after_protocol.strip_prefix("//").unwrap_or(after_protocol);
    let authority = place.split('/').next().unwrap_or_default();
    without_sign_in(authority).is_some_and(is_host_with_port)
}

/// What follows the colon of an allowed protocol. `name:password@host` and `host:80` have no protocol.
fn after_protocol<'a>(address: &'a str, protocols: &[&str]) -> Option<&'a str> {
    let (protocol, rest) = address.split_once(':')?;
    let allowed = protocols
        .iter()
        .any(|allowed| allowed.eq_ignore_ascii_case(protocol));
    if rest.starts_with("//") {
        return allowed.then_some(rest);
    }
    let before_slash = rest.split('/').next().unwrap_or_default();
    let is_something_else = match before_slash.split_once('@') {
        Some((before_at, _)) => is_plain_sign_in(before_at),
        None => rest.starts_with(|first: char| first.is_ascii_digit()),
    };
    let is_protocol = allowed && !is_something_else;
    is_protocol.then_some(rest)
}

fn is_plain_sign_in(text: &str) -> bool {
    let plain = |character: char| character.is_ascii_alphanumeric() || "-_.%:".contains(character);
    text.chars().all(plain) && !has_encoded_byte(text)
}

fn has_encoded_byte(text: &str) -> bool {
    text.as_bytes()
        .windows(3)
        .any(|part| part[0] == b'%' && part[1].is_ascii_hexdigit() && part[2].is_ascii_hexdigit())
}

/// Takes `name:password@` off, if it has the right form.
fn without_sign_in(authority: &str) -> Option<&str> {
    let Some((sign_in, host)) = authority.split_once('@') else {
        return Some(authority);
    };
    let malformed = sign_in.is_empty() || sign_in == ":" || sign_in.matches(':').count() > 1;
    (!malformed).then_some(host)
}

fn is_host_with_port(text: &str) -> bool {
    if let Some((address, port)) = bracketed(text) {
        return is_port(port) && is_ipv6(address);
    }
    let (host, port) = text.split_once(':').unwrap_or((text, ""));
    is_port(port) && (host.parse::<Ipv4Addr>().is_ok() || is_domain_name(host))
}

/// The parts of `[address]` or `[address]:port`.
fn bracketed(text: &str) -> Option<(&str, &str)> {
    let (address, rest) = text.strip_prefix('[')?.split_once(']')?;
    let port = match rest {
        "" => "",
        _ => rest.strip_prefix(':').filter(|port| !port.is_empty())?,
    };
    let numeric = port.bytes().all(|byte| byte.is_ascii_digit());
    let well_formed = numeric && !address.is_empty();
    well_formed.then_some((address, port))
}

/// No port at all is fine, also behind a colon.
fn is_port(port: &str) -> bool {
    if port.is_empty() {
        return true;
    }
    let digits = port.trim_start_matches('0');
    let numeric = port.bytes().all(|byte| byte.is_ascii_digit());
    numeric && digits.parse::<u16>().is_ok()
}

fn is_ipv6(text: &str) -> bool {
    let (address, zone) = text.split_once('%').unwrap_or((text, "zone"));
    let zone_character = |character: char| character.is_ascii_alphanumeric() || character == '.';
    let valid_zone = !zone.is_empty() && zone.chars().all(zone_character);
    valid_zone && address.parse::<Ipv6Addr>().is_ok()
}

const FILE_ENDINGS: [&str; 9] = [
    ".png", ".jpg", ".jpeg", ".gif", ".svg", ".webp", ".avif", ".css", ".js",
];

/// An e-mail address as a page shows it, in lower case. A name of an image such as `logo@2x.png` and a mailbox nobody
/// reads are none.
pub fn page_email(candidate: &str) -> Option<String> {
    let address = trim(candidate).to_lowercase();
    let is_file = FILE_ENDINGS.iter().any(|ending| address.ends_with(ending));
    let unread = address.starts_with("noreply") || address.starts_with("no-reply");
    let usable = has_email_shape(&address) && !is_file && !unread;
    usable.then_some(address)
}

fn has_email_shape(address: &str) -> bool {
    let Some((mailbox, domain)) = address.split_once('@') else {
        return false;
    };
    let Some((site, top)) = domain.rsplit_once('.') else {
        return false;
    };
    let plain = |character: char| matches!(character, 'a'..='z' | '0'..='9' | '-');
    let mailbox_character = |character| plain(character) || "._%+".contains(character);
    let valid_mailbox = !mailbox.is_empty() && mailbox.chars().all(mailbox_character);
    let valid_site = site
        .split('.')
        .all(|label| !label.is_empty() && label.chars().all(plain));
    let valid_top = top.len() >= 2 && top.bytes().all(|byte| byte.is_ascii_lowercase());
    valid_mailbox && valid_site && valid_top
}

const ROLE_MAILBOXES: [&str; 38] = [
    "admin",
    "ads",
    "advertise",
    "advertising",
    "contact",
    "contacts",
    "content",
    "editor",
    "editorial",
    "editors",
    "enquiries",
    "enquiry",
    "feedback",
    "general",
    "hello",
    "help",
    "hi",
    "info",
    "inquiries",
    "mail",
    "marketing",
    "media",
    "news",
    "newsroom",
    "office",
    "partners",
    "partnerships",
    "pr",
    "press",
    "sales",
    "studio",
    "submissions",
    "support",
    "team",
    "tips",
    "webmaster",
    "write",
    "writers",
];

/// Whether an address is a shared mailbox such as `editor@` and not one person's.
pub fn is_role_email(address: &str) -> bool {
    let lower = address.to_lowercase();
    let mailbox = lower.split(['@', '+']).next().unwrap_or_default();
    ROLE_MAILBOXES.contains(&mailbox)
}

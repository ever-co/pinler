// SPDX-License-Identifier: Apache-2.0
//! Reading what a site answers, as the first release read it.

use ever_pinler_core::contract::Answer;
use ever_pinler_publish_target_api::{Cms, Step, start_of};
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use serde_json::Value;
use time::format_description::BorrowedFormatItem;
use time::format_description::well_known::Rfc3339;
use time::macros::format_description;
use time::{OffsetDateTime, PrimitiveDateTime, UtcOffset};
use url::Url;

/// The longest name of an account, in UTF-16 units. The rest is cut off.
const NAME_LENGTH: usize = 200;
/// The longest id of a post, in bytes. A longer one is none: cut short it would be the id of another post.
const ID_LENGTH: usize = 200;
/// The longest address of a post, in bytes. A longer one is left out.
const ADDRESS_LENGTH: usize = 2_048;
/// The longest slug, in bytes, with each sign outside ASCII written in nine. No site keeps a longer one.
const SLUG_LENGTH: usize = 2_048;

/// A time without a zone, which is in UTC.
const NO_ZONE: &[BorrowedFormatItem<'static>] =
    format_description!("[year]-[month]-[day]T[hour]:[minute]:[second]");

/// The signs that stay as they are in one part of an address, besides letters and digits.
const PART: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'!')
    .remove(b'~')
    .remove(b'*')
    .remove(b'\'')
    .remove(b'(')
    .remove(b')');

/// One part of an address: a slug or an id, whatever it holds.
#[must_use]
pub fn part(value: &str) -> String {
    utf8_percent_encode(value, PART).to_string()
}

/// A member that is a text, or a number as text.
#[must_use]
pub fn text(row: &Value, member: &str) -> Option<String> {
    match row.get(member)? {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        _ => None,
    }
}

/// The name a site gives, for a person to read: on one line, without control characters and not longer than 200 units.
#[must_use]
pub fn name(row: &Value, member: &str) -> Option<String> {
    let mut name = text(row, member)?;
    name.retain(|character| !character.is_control());
    Some(start_of(&name, NAME_LENGTH).to_owned())
}

/// A text that is kept as the site wrote it. A database refuses some control characters, and no id, slug or address has
/// one.
fn kept(row: &Value, member: &str, most: usize) -> Option<String> {
    let is_plain = |text: &String| text.len() <= most && !text.contains(char::is_control);
    text(row, member).filter(is_plain)
}

/// The id in an answer to a step. Without one the answer holds no post, and no picture either.
pub fn id(cms: Cms<'_>, step: &Step, row: &Value) -> Answer<String> {
    let id = kept(row, "id", ID_LENGTH).filter(|id| !id.is_empty());
    id.ok_or_else(|| cms.no_post(step))
}

/// The slug in an answer to a step. A draft can have an empty one.
pub fn slug(cms: Cms<'_>, step: &Step, row: &Value) -> Answer<String> {
    kept(row, "slug", SLUG_LENGTH).ok_or_else(|| cms.no_post(step))
}

/// A moment a site names, with its zone or in UTC. Nothing when it is none that can be written again.
#[must_use]
pub fn moment(row: &Value, member: &str) -> Option<OffsetDateTime> {
    let written = row.get(member)?.as_str()?;
    let read = OffsetDateTime::parse(written, &Rfc3339);
    let read = read
        .or_else(|_| PrimitiveDateTime::parse(written, NO_ZONE).map(PrimitiveDateTime::assume_utc));
    let read = read.ok()?.checked_to_offset(UtcOffset::UTC)?;
    (1..=9_999).contains(&read.year()).then_some(read)
}

/// The address a person opens. Only one of the web: a site could answer with a script in its place.
#[must_use]
pub fn web_address(row: &Value, member: &str) -> Option<String> {
    let address = kept(row, member, ADDRESS_LENGTH)?;
    let url = Url::parse(&address).ok()?;
    matches!(url.scheme(), "http" | "https").then_some(address)
}

/// What a site said, unless it said a part of the sign-in back. Spaces do not count: a site can leave them out.
#[must_use]
pub fn without_sign_in(said: Option<String>, secrets: &[&str]) -> Option<String> {
    let bare = |text: &str| text.split_whitespace().collect::<String>();
    let heard = bare(said.as_deref()?);
    let mut parts = secrets.iter().map(|secret| bare(secret));
    let repeats = parts.any(|secret| !secret.is_empty() && heard.contains(&secret));
    said.filter(|_| !repeats)
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use time::macros::datetime;

    use super::*;

    #[test]
    fn a_part_of_an_address_is_written_as_before() {
        assert_eq!(part("cut-no_shows.1!~*'()"), "cut-no_shows.1!~*'()");
        assert_eq!(
            part("größe & a/b?#%+"),
            "gr%C3%B6%C3%9Fe%20%26%20a%2Fb%3F%23%25%2B"
        );
    }

    #[test]
    fn an_id_is_a_text_or_a_number_and_never_empty() {
        let read = |row: Value| id(Cms("Ghost"), &Step::Update, &row);
        assert_eq!(read(json!({ "id": 7 })), Ok("7".to_owned()));
        assert_eq!(read(json!({ "id": "7f" })), Ok("7f".to_owned()));
        for nothing in [
            json!({}),
            json!({ "id": "" }),
            json!({ "id": true }),
            json!({ "id": "7\u{0}" }),
            json!({ "id": "7".repeat(201) }),
            json!(null),
        ] {
            let error = read(nothing).expect_err("no post");
            assert_eq!(
                error.person.as_deref(),
                Some("Ghost did not return the post.")
            );
        }
    }

    #[test]
    fn a_slug_may_be_empty_and_never_missing() {
        let read = |row: Value| slug(Cms("WordPress"), &Step::ReadPost, &row);
        for written in ["no-shows", "gr%c3%b6%c3%9fe", ""] {
            assert_eq!(read(json!({ "slug": written })), Ok(written.to_owned()));
        }
        for nothing in [
            json!({}),
            json!({ "slug": "a\u{0}" }),
            json!({ "slug": "a".repeat(2_049) }),
        ] {
            let error = read(nothing).expect_err("no post");
            let sentence = "WordPress did not return the post.";
            assert_eq!(error.person.as_deref(), Some(sentence));
        }
    }

    #[test]
    fn a_moment_has_a_zone_or_is_in_utc() {
        let read = |written: Value| moment(&json!({ "at": written }), "at");
        let edited = datetime!(2026-03-01 10:00 UTC);
        for written in [
            "2026-03-01T10:00:00",
            "2026-03-01T10:00:00.000Z",
            "2026-03-01T12:00:00+02:00",
        ] {
            assert_eq!(read(json!(written)), Some(edited), "{written}");
        }
        for written in [
            json!(null),
            json!(1_772_359_200),
            json!(""),
            json!("yesterday"),
            json!("2026-02-30T10:00:00"),
            json!("0000-00-00T00:00:00"),
            json!("0000-01-01T00:00:00Z"),
            json!("9999-12-31T23:59:59-01:00"),
        ] {
            assert_eq!(read(written.clone()), None, "{written}");
        }
    }

    #[test]
    fn an_address_that_is_not_of_the_web_is_left_out() {
        let read = |address: &str| web_address(&json!({ "link": address }), "link");
        for address in ["http://a.example.com/x", "https://a.example.com/größe/"] {
            assert_eq!(read(address).as_deref(), Some(address));
        }
        let long = format!("https://a.example.com/{}", "a".repeat(2_027));
        for address in [
            "javascript:alert(1)",
            "data:text/html,x",
            "/posts/7",
            "",
            "https://a.example.com/\u{0}",
            "java\nscript:alert(1)",
            &long,
        ] {
            assert_eq!(read(address), None, "{address:?}");
        }
        assert_eq!(read(&long[..2_048]).as_deref(), Some(&long[..2_048]));
    }

    #[test]
    fn a_name_is_one_short_line() {
        let read = |given: Value| name(&json!({ "name": given }), "name");
        assert_eq!(read(json!("Zoë")).as_deref(), Some("Zoë"));
        assert_eq!(
            read(json!("Zoë\u{0}\u{1b}[2J\nLee")).as_deref(),
            Some("Zoë[2JLee")
        );
        assert_eq!(read(json!("a".repeat(300))), Some("a".repeat(200)));
        assert_eq!(read(json!(null)), None);
    }

    #[test]
    fn a_site_that_says_the_sign_in_back_is_not_quoted() {
        let secrets = ["abcd EFGH 1234", "", "em9lOmFiY2Q="];
        let said = |text: &str| without_sign_in(Some(text.to_owned()), &secrets);
        assert_eq!(said("Not now."), Some("Not now.".to_owned()));
        assert_eq!(said("Wrong password abcd EFGH 1234."), None);
        assert_eq!(said("Wrong password abcdEFGH1234."), None);
        assert_eq!(said("You sent Basic em9lOmFiY2Q="), None);
        assert_eq!(without_sign_in(None, &secrets), None);
    }
}

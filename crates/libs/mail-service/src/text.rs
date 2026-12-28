// SPDX-License-Identifier: Apache-2.0
//! Texts every service wants in the same form.

use ever_pinler_mail_sender_api::SenderLine;

/// Who a mail comes from, `"Ada" <news@example.com>`. The name always stands in quotes, so no sign in it can end the name
/// and add another address. A name with a line break never comes here:
/// [`Outgoing::check`](ever_pinler_mail_sender_api::Outgoing::check) refuses it.
#[must_use]
pub fn sender_line(from: &SenderLine) -> String {
    let address = from.address.as_str();
    let name = from.name.as_deref().unwrap_or_default().trim();
    if name.is_empty() {
        return address.to_owned();
    }
    let escaped = name.replace('\\', "\\\\").replace('"', "\\\"");
    format!("\"{escaped}\" <{address}>")
}

/// The number of a reason in the words of a mail server, such as `5.1.1`: a class of failures, a subject and a detail
/// (RFC 3463, 2). The number of a program, as in `Exim 4.96.1`, stands there in the same form, so only the subjects that
/// exist count.
#[must_use]
pub fn reason_number(words: &str) -> Option<String> {
    let pieces = words.split(|sign: char| !(sign.is_ascii_digit() || sign == '.'));
    let mut numbers = pieces.map(|piece| piece.trim_matches('.'));
    numbers.find(|piece| is_reason(piece)).map(str::to_owned)
}

fn is_reason(piece: &str) -> bool {
    let parts: Vec<&str> = piece.split('.').collect();
    let [class, subject, detail] = parts.as_slice() else {
        return false;
    };
    let is_subject = matches!(subject.as_bytes(), [b'0'..=b'7']);
    ["4", "5"].contains(class) && is_subject && (1..=3).contains(&detail.len())
}

#[cfg(test)]
mod tests {
    use ever_pinler_mail_api::Address;

    use super::*;

    fn line(name: Option<&str>) -> String {
        sender_line(&SenderLine {
            name: name.map(str::to_owned),
            address: Address::parse("news@example.com").expect("an address"),
        })
    }

    #[test]
    fn a_name_cannot_add_an_address() {
        assert_eq!(line(None), "news@example.com");
        assert_eq!(line(Some("  ")), "news@example.com");
        assert_eq!(
            line(Some("Ada, from Acme")),
            "\"Ada, from Acme\" <news@example.com>"
        );
        let two = line(Some("Ada\" <x@example.com>, \"Bo"));
        assert_eq!(
            two,
            "\"Ada\\\" <x@example.com>, \\\"Bo\" <news@example.com>"
        );
        assert_eq!(line(Some("Ada\\")), "\"Ada\\\\\" <news@example.com>");
    }

    #[test]
    fn the_number_of_a_reason_is_found_among_the_words() {
        let found = |words| reason_number(words);
        assert_eq!(
            found("smtp;550 5.1.1 no such person").as_deref(),
            Some("5.1.1")
        );
        assert_eq!(
            found("421-4.7.28 [192.0.2.1] too fast").as_deref(),
            Some("4.7.28")
        );
        assert_eq!(found("smtp; 5.7.1.").as_deref(), Some("5.7.1"));
        assert_eq!(
            found("Postfix 2.11.3 says: 550 5.1.1 not here").as_deref(),
            Some("5.1.1")
        );
        for nothing in [
            "",
            "550 no",
            "192.0.2.1",
            "9.1.1",
            "5.1",
            "5.1.2345",
            "2.0.0",
            "Exim 4.96.1",
        ] {
            assert_eq!(found(nothing), None, "{nothing}");
        }
    }
}

// SPDX-License-Identifier: Apache-2.0
//! What counts as the host name of a site.
//!
//! The rule is the one of `isFQDN` of validator.js 13.15 (MIT, see `CREDITS.md`), which the product used before: whoever
//! could name a site must still be able to. `text-rules` has it for the fields of requests. A contract sees no library,
//! so it stands here once more, and both are held to the same recorded answers.

/// The longest part between two dots, in the units a web page counts.
const LABEL_LENGTH: usize = 63;

/// Whether this is the name of a host on the internet: at least two parts, the last one without digits.
pub(crate) fn is_host_name(text: &str) -> bool {
    let Some((_, top)) = text.rsplit_once('.') else {
        return false;
    };
    is_top_level(top) && text.split('.').all(is_label)
}

/// Letters, or a name of another script in its plain form, for example `xn--p1ai`.
fn is_top_level(top: &str) -> bool {
    let lower = top.to_ascii_lowercase();
    let in_plain_form = lower.strip_prefix("xn").is_some_and(|rest| {
        let plain = |one| matches!(one, 'a'..='z' | '0'..='9' | '-');
        rest.len() >= 2 && rest.chars().all(plain)
    });
    let of_letters = top.chars().count() >= 2 && top.chars().all(is_top_level_letter);
    in_plain_form || of_letters
}

fn is_top_level_letter(one: char) -> bool {
    let of_other_scripts = matches!(
        one,
        '\u{a1}'..='\u{a8}' | '\u{aa}'..='\u{d7ff}' | '\u{f900}'..='\u{fdcf}' | '\u{fdf0}'..='\u{ffef}'
    );
    one.is_ascii_alphabetic() || (of_other_scripts && !one.is_whitespace())
}

fn is_label(label: &str) -> bool {
    let hyphen_outside = label.starts_with('-') || label.ends_with('-');
    let sized = (1..=LABEL_LENGTH).contains(&label.encode_utf16().count());
    sized && !hyphen_outside && label.chars().all(is_label_letter)
}

/// The wide forms of the letters every keyboard has look the same and are another name.
fn is_label_letter(one: char) -> bool {
    let is_wide = matches!(one, '\u{ff01}'..='\u{ff5e}');
    let of_other_scripts = one >= '\u{a1}' && !is_wide;
    one.is_ascii_alphanumeric() || one == '-' || of_other_scripts
}

#[cfg(test)]
mod tests {
    use serde::Deserialize;

    use super::*;

    #[derive(Deserialize)]
    struct Recorded {
        cases: Vec<Case>,
    }

    #[derive(Deserialize)]
    struct Case {
        input: [String; 1],
        output: bool,
    }

    #[test]
    fn every_host_is_answered_as_before() {
        let recorded = include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../tests/golden/text-rules/domain-in-request.json"
        ));
        let recorded: Recorded = serde_json::from_str(recorded).expect("recorded answers");
        assert!(recorded.cases.len() > 40, "the recorded answers are there");
        for Case { input, output } in recorded.cases {
            let [host] = input;
            assert_eq!(is_host_name(&host), output, "{host}");
        }
    }
}

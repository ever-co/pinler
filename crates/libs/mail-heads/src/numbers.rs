// SPDX-License-Identifier: Apache-2.0
//! The numbers of mails.

use mail_parser::HeaderForm;

/// More are not looked up.
const MOST: usize = 50;
/// A line of a mail cannot be longer.
const LONGEST: usize = 998;

/// The first number in a head.
pub(crate) fn first(head: &str) -> Option<String> {
    all(head).into_iter().next()
}

/// The mail that is answered directly, then the older ones. A mail names those from the oldest to the newest.
pub(crate) fn answered(direct: Option<&str>, older: Option<&str>) -> Vec<String> {
    let mut answers = direct.map_or_default(all);
    answers.extend(older.map_or_default(all).into_iter().rev());
    let mut kept: Vec<String> = Vec::new();
    for number in answers {
        if kept.len() == MOST {
            break;
        }
        if !kept.contains(&number) {
            kept.push(number);
        }
    }
    kept
}

fn all(head: &str) -> Vec<String> {
    // Some programs write a long number as an encoded word, although no reader has to look for one there.
    let decoded = head.contains("=?").then(|| {
        let text = HeaderForm::Text.parse(head.as_bytes());
        text.value().as_text().unwrap_or_default().to_owned()
    });
    let head = decoded.as_deref().unwrap_or(head);
    let parsed = HeaderForm::MessageIds.parse(head.as_bytes());
    let Some(list) = parsed.value().as_text_list() else {
        return Vec::new();
    };
    let numbers = list.iter().filter(|number| is_number(number));
    numbers.map(|number| format!("<{number}>")).collect()
}

fn is_number(number: &str) -> bool {
    let is_allowed = |sign: char| sign.is_ascii_graphic() && !"<>".contains(sign);
    !number.is_empty() && number.len() <= LONGEST && number.chars().all(is_allowed)
}

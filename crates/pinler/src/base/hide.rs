// SPDX-License-Identifier: Apache-2.0
//! Keeps keys out of everything the program writes about its own work.

const START: &str = "pnl_";
const HIDDEN: &str = "[hidden]";
/// The shortest rest that is taken for a key. `pnl_` alone, as in a help text, stays readable.
const SHORTEST: usize = 8;

/// The text without any integration key, and without the key in use.
pub(crate) fn hidden(text: &str, key: Option<&str>) -> String {
    let text = match key.filter(|key| !key.is_empty()) {
        Some(key) => text.replace(key, HIDDEN),
        None => text.to_owned(),
    };
    without_integration_keys(&text)
}

fn without_integration_keys(text: &str) -> String {
    let mut kept = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(START) {
        let (before, from_key) = rest.split_at(at);
        let body = &from_key[START.len()..];
        let length = body
            .bytes()
            .take_while(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
            .count();
        kept.push_str(before);
        let end = START.len() + length;
        if length >= SHORTEST {
            kept.push_str(HIDDEN);
        } else {
            kept.push_str(&from_key[..end]);
        }
        rest = &from_key[end..];
    }
    kept.push_str(rest);
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "pnl_AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";

    #[test]
    fn a_key_is_hidden_wherever_it_stands() {
        assert_eq!(
            hidden(&format!("unexpected argument '{KEY}' found, {KEY}."), None),
            "unexpected argument '[hidden]' found, [hidden]."
        );
    }

    #[test]
    fn the_key_in_use_is_hidden_whatever_its_form() {
        assert_eq!(
            hidden("sent operator-key-0123", Some("operator-key-0123")),
            "sent [hidden]"
        );
        assert_eq!(hidden("nothing", Some("")), "nothing");
    }

    #[test]
    fn a_text_about_keys_stays_readable() {
        let text = "An integration key starts with pnl_ and ends after 90 days.";
        assert_eq!(hidden(text, None), text);
    }
}

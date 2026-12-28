// SPDX-License-Identifier: Apache-2.0
//! Which address somebody means.

use ever_pinler_page_reader::address::{LONGEST, is_web};
use ever_pinler_text_rules::characters::trim;
use url::Url;

use crate::refused::Refused;

const NO_WEB_ADDRESS: &str = "Enter a public web address that starts with http:// or https://.";

/// The address somebody typed: a full one, or the name of a host alone, which is read as `https`.
///
/// # Errors
///
/// It is no address of the public web. The sentence says what is missing.
pub fn target(typed: &str) -> Result<Url, Refused> {
    let typed = trim(typed);
    let address = if has_scheme(typed) {
        typed.to_owned()
    } else {
        format!("https://{typed}")
    };
    let url = Url::parse(&address).ok().filter(is_web);
    let mut url = url.ok_or(Refused::new(NO_WEB_ADDRESS))?;
    if url.as_str().len() > LONGEST {
        let sentence = "The address is longer than 2048 characters.";
        return Err(Refused::new(sentence));
    }
    let host = url.host_str().unwrap_or_default();
    if !host.contains(['.', ':']) {
        let sentence = "Enter a public web address with a full host name.";
        return Err(Refused::new(sentence));
    }
    url.set_fragment(None);
    Ok(url)
}

fn has_scheme(typed: &str) -> bool {
    let Some((scheme, _)) = typed.split_once("://") else {
        return false;
    };
    let is_part = |sign: u8| sign.is_ascii_alphanumeric() || b"+.-".contains(&sign);
    scheme.starts_with(|first: char| first.is_ascii_alphabetic()) && scheme.bytes().all(is_part)
}

#[cfg(test)]
mod tests {
    use ever_pinler_golden_cases::{CaseText, GoldenError, cases, check_refusals, with_digests};
    use serde_json::json;

    use super::*;

    /// An address of this length, as the cases of the old code have it.
    fn long(length: usize) -> String {
        let start = "https://salon.example/";
        format!("{start}{}", "a".repeat(length - start.len()))
    }

    #[test]
    fn what_people_type_is_read_as_before() -> Result<(), GoldenError> {
        let with_fragment = format!("{}#{}", long(2000), "x".repeat(47));
        let made = [long(2048), long(2049), long(2048) + "#x", with_fragment];
        let read = |(typed,): (CaseText,)| {
            let url = target(&typed.among(&made))?;
            Ok::<_, Refused>(with_digests(json!(url.as_str())))
        };
        check_refusals(cases!("public-tools/pages-targets"), read)
    }
}

// SPDX-License-Identifier: Apache-2.0
//! Where a link of a page may lead.

use ever_pinler_templates_api::LinkTo;
use url::Url;

const LONGEST: usize = 2_000;

/// Whether a page may lead there: an address with `https`, a mail address, or a place on the page such as `#form`.
#[must_use]
pub fn is_page_link(address: &str) -> bool {
    let is_clean =
        |sign: char| !sign.is_whitespace() && !sign.is_control() && !"<>\"'`\\".contains(sign);
    if address.len() > LONGEST || !address.chars().all(is_clean) {
        return false;
    }
    if let Some(place) = address.strip_prefix('#') {
        let is_name = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'-';
        return !place.is_empty() && place.bytes().all(is_name);
    }
    if let Some(mailbox) = address.strip_prefix("mailto:") {
        let mailbox = mailbox.split('?').next().unwrap_or_default();
        let parts = mailbox.split_once('@');
        return parts.is_some_and(|(name, host)| !name.is_empty() && host.contains('.'));
    }
    let read = address.starts_with("https://").then(|| Url::parse(address));
    let Some(Ok(read)) = read else {
        return false;
    };
    read.host_str().is_some() && read.username().is_empty() && read.password().is_none()
}

/// The address of a link, when a page may hold it. What a person would fill in stands in no page, so its values are left out.
pub(crate) fn address(to: &LinkTo) -> Option<&str> {
    match to {
        LinkTo::Address { address, .. } => is_page_link(address).then_some(address),
        LinkTo::Given(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_leads_to_a_site_a_mailbox_or_a_place_on_the_page() {
        for good in [
            "https://acme.example/plans?from=form#team",
            "mailto:ask@acme.example?subject=Hello",
            "#form",
        ] {
            assert!(is_page_link(good), "{good}");
        }
        for wrong in [
            "",
            "#",
            "#a b",
            "http://acme.example",
            "javascript:alert(1)",
            "JaVaScRiPt:alert(1)",
            "data:text/html,<b>",
            "//acme.example",
            "/v1/projects",
            "https://",
            "https://ada:secret@acme.example",
            "https://acme.example/\"onclick",
            "https:\n//acme.example",
            "mailto:nobody",
            "mailto:@acme.example",
        ] {
            assert!(!is_page_link(wrong), "{wrong}");
        }
        assert!(!is_page_link(&format!(
            "https://acme.example/{}",
            "a".repeat(LONGEST)
        )));
    }
}

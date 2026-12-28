// SPDX-License-Identifier: Apache-2.0
//! The language a page says it is in, and the country whose rules a message to its people meets.

use std::sync::LazyLock;

use regex::Regex;

use super::kinds::ConsentRegion;
use crate::domain::text::pattern;

/// The first `lang` of the opening tag of a page. The `lang` of a longer name, such as `data-lang`, counts too.
static LANGUAGE: LazyLock<Option<Regex>> =
    LazyLock::new(|| pattern(r#"<html\b[^>]*?\blang\s*=\s*["']?([a-z]{2,3}(?:[-_][a-z0-9]+)*)"#));

/// The language tag of a page in lower case, such as `en-gb`. Only the first underscore becomes a hyphen.
pub(crate) fn page_language_tag(html: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let found = LANGUAGE.as_ref()?.captures(&lower)?;
    Some(found.get(1)?.as_str().replacen('_', "-", 1))
}

/// Where a message to one person needs more care: the rules of the United Kingdom on mail to people who work for
/// themselves, and the anti-spam law of Canada. The end of the host says it, else the language of the page.
pub(crate) fn consent_region(host: &str, tag: Option<&str>) -> Option<ConsentRegion> {
    let country = host.rsplit_once('.').map(|(_, country)| country);
    if country == Some("uk") || tag == Some("en-gb") {
        return Some(ConsentRegion::Uk);
    }
    let is_canadian = country == Some("ca") || matches!(tag, Some("en-ca" | "fr-ca"));
    is_canadian.then_some(ConsentRegion::Ca)
}

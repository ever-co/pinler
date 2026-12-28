// SPDX-License-Identifier: Apache-2.0
//! The markets of a project: a country and a language each, one of them the default.

use std::collections::BTreeSet;

/// The most markets of a project.
pub(crate) const MOST_MARKETS: usize = 50;

pub(crate) const WRONG_MARKET: &str =
    "A market is a country of two letters, such as DE, and a language such as de or pt-BR.";
pub(crate) const TWO_DEFAULTS: &str = "Only one market is the default.";
pub(crate) const TOO_MANY_MARKETS: &str = "A project has at most 50 markets.";

/// A market as a person gives it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Written {
    pub(crate) country: String,
    pub(crate) language: String,
    pub(crate) is_default: bool,
}

/// A market as the tables keep it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Market {
    pub(crate) country: String,
    pub(crate) language: String,
    pub(crate) is_default: bool,
}

/// The country in capitals, such as `DE`.
pub(crate) fn country(written: &str) -> Option<String> {
    let country = written.trim().to_ascii_uppercase();
    let fits = country.len() == 2 && country.bytes().all(|byte| byte.is_ascii_uppercase());
    fits.then_some(country)
}

/// The language with its region in capitals, such as `pt-BR`.
pub(crate) fn language(written: &str) -> Option<String> {
    let written = written.trim().replace('_', "-");
    let (base, region) = written
        .split_once('-')
        .map_or((written.as_str(), None), |(base, region)| {
            (base, Some(region))
        });
    let base = base.to_ascii_lowercase();
    let base_fits =
        (2..=3).contains(&base.len()) && base.bytes().all(|byte| byte.is_ascii_lowercase());
    let region = region.map(country);
    match region {
        None if base_fits => Some(base),
        Some(Some(region)) if base_fits => Some(format!("{base}-{region}")),
        _ => None,
    }
}

/// The markets kept, each once in the order given. When none is marked, the first is the default.
pub(crate) fn markets(written: &[Written]) -> Result<Vec<Market>, &'static str> {
    if written.len() > MOST_MARKETS {
        return Err(TOO_MANY_MARKETS);
    }
    if written.iter().filter(|one| one.is_default).count() > 1 {
        return Err(TWO_DEFAULTS);
    }
    let mut seen = BTreeSet::new();
    let mut kept = Vec::new();
    for one in written {
        let (Some(country), Some(language)) = (country(&one.country), language(&one.language))
        else {
            return Err(WRONG_MARKET);
        };
        if seen.insert((country.clone(), language.clone())) {
            kept.push(Market {
                country,
                language,
                is_default: one.is_default,
            });
        }
    }
    let marked = kept.iter().any(|one| one.is_default);
    if let Some(first) = kept.first_mut().filter(|_| !marked) {
        first.is_default = true;
    }
    Ok(kept)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn written(country: &str, language: &str, is_default: bool) -> Written {
        Written {
            country: country.to_owned(),
            language: language.to_owned(),
            is_default,
        }
    }

    #[test]
    fn a_market_is_written_one_way() {
        assert_eq!(country(" de "), Some("DE".to_owned()));
        assert_eq!(country("DEU"), None);
        assert_eq!(language("PT_br"), Some("pt-BR".to_owned()));
        assert_eq!(language("en"), Some("en".to_owned()));
        assert_eq!(language("english"), None);
        assert_eq!(language("de-1"), None);
    }

    #[test]
    fn the_first_market_is_the_default_unless_one_is_marked() {
        let kept = markets(&[
            written("us", "en", false),
            written("DE", "de", false),
            written("US", "EN", false),
        ]);
        let kept = kept.expect("markets");
        assert_eq!(kept.len(), 2, "a market stands once");
        assert!(kept[0].is_default && !kept[1].is_default);
        let marked =
            markets(&[written("US", "en", false), written("DE", "de", true)]).expect("markets");
        assert!(!marked[0].is_default && marked[1].is_default);
        let two = [written("US", "en", true), written("DE", "de", true)];
        assert_eq!(markets(&two), Err(TWO_DEFAULTS));
        assert_eq!(
            markets(&[written("Germany", "de", false)]),
            Err(WRONG_MARKET)
        );
    }
}

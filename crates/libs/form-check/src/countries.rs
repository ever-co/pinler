// SPDX-License-Identifier: Apache-2.0
//! The countries somebody can choose.

use ever_pinler_core::language::Language;
use schemars::JsonSchema;
use serde::Deserialize;

use crate::unread::{Unread, yaml};

/// Every country by its two letters: the list of ISO 3166-1, and Kosovo with the letters most programs use for it.
#[rustfmt::skip]
pub const COUNTRIES: &[&str] = &[
    "AD", "AE", "AF", "AG", "AI", "AL", "AM", "AO", "AQ", "AR", "AS", "AT",
    "AU", "AW", "AX", "AZ", "BA", "BB", "BD", "BE", "BF", "BG", "BH", "BI",
    "BJ", "BL", "BM", "BN", "BO", "BQ", "BR", "BS", "BT", "BV", "BW", "BY",
    "BZ", "CA", "CC", "CD", "CF", "CG", "CH", "CI", "CK", "CL", "CM", "CN",
    "CO", "CR", "CU", "CV", "CW", "CX", "CY", "CZ", "DE", "DJ", "DK", "DM",
    "DO", "DZ", "EC", "EE", "EG", "EH", "ER", "ES", "ET", "FI", "FJ", "FK",
    "FM", "FO", "FR", "GA", "GB", "GD", "GE", "GF", "GG", "GH", "GI", "GL",
    "GM", "GN", "GP", "GQ", "GR", "GS", "GT", "GU", "GW", "GY", "HK", "HM",
    "HN", "HR", "HT", "HU", "ID", "IE", "IL", "IM", "IN", "IO", "IQ", "IR",
    "IS", "IT", "JE", "JM", "JO", "JP", "KE", "KG", "KH", "KI", "KM", "KN",
    "KP", "KR", "KW", "KY", "KZ", "LA", "LB", "LC", "LI", "LK", "LR", "LS",
    "LT", "LU", "LV", "LY", "MA", "MC", "MD", "ME", "MF", "MG", "MH", "MK",
    "ML", "MM", "MN", "MO", "MP", "MQ", "MR", "MS", "MT", "MU", "MV", "MW",
    "MX", "MY", "MZ", "NA", "NC", "NE", "NF", "NG", "NI", "NL", "NO", "NP",
    "NR", "NU", "NZ", "OM", "PA", "PE", "PF", "PG", "PH", "PK", "PL", "PM",
    "PN", "PR", "PS", "PT", "PW", "PY", "QA", "RE", "RO", "RS", "RU", "RW",
    "SA", "SB", "SC", "SD", "SE", "SG", "SH", "SI", "SJ", "SK", "SL", "SM",
    "SN", "SO", "SR", "SS", "ST", "SV", "SX", "SY", "SZ", "TC", "TD", "TF",
    "TG", "TH", "TJ", "TK", "TL", "TM", "TN", "TO", "TR", "TT", "TV", "TW",
    "TZ", "UA", "UG", "UM", "US", "UY", "UZ", "VA", "VC", "VE", "VG", "VI",
    "VN", "VU", "WF", "WS", "XK", "YE", "YT", "ZA", "ZM", "ZW",
];

/// Whether two capital letters stand for a country of the list.
#[must_use]
pub fn is_country(code: &str) -> bool {
    COUNTRIES.binary_search(&code).is_ok()
}

/// The names of the countries in one language: a file `countries.<language>.yaml`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(title = "The names of the countries")]
pub struct CountryNames {
    /// The language.
    pub language: Language,
    /// The countries, in the order in which the language puts them.
    #[schemars(length(min = 1))]
    pub countries: Vec<Country>,
}

/// A country with its name.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Country {
    /// Its two letters.
    #[schemars(regex(pattern = "^[A-Z]{2}$"))]
    pub code: String,
    /// Its name.
    pub name: String,
}

impl CountryNames {
    /// The names of a file. Each country of the list stands in it once, with a name.
    pub fn read(text: &str) -> Result<Self, Unread> {
        let names: Self = yaml(text)?;
        let mut codes: Vec<&str> = names
            .countries
            .iter()
            .map(|one| one.code.as_str())
            .collect();
        codes.sort_unstable();
        if codes != COUNTRIES {
            let is_missing = |code: &&&str| codes.binary_search(code).is_err();
            let missing: Vec<&&str> = COUNTRIES.iter().filter(is_missing).collect();
            let message =
                format!("the countries are others than those of the list; missing: {missing:?}");
            return Err(Unread(message));
        }
        if let Some(nameless) = names
            .countries
            .iter()
            .find(|one| one.name.trim().is_empty())
        {
            return Err(Unread(format!("{} has no name", nameless.code)));
        }
        Ok(names)
    }

    /// The JSON Schema of the files.
    #[must_use]
    pub fn schema() -> schemars::Schema {
        schemars::schema_for!(Self)
    }

    /// The name of a country.
    #[must_use]
    pub fn name(&self, code: &str) -> Option<&str> {
        let found = self.countries.iter().find(|one| one.code == code)?;
        Some(&found.name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_is_in_order_and_has_two_letters_each() {
        assert!(COUNTRIES.is_sorted());
        assert!(COUNTRIES.iter().all(|code| code.len() == 2));
        assert!(is_country("DE") && is_country("XK"));
        assert!(!is_country("de") && !is_country("EU") && !is_country(""));
    }
}

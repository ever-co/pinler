// SPDX-License-Identifier: Apache-2.0
//! A number somebody typed.

use std::fmt;

use ever_pinler_core::language::Language;
use schemars::JsonSchema;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::clean;

/// The digits behind the point.
const PLACES: usize = 3;
const ONE: i64 = 1_000;
/// Twelve digits before the point. A larger number would not come back from JSON as it went in.
const LARGEST: i64 = 999_999_999_999 * ONE + 999;

/// A number with at most twelve digits before the point and three behind it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Amount(i64);

impl Amount {
    /// A whole number, or nothing when it is too large.
    #[must_use]
    pub fn whole(number: i64) -> Option<Self> {
        Self::of(number.checked_mul(ONE)?)
    }

    /// The number of a JSON document, or nothing when it has more digits than are kept.
    #[must_use]
    pub fn read_number(number: f64) -> Option<Self> {
        // The shortest form of a number is the one somebody wrote.
        Self::plain(&number.to_string())
    }

    /// Whether it needs a minus.
    #[must_use]
    pub const fn is_below_zero(self) -> bool {
        self.0 < 0
    }

    /// What somebody typed, in the way of their language: `1,234.5` in English and `1.234,5` in German. With one sign only it
    /// parts thousands when it stands before three digits and the language writes thousands with it.
    #[must_use]
    pub fn typed(text: &str, language: &Language) -> Option<Self> {
        let text = clean::digits(text);
        let is_gap = |sign: &char| sign.is_whitespace() || matches!(sign, '\'' | '’' | '٬');
        let text: String = text.chars().filter(|sign| !is_gap(sign)).collect();
        let text = text.replace('٫', ",").replace('−', "-");
        let sign = |sign: char| text.matches(sign).count();
        let thousands = match (sign('.'), sign(',')) {
            (0, 0) => return Self::plain(&text),
            (1.., 1..) if text.rfind('.') > text.rfind(',') => ',',
            (1.., 1..) | (2.., 0) => '.',
            (0, 2..) => ',',
            (points, _) => {
                let used = if points == 1 { '.' } else { ',' };
                let parts_thousands = thousands_in(language) == used && is_a_group(&text, used);
                if parts_thousands { used } else { other(used) }
            }
        };
        let decimal = other(thousands);
        let (whole, rest) = text.split_once(decimal).unwrap_or((&text, ""));
        if text.contains(thousands) && !is_grouped(whole, thousands) || rest.contains(thousands) {
            return None;
        }
        let whole = whole.replace(thousands, "");
        if rest.is_empty() {
            let is_open = text.ends_with(decimal);
            return if is_open { None } else { Self::plain(&whole) };
        }
        Self::plain(&format!("{whole}.{rest}"))
    }

    /// Digits with a point.
    fn plain(text: &str) -> Option<Self> {
        let (is_below, text) = match text.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, text.strip_prefix('+').unwrap_or(text)),
        };
        let (whole, rest) = text.split_once('.').unwrap_or((text, ""));
        let is_number = |digits: &str| digits.bytes().all(|byte| byte.is_ascii_digit());
        let has_digits = !whole.is_empty() || !rest.is_empty();
        if !has_digits || !is_number(whole) || !is_number(rest) {
            return None;
        }
        let rest = rest.trim_end_matches('0');
        let whole = whole.trim_start_matches('0');
        if rest.len() > PLACES || whole.len() > 12 {
            return None;
        }
        let units: i64 = format!("0{whole}{rest:0<PLACES$}").parse().ok()?;
        Self::of(if is_below { -units } else { units })
    }

    const fn of(units: i64) -> Option<Self> {
        if units >= -LARGEST && units <= LARGEST {
            Some(Self(units))
        } else {
            None
        }
    }
}

const fn other(sign: char) -> char {
    if sign == '.' { ',' } else { '.' }
}

/// The sign that parts thousands. English and Hebrew write a comma, the others a point or a gap.
fn thousands_in(language: &Language) -> char {
    match language.as_str().split('-').next().unwrap_or_default() {
        "en" | "he" | "ar" => ',',
        _ => '.',
    }
}

/// Whether one sign stands before exactly three digits, with one to three digits before it.
fn is_a_group(text: &str, sign: char) -> bool {
    let digits = text.trim_start_matches(['-', '+']);
    let parts = digits.split_once(sign);
    parts.is_some_and(|(before, _)| before != "0") && is_grouped(text, sign)
}

fn is_grouped(whole: &str, sign: char) -> bool {
    let mut groups = whole.trim_start_matches(['-', '+']).split(sign);
    let first = groups.next().unwrap_or_default();
    (1..=3).contains(&first.len()) && groups.all(|group| group.len() == 3)
}

impl fmt::Display for Amount {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sign = if self.0 < 0 { "-" } else { "" };
        let units = self.0.unsigned_abs();
        let (whole, rest) = (units / 1_000, units % 1_000);
        if rest == 0 {
            return write!(formatter, "{sign}{whole}");
        }
        let rest = format!("{rest:03}");
        write!(formatter, "{sign}{whole}.{}", rest.trim_end_matches('0'))
    }
}

impl Serialize for Amount {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if self.0 % ONE == 0 {
            return serializer.serialize_i64(self.0 / ONE);
        }
        let number = self.to_string().parse::<f64>();
        serializer.serialize_f64(number.map_err(serde::ser::Error::custom)?)
    }
}

impl<'de> Deserialize<'de> for Amount {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let number = f64::deserialize(deserializer)?;
        let sentence = "must be a number with at most 12 digits, and 3 behind the point";
        Self::read_number(number).ok_or_else(|| serde::de::Error::custom(sentence))
    }
}

impl JsonSchema for Amount {
    fn inline_schema() -> bool {
        true
    }

    fn schema_name() -> std::borrow::Cow<'static, str> {
        "Amount".into()
    }

    fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({ "type": "number" })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(text: &str, language: &str) -> Option<String> {
        let language = Language::parse(language).expect("a language");
        Amount::typed(text, &language).map(|amount| amount.to_string())
    }

    #[test]
    fn a_number_is_read_as_the_language_writes_it() {
        let rows = [
            ("12", "en", Some("12")),
            (" 1 234 ", "fr", Some("1234")),
            ("1,234", "en", Some("1234")),
            ("1,234", "de", Some("1.234")),
            ("1.234", "de", Some("1234")),
            ("1.234", "en", Some("1.234")),
            ("1,5", "en", Some("1.5")),
            ("1.5", "de", Some("1.5")),
            ("0.125", "de", Some("0.125")),
            ("0,125", "en", Some("0.125")),
            ("1,234.5", "de", Some("1234.5")),
            ("1.234,50", "en", Some("1234.5")),
            ("1.234.567", "en", Some("1234567")),
            ("١٢٫٥", "ar", Some("12.5")),
            ("-3", "en", Some("-3")),
            ("−3", "en", Some("-3")),
            ("+007", "en", Some("7")),
            (".5", "en", Some("0.5")),
            ("999999999999.999", "en", Some("999999999999.999")),
            ("1000000000000", "en", None),
            ("0.0001", "en", None),
            ("12.", "en", None),
            ("1.23.456", "en", None),
            ("1,23,456.7", "en", None),
            ("1.234,567.8", "en", None),
            ("twelve", "en", None),
            ("1e3", "en", None),
            ("-", "en", None),
            ("", "en", None),
        ];
        for (text, language, expected) in rows {
            assert_eq!(
                typed(text, language).as_deref(),
                expected,
                "{text} in {language}"
            );
        }
    }

    #[test]
    fn a_number_comes_back_from_json_as_it_went_in() {
        for text in ["12", "-0.5", "999999999999.999", "0.001", "0"] {
            let amount = Amount::plain(text).expect("a number");
            let written = serde_json::to_string(&amount).expect("JSON");
            let back: Amount = serde_json::from_str(&written).expect("a number");
            assert_eq!(back, amount, "{written}");
            assert_eq!(back.to_string(), text);
        }
        assert!(serde_json::from_str::<Amount>("1e300").is_err());
        assert!(serde_json::from_str::<Amount>("0.0001").is_err());
        assert_eq!(Amount::whole(12), Amount::plain("12"));
        assert_eq!(Amount::whole(i64::MAX), None);
    }
}

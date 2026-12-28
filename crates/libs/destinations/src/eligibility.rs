// SPDX-License-Identifier: Apache-2.0
//! Whether a product meets the floors a destination publishes.

use ever_pinler_destination_api::{EligibilityRule, Expected, Playbook};
use ever_pinler_submissions_api::RepositoryFacts;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use time::format_description::well_known::Rfc3339;
use time::{Duration, OffsetDateTime, UtcOffset};

/// What the rules are compared with.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FactSource {
    /// What GitHub said about the repository.
    pub repository: Option<RepositoryFacts>,
    /// The profile says the product is open source.
    pub open_source: Option<bool>,
}

/// A rule the product does not meet.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnmetRule {
    /// What was compared.
    pub fact: String,
    /// What a person reads.
    pub reason: String,
    /// The value the product has.
    pub actual: Value,
    /// The day the product meets an age rule by waiting, `YYYY-MM-DD`.
    pub qualifies_on: Option<String>,
}

/// A rule nobody could check, because the value is not known.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnknownRule {
    /// What would have been compared.
    pub fact: String,
    /// What a person reads.
    pub reason: String,
}

/// The rules met, not met and not known.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Eligibility {
    /// No rule is unmet.
    pub eligible: bool,
    /// The rules not met.
    pub unmet: Vec<UnmetRule>,
    /// The rules nobody could check.
    pub unknown: Vec<UnknownRule>,
}

const DAY_MILLISECONDS: i128 = 86_400_000;

fn moment(value: &str) -> Option<OffsetDateTime> {
    OffsetDateTime::parse(value, &Rfc3339).ok()
}

fn days_since(value: Option<&str>, now: OffsetDateTime) -> Option<Value> {
    let then = moment(value?)?;
    let milliseconds = (now - then).whole_milliseconds();
    let days = milliseconds.div_euclid(DAY_MILLISECONDS);
    Some(Value::from(i64::try_from(days).ok()?))
}

fn date_after(value: Option<&str>, days: f64) -> Option<String> {
    let then = moment(value?)?;
    let later = then + Duration::seconds_f64(days * 86_400.0);
    let written = later.to_offset(UtcOffset::UTC).date().to_string();
    Some(written)
}

fn number(value: Option<u64>) -> Value {
    value.map_or(Value::Null, Value::from)
}

fn text(value: Option<&String>) -> Value {
    value.map_or(Value::Null, |one| Value::from(one.clone()))
}

fn value_of(fact: &str, source: &FactSource, now: OffsetDateTime) -> Value {
    if fact == "profile.openSource" {
        return source.open_source.map_or(Value::Null, Value::from);
    }
    let Some(repository) = &source.repository else {
        return Value::Null;
    };
    let found = match fact {
        "repository.ageDays" => days_since(repository.created_at.as_deref(), now),
        "repository.firstReleaseAgeDays" => days_since(repository.first_release_at.as_deref(), now),
        "repository.lastPushDays" => days_since(repository.pushed_at.as_deref(), now),
        "repository.stars" => Some(number(repository.stars)),
        "repository.forks" => Some(number(repository.forks)),
        "repository.license" => Some(text(repository.license.as_ref())),
        "repository.archived" => Some(repository.archived.map_or(Value::Null, Value::from)),
        "repository.releaseCount" => Some(number(repository.release_count)),
        _ => None,
    };
    found.unwrap_or(Value::Null)
}

/// Age rules can be met later by waiting, so the person learns the date instead of a bare refusal.
fn qualifies_on(fact: &str, min: f64, source: &FactSource) -> Option<String> {
    let repository = source.repository.as_ref()?;
    match fact {
        "repository.ageDays" => date_after(repository.created_at.as_deref(), min),
        "repository.firstReleaseAgeDays" => date_after(repository.first_release_at.as_deref(), min),
        _ => None,
    }
}

fn is_present(actual: &Value) -> bool {
    !actual.is_null() && actual.as_str() != Some("")
}

fn equals(actual: &Value, expected: &Expected) -> bool {
    match expected {
        Expected::Flag(flag) => actual.as_bool() == Some(*flag),
        Expected::Word(word) => actual.as_str() == Some(word.as_str()),
    }
}

/// A rule that holds only for the paid route is left out: a product starts on the free route.
fn applies(rule: &EligibilityRule) -> bool {
    rule.route.as_deref() != Some("paid")
}

/// The rules of a playbook compared with what is known of the product at `now`.
#[must_use]
pub fn check_eligibility(
    playbook: &Playbook,
    source: &FactSource,
    now: OffsetDateTime,
) -> Eligibility {
    let mut unmet = Vec::new();
    let mut unknown = Vec::new();
    for rule in playbook.eligibility.iter().filter(|rule| applies(rule)) {
        let actual = value_of(&rule.fact, source, now);
        let unmet_rule = |actual: Value, qualifies_on: Option<String>| UnmetRule {
            fact: rule.fact.clone(),
            reason: rule.reason.clone(),
            actual,
            qualifies_on,
        };
        if let Some(wanted) = rule.present
            && is_present(&actual) != wanted
        {
            unmet.push(unmet_rule(actual, None));
            continue;
        }
        let compares = rule.min.is_some() || rule.max.is_some() || rule.equals.is_some();
        if !compares {
            continue;
        }
        if actual.is_null() {
            unknown.push(UnknownRule {
                fact: rule.fact.clone(),
                reason: rule.reason.clone(),
            });
            continue;
        }
        let figure = actual.as_f64();
        let below = rule.min.zip(figure).is_some_and(|(min, one)| one < min);
        let above = rule.max.zip(figure).is_some_and(|(max, one)| one > max);
        let differs = rule
            .equals
            .as_ref()
            .is_some_and(|expected| !equals(&actual, expected));
        if below {
            let min = rule.min.unwrap_or_default();
            let day = qualifies_on(&rule.fact, min, source);
            unmet.push(unmet_rule(actual, day));
        } else if above || differs {
            unmet.push(unmet_rule(actual, None));
        }
    }
    Eligibility {
        eligible: unmet.is_empty(),
        unmet,
        unknown,
    }
}

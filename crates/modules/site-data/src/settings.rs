// SPDX-License-Identifier: Apache-2.0
//! What an operator sets for the whole installation, and what a workspace sets for itself.

use ever_pinler_core::env::EnvVar;
use ever_pinler_plugin_api::settings::Field;

/// The fall of clicks a workspace is told about when it set nothing else, in percent.
pub(crate) const CLICKS_FELL_PERCENT: u32 = 30;

/// The variables an operator may set, with their values when unset.
pub(crate) fn variables() -> Vec<EnvVar> {
    let variable = |name: &str, default: &str, description: &str| {
        EnvVar::optional(format!("PINLER_SITE_DATA_{name}"), description).or(default)
    };
    vec![
        variable(
            "FIRST_IMPORT_MONTHS",
            "16",
            "How many months back the first import of a connection reads, at most what the source keeps.",
        ),
        variable(
            "DAYS_PER_ATTEMPT",
            "7",
            "How many days one attempt of an import reads before it queues itself for the rest.",
        ),
    ]
}

/// The settings of a workspace.
pub(crate) fn fields() -> Vec<Field> {
    vec![
        Field::whole_number(
            "clicks_fell_percent",
            "Tell when clicks fall by more than",
            5,
            90,
        )
        .default(CLICKS_FELL_PERCENT)
        .help("In percent: the clicks of the last 7 settled days against the 7 before."),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_variable_has_its_value_when_unset() {
        let unset: Vec<_> = variables()
            .into_iter()
            .filter(|variable| variable.default.is_none() || variable.required || variable.secret)
            .map(|variable| variable.name)
            .collect();
        assert_eq!(unset, Vec::<String>::new());
    }
}

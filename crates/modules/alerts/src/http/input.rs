// SPDX-License-Identifier: Apache-2.0
//! The body of a new rule. Which kinds there are is known only once the build is put together, so the body is read
//! open and checked here against the kinds of the build, with the sentences of the old API and in its order.

use ever_pinler_core::problem::{FieldProblem, Problem};
use ever_pinler_module_api::AlertKinds;
use serde::Deserialize;
use serde_json::Value;
use utoipa::ToSchema;

use super::views::AlertTrigger;

/// The name of a channel.
pub(crate) const CHANNEL: &str = "^[a-z][a-z0-9-]{0,63}$";

/// A rule to make, as the API document shows it.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(as = AlertRuleInput)]
#[expect(
    dead_code,
    reason = "the document shows it; the body is read as `OpenRuleInput`"
)]
pub(crate) struct AlertRuleInput {
    trigger: AlertTrigger,
    #[serde(rename = "sinkId")]
    #[schema(pattern = "^[a-z][a-z0-9-]{0,63}$")]
    sink_id: String,
}

/// A rule to make, as it is read before its check.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct OpenRuleInput {
    #[serde(default)]
    trigger: Option<Value>,
    #[serde(default, rename = "sinkId")]
    sink_id: Option<Value>,
}

/// A checked rule to make.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RuleInput {
    pub(crate) kind: String,
    pub(crate) channel: String,
}

impl OpenRuleInput {
    /// The kind and channel, or every problem of the two, the kind first.
    pub(crate) fn checked(self, kinds: &AlertKinds) -> Result<RuleInput, Problem> {
        let kind = self.trigger.as_ref().and_then(Value::as_str);
        let kind = kind.filter(|kind| kinds.named(kind).is_some());
        let channel = self.sink_id.as_ref().and_then(Value::as_str);
        let channel = channel.filter(|channel| is_channel(channel));
        let mut problems = Vec::new();
        if kind.is_none() {
            let names: Vec<String> = kinds.names().iter().map(ToString::to_string).collect();
            let message = format!(
                "trigger must be one of the following values: {}",
                names.join(", ")
            );
            problems.push(FieldProblem {
                path: "trigger".to_owned(),
                message,
            });
        }
        if channel.is_none() {
            problems.push(FieldProblem {
                path: "sinkId".to_owned(),
                message: format!("sinkId must match /{CHANNEL}/ regular expression"),
            });
        }
        let (Some(kind), Some(channel)) = (kind, channel) else {
            let sentences: Vec<&str> = problems.iter().map(|one| one.message.as_str()).collect();
            return Err(Problem::invalid(sentences.join(", "), problems));
        };
        Ok(RuleInput {
            kind: kind.to_owned(),
            channel: channel.to_owned(),
        })
    }
}

/// Whether a text is the name of a channel: a small Latin letter, then up to 63 small Latin letters, digits and hyphens.
pub(crate) fn is_channel(text: &str) -> bool {
    let mut characters = text.chars();
    let first = characters
        .next()
        .is_some_and(|first| first.is_ascii_lowercase());
    let rest = |one: char| one.is_ascii_lowercase() || one.is_ascii_digit() || one == '-';
    first && text.len() <= 64 && characters.all(rest)
}

/// Enables or pauses a rule.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(as = AlertRuleState)]
pub(crate) struct AlertRuleState {
    pub(crate) enabled: bool,
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::name::AlertKind;
    use ever_pinler_module_api::{AlertDecl, AlertKinds, DeclaredKind};
    use serde_json::json;

    use super::*;

    fn kinds() -> AlertKinds {
        let declared = |name: &'static str| DeclaredKind {
            module: ever_pinler_core::name::ModuleId::from_static("submissions"),
            decl: AlertDecl::on::<ever_pinler_research_api::RunFinished>(
                AlertKind::from_static(name),
                name,
                |_| None,
            ),
        };
        AlertKinds::new(vec![
            declared("listing-removed"),
            declared("submissions-weekly"),
        ])
    }

    fn check(body: serde_json::Value) -> Result<RuleInput, Problem> {
        let read: OpenRuleInput = serde_json::from_value(body)
            .map_err(|error| Problem::bad_request(error.to_string()))?;
        read.checked(&kinds())
    }

    #[test]
    fn a_kind_of_the_build_and_a_channel_name_pass() {
        let checked = check(json!({"trigger": "listing-removed", "sinkId": "inbox"}));
        let expected = RuleInput {
            kind: "listing-removed".to_owned(),
            channel: "inbox".to_owned(),
        };
        assert_eq!(checked, Ok(expected));
    }

    #[test]
    fn every_problem_is_named_with_the_kinds_of_the_build() {
        let refused = check(json!({})).err().map(|problem| problem.message);
        let both = "trigger must be one of the following values: listing-removed, submissions-weekly, sinkId must match /^[a-z][a-z0-9-]{0,63}$/ regular expression";
        assert_eq!(refused.as_deref(), Some(both));
        for wrong in [
            json!("Listing-removed"),
            json!(" listing-removed"),
            json!(3),
            json!("run-failed"),
        ] {
            let refused = check(json!({"trigger": wrong, "sinkId": "inbox"})).err();
            let paths: Vec<String> = refused.map_or_else(Vec::new, |problem| {
                problem.errors.into_iter().map(|one| one.path).collect()
            });
            assert_eq!(paths, ["trigger"], "{wrong}");
        }
        let long = "a".repeat(65);
        for wrong in [json!("Inbox"), json!(""), json!(long), json!("é")] {
            let refused = check(json!({"trigger": "listing-removed", "sinkId": wrong})).err();
            let paths: Vec<String> = refused.map_or_else(Vec::new, |problem| {
                problem.errors.into_iter().map(|one| one.path).collect()
            });
            assert_eq!(paths, ["sinkId"], "{wrong}");
        }
    }
}

// SPDX-License-Identifier: Apache-2.0
//! The limits of the operator, read as the old server read them.

use std::collections::BTreeMap;

use ever_pinler_core::env::DeclaredEnv;
use ever_pinler_core::name::WorkspaceName;
use ever_pinler_core::principal::Workspace;
use ever_pinler_usage_api::LARGEST_UNITS;
use serde_json::Value;

/// The variable with the limits: a JSON map from a workspace to its units a month.
pub(crate) const SETTING: &str = "PINLER_METERED_RUN_LIMITS";

const INVALID: &str = "Invalid PINLER_METERED_RUN_LIMITS.";
const INVALID_ENTRY: &str = "Invalid PINLER_METERED_RUN_LIMITS entry.";

/// Stands for every workspace without a limit of its own.
const EVERY: &str = "*";

/// The units a workspace may use in a month, by its name or its id.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Limits(BTreeMap<String, u64>);

impl Limits {
    /// The limits in these values, or the sentence that stops the start.
    pub(crate) fn of(env: &DeclaredEnv) -> Result<Self, String> {
        match env.get(SETTING) {
            None | Some("") => Ok(Self::default()),
            Some(text) => Self::read(text),
        }
    }

    fn read(text: &str) -> Result<Self, String> {
        let Ok(Value::Object(entries)) = serde_json::from_str(text) else {
            return Err(INVALID.to_owned());
        };
        let mut limits = BTreeMap::new();
        for (workspace, limit) in entries {
            let is_known = workspace == EVERY || WorkspaceName::parse(&workspace).is_ok();
            match units(&limit) {
                Some(limit) if is_known => limits.insert(workspace, limit),
                _ => return Err(INVALID_ENTRY.to_owned()),
            };
        }
        Ok(Self(limits))
    }

    /// The limit of a workspace: its own, else the one for every workspace, else none.
    pub(crate) fn limit(&self, workspace: &Workspace) -> Option<u64> {
        let by_name = self.0.get(workspace.name.as_str());
        let own = by_name.or_else(|| self.0.get(&workspace.id.to_string()));
        own.or_else(|| self.0.get(EVERY)).copied()
    }
}

/// A whole number of units a month can hold. JSON may write it with a fraction of zero, as `5.0`.
fn units(limit: &Value) -> Option<u64> {
    let whole = limit.as_u64().or_else(|| {
        let written = limit.as_f64().filter(|number| number.fract() == 0.0)?;
        format!("{:.0}", written.abs())
            .parse()
            .ok()
            .filter(|_| written >= 0.0)
    });
    whole.filter(|units| *units <= LARGEST_UNITS)
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use ever_pinler_core::env::{Env, EnvVar};
    use ever_pinler_test_utils::two_workspaces;

    use super::*;

    fn read(value: &str) -> Result<Limits, String> {
        let values = HashMap::from([(SETTING.to_owned(), value.to_owned())]);
        let declared = [EnvVar::optional(SETTING, "The limits.")];
        let env = Env::from_source(values).declared(&declared);
        Limits::of(&env.expect("the variable may be absent"))
    }

    #[test]
    fn a_workspace_has_its_own_limit_else_the_one_for_every_workspace() {
        let [acme, birch] = two_workspaces();
        let limits = read(r#"{"*":100,"acme":0}"#).expect("limits");
        assert_eq!(
            (limits.limit(&acme), limits.limit(&birch)),
            (Some(0), Some(100))
        );
        let by_id = read(&format!(r#"{{"{}":5.0}}"#, birch.id)).expect("limits");
        assert_eq!((by_id.limit(&acme), by_id.limit(&birch)), (None, Some(5)));
    }

    #[test]
    fn nothing_set_limits_nothing() {
        assert_eq!(read(""), Ok(Limits::default()));
        assert_eq!(read("{}"), Ok(Limits::default()));
    }

    #[test]
    fn what_is_no_map_of_whole_numbers_stops_the_start_with_the_old_sentence() {
        for value in ["acme=5", "[5]", "5", "null", "\"acme\""] {
            assert_eq!(read(value), Err(INVALID.to_owned()), "{value}");
        }
        let entries = [
            r#"{"Acme Corp":5}"#,
            r#"{"":5}"#,
            r#"{"acme":-1}"#,
            r#"{"acme":-1.0}"#,
            r#"{"acme":1.5}"#,
            r#"{"acme":"5"}"#,
            r#"{"acme":null}"#,
            r#"{"acme":2147483647}"#,
        ];
        for value in entries {
            assert_eq!(read(value), Err(INVALID_ENTRY.to_owned()), "{value}");
        }
        assert!(read(r#"{"acme":2147483646}"#).is_ok());
    }
}

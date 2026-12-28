// SPDX-License-Identifier: Apache-2.0
//! Where each person of a series stands.

use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_core::id::ContactId;
use ever_pinler_core::record::RecordRef;
use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use super::mails::StepId;

/// How many people a page has at most.
pub const MAX_SERIES_PAGE: u32 = 200;

/// The people of a series to read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PageOfSeries {
    /// The project.
    pub project: ProjectId,
    /// The record the series belongs to.
    pub record: RecordRef,
    /// The last person of the page before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<ContactId>,
    /// How many, at most [`MAX_SERIES_PAGE`].
    pub limit: u32,
}

impl PageOfSeries {
    /// Refuses a page of none or of too many. Whoever implements [`AutomationSeries`](crate::AutomationSeries) asks this first.
    pub fn check(&self) -> Answer<()> {
        if (1..=MAX_SERIES_PAGE).contains(&self.limit) {
            return Ok(());
        }
        let limit = self.limit;
        let log = format!("a page of {limit} people, and 1 to {MAX_SERIES_PAGE} are given");
        Err(CallError::permanent("wrong_limit", log))
    }
}

/// One person of a series.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SeriesPerson {
    /// Who.
    pub contact: ContactId,
    /// Where they stand.
    pub stands: PersonStands,
}

/// Where somebody stands in a series.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum PersonStands {
    /// They did not come in.
    NotIn {
        /// A stable word for programs, such as `merged`.
        code: String,
    },
    /// They wait for this mail.
    WaitsFor {
        /// The mail.
        step: StepId,
        /// When it goes to them at the earliest.
        #[serde(with = "time::serde::rfc3339")]
        #[schemars(with = "String", extend("format" = "date-time"))]
        at: OffsetDateTime,
    },
    /// This mail is queued for them, or the mail service has it.
    OnItsWay {
        /// The mail.
        step: StepId,
    },
    /// They reached the end.
    Finished {
        /// When.
        #[serde(with = "time::serde::rfc3339")]
        #[schemars(with = "String", extend("format" = "date-time"))]
        at: OffsetDateTime,
    },
    /// They left before the end.
    Left {
        /// Why, such as `answered`, or `stopped` when somebody ended the series.
        code: String,
        /// When.
        #[serde(with = "time::serde::rfc3339")]
        #[schemars(with = "String", extend("format" = "date-time"))]
        at: OffsetDateTime,
    },
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::name::ModuleId;
    use ever_pinler_core::record::RecordKind;
    use serde_json::json;
    use time::macros::datetime;
    use uuid::Uuid;

    use super::*;

    #[test]
    fn a_page_has_one_person_at_least() {
        let kind = RecordKind::from_static("row");
        let record = RecordRef::new(ModuleId::from_static("sample"), kind, Uuid::nil());
        let page = |limit| PageOfSeries {
            project: ProjectId(Uuid::nil()),
            record: record.clone(),
            after: None,
            limit,
        };
        for limit in [1, MAX_SERIES_PAGE] {
            assert_eq!(page(limit).check(), Ok(()));
        }
        for limit in [0, MAX_SERIES_PAGE + 1] {
            let mistake = page(limit).check().expect_err("no such page");
            assert_eq!(mistake.code, "wrong_limit");
        }
    }

    #[test]
    fn where_a_person_stands_has_a_json_form() {
        let step = StepId::parse("a1").expect("an id");
        let at = datetime!(2026-03-02 09:00 UTC);
        let code = || "answered".to_owned();
        let table = [
            (
                PersonStands::NotIn { code: code() },
                json!({ "not-in": { "code": "answered" } }),
            ),
            (
                PersonStands::WaitsFor {
                    step: step.clone(),
                    at,
                },
                json!({ "waits-for": { "step": "a1", "at": "2026-03-02T09:00:00Z" } }),
            ),
            (
                PersonStands::OnItsWay { step },
                json!({ "on-its-way": { "step": "a1" } }),
            ),
            (
                PersonStands::Left { code: code(), at },
                json!({ "left": { "code": "answered", "at": "2026-03-02T09:00:00Z" } }),
            ),
        ];
        for (stands, json) in table {
            assert_eq!(serde_json::to_value(&stands).expect("JSON"), json);
            let back: PersonStands = serde_json::from_value(json).expect("the same");
            assert_eq!(back, stands);
        }
    }
}

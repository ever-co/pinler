// SPDX-License-Identifier: Apache-2.0
//! What the module `templates` tells the others.

use ever_pinler_approvals_api::Fingerprint;
use ever_pinler_core::name::EventType;
use ever_pinler_events_api::{Audience, Event};
use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::brand::BrandId;
use crate::version::{TemplateId, VersionId};

/// A person said yes to a version. What waits for it may go on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct TemplateApproved {
    /// The template.
    pub template_id: TemplateId,
    /// Its project.
    pub project_id: ProjectId,
    /// The version.
    pub version_id: VersionId,
    /// The number of the version in its language.
    pub number: u32,
}

impl Event for TemplateApproved {
    const TYPE: EventType = EventType::from_static("templates.version.approved.v1");
    const DESCRIPTION: &'static str = "A person approved a version of a text.";
    const AUDIENCES: &'static [Audience] = &[Audience::Parts];

    fn record(&self) -> Option<Uuid> {
        Some(self.template_id.uuid())
    }
}

/// Somebody saved another state of the brand kit. Texts and senders that have a yes keep the state of the day of that yes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct BrandChanged {
    /// The project.
    pub project_id: ProjectId,
    /// The new state.
    pub brand_id: BrandId,
    /// Its number.
    pub number: u32,
    /// The mark of its values.
    #[schemars(with = "String", extend("x-public" = "a mark tells nothing of the values it was made of"))]
    pub mark: Fingerprint,
}

impl Event for BrandChanged {
    const TYPE: EventType = EventType::from_static("templates.brand.changed.v1");
    const DESCRIPTION: &'static str =
        "Somebody changed how a project looks or who stands behind it.";
    const AUDIENCES: &'static [Audience] = &[Audience::Parts];

    fn record(&self) -> Option<Uuid> {
        Some(self.project_id.uuid())
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_events_api::{EventDecl, personal_data};
    use serde_json::json;

    use super::*;

    #[test]
    fn the_event_holds_ids_and_a_number() {
        let declared = EventDecl::of::<TemplateApproved>();
        assert_eq!(personal_data(&declared), [] as [String; 0]);
        let id = Uuid::nil();
        let approved = TemplateApproved {
            template_id: TemplateId(id),
            project_id: ProjectId(id),
            version_id: VersionId(id),
            number: 5,
        };
        let expected = json!({ "templateId": id, "projectId": id, "versionId": id, "number": 5 });
        assert_eq!(serde_json::to_value(&approved).expect("JSON"), expected);
        assert_eq!(approved.record(), Some(id));
    }

    #[test]
    fn a_changed_brand_is_told_by_its_mark_and_without_a_text() {
        let declared = EventDecl::of::<BrandChanged>();
        assert_eq!(personal_data(&declared), [] as [String; 0]);
        let id = Uuid::nil();
        let digits = "a".repeat(64);
        let changed = BrandChanged {
            project_id: ProjectId(id),
            brand_id: BrandId(id),
            number: 2,
            mark: Fingerprint::parse(digits.as_str()).expect("a mark"),
        };
        let expected = json!({ "projectId": id, "brandId": id, "number": 2, "mark": digits });
        assert_eq!(serde_json::to_value(&changed).expect("JSON"), expected);
        assert_eq!(changed.record(), Some(id));
    }
}

// SPDX-License-Identifier: Apache-2.0
//! What the operations take and answer.
use ever_pinler_projects_api::{NewProject, Project, TimeZone};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

/// A project to make.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ProjectInput {
    /// What people call it.
    #[schema(min_length = 1, max_length = 160, extensions(("x-trim" = json!(true))))]
    name: String,
    /// The host name of the site, without a scheme and a path.
    #[schema(format = "hostname", extensions(("x-trim" = json!(true))))]
    domain: String,
    /// The country it is measured in.
    #[schema(nullable = false, pattern = "^[A-Z]{2}$", default = "US")]
    market: Option<String>,
    /// The language it is measured in.
    #[schema(nullable = false, pattern = "^[a-z]{2,3}(-[A-Z]{2})?$", default = "en")]
    language: Option<String>,
}

impl From<ProjectInput> for NewProject {
    fn from(input: ProjectInput) -> Self {
        Self {
            name: input.name,
            domain: input.domain,
            market: input.market,
            language: input.language,
        }
    }
}

/// Another name for a project.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ProjectNameInput {
    /// What people call it from now on.
    #[schema(min_length = 1, max_length = 160, extensions(("x-trim" = json!(true))))]
    pub(crate) name: String,
}

/// The name somebody just gave a project, and the one before it.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct RenamedProject {
    pub(crate) name: String,
    /// What people called it until now. Giving it again takes this change back.
    pub(crate) before: String,
}

/// The time zone to go by.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = ProjectTimeZoneInput)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct TimeZoneInput {
    /// Its name in the IANA list, such as `Europe/Berlin`. Null takes the choice back, and the project goes by UTC.
    #[schema(required = true, min_length = 1, max_length = 64)]
    pub(crate) time_zone: Option<String>,
}

/// The time zone a project goes by.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = ProjectTimeZone)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TimeZoneView {
    /// Its name in the IANA list. `UTC` when nobody chose one.
    time_zone: String,
    /// Whether somebody chose it.
    is_chosen: bool,
}

/// The time zone somebody just chose, and the one before it.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = ChosenProjectTimeZone)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ChosenTimeZoneView {
    /// Its name in the IANA list. `UTC` when the choice was taken back.
    time_zone: String,
    /// Whether somebody chose it.
    is_chosen: bool,
    /// What the project went by until now, `UTC` when nobody had chosen one. Choosing it again takes this change back.
    before: String,
}

impl ChosenTimeZoneView {
    pub(crate) fn of(now: TimeZone, before: TimeZone) -> Self {
        Self {
            time_zone: now.name,
            is_chosen: now.is_chosen,
            before: before.name,
        }
    }
}

impl From<TimeZone> for TimeZoneView {
    fn from(zone: TimeZone) -> Self {
        Self {
            time_zone: zone.name,
            is_chosen: zone.is_chosen,
        }
    }
}

/// A project.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = Project)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ProjectView {
    id: Uuid,
    name: String,
    domain: String,
    market: String,
    language: String,
    #[serde(with = "ever_pinler_core::moment")]
    created_at: OffsetDateTime,
    /// Names the workspace for the model settings without telling its name. Only where one project is read with the session
    /// of a browser.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false, pattern = "^[a-f0-9]{64}$", read_only)]
    workspace_ref: Option<String>,
}

impl ProjectView {
    /// With the name of the workspace for the model settings.
    pub(crate) fn in_workspace(mut self, reference: String) -> Self {
        self.workspace_ref = Some(reference);
        self
    }
}

impl From<Project> for ProjectView {
    fn from(project: Project) -> Self {
        Self {
            id: project.id.uuid(),
            name: project.name,
            domain: project.domain,
            market: project.market,
            language: project.language,
            created_at: project.created_at,
            workspace_ref: None,
        }
    }
}

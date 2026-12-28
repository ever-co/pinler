// SPDX-License-Identifier: Apache-2.0
//! What runs of `backlinks` and `domain` read of sites.

use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Number;
use time::{Date, OffsetDateTime};

use crate::ids::RunId;

time::serde::format_description!(day, Date, "[year]-[month]-[day]");

/// The newest readings of some sites.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct SiteReadingsAsked {
    /// The project whose runs read them.
    pub project: ProjectId,
    /// The sites: hosts in lower case without `www.`.
    pub sites: Vec<String>,
    /// As they stood at this moment: only runs stored then or before. Nothing for now.
    #[serde(
        default,
        with = "time::serde::rfc3339::option",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(with = "Option<String>", extend("format" = "date-time"))]
    pub until: Option<OffsetDateTime>,
    /// The project's own site. A run typed without a target counts for it; without this, such a run counts for no site.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub own_site: Option<String>,
}

/// One number a run read.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct SiteReading {
    /// The number, as the supplier wrote it.
    pub value: Number,
    /// The day, in UTC, the run was stored.
    #[serde(with = "day")]
    #[schemars(with = "String", extend("format" = "date"))]
    pub read_at: Date,
    /// The run.
    pub run: RunId,
}

/// The newest readings of one site. Per operation and target as typed only the newest run counts, then per site the
/// newest of those that has a number.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct SiteReadings {
    /// The site, as asked.
    pub site: String,
    /// The referring domains of a run of `backlinks`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub referring_domains: Option<SiteReading>,
    /// The monthly visits of a run of `domain`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub monthly_visits: Option<SiteReading>,
}

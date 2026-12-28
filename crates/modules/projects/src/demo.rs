// SPDX-License-Identifier: Apache-2.0
//! The projects each role of the public demo finds in its workspace.

use ever_pinler_auth::settings::DEMO_ROLES;
use ever_pinler_core::principal::Workspace;
use ever_pinler_db::Txn;
use ever_pinler_module_api::{ModuleContext, PlanError};
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use time::Duration;

use crate::tables::{index, project};

/// How long before the fill the first project of a role was made, which dates the research of the demo.
const SPAN: Duration = Duration::days(56);

/// Every project of the demo is in English, for the US market.
const MARKET: &str = "US";
const LANGUAGE: &str = "en";

/// One project of the demo: its name and the host name of its invented site.
struct DemoProject(&'static str, &'static str);

const MARKETING_LEAD: [DemoProject; 1] = [DemoProject("Trailhead Gear", "trailhead-gear.example")];

/// The agency's own site, then the sites of its clients.
const AGENCY_STRATEGIST: [DemoProject; 4] = [
    DemoProject("Northbeam Digital", "northbeam-digital.example"),
    DemoProject("Harbor Dental Studio", "harbor-dental.example"),
    DemoProject("Copperline Coffee Roasters", "copperline-coffee.example"),
    DemoProject("Kestrel Cycles", "kestrel-cycles.example"),
];

const FOUNDER: [DemoProject; 1] = [DemoProject("Tidepool", "tidepool.example")];

/// The projects of a role, in the order they are made.
fn projects_of(role: &str) -> &'static [DemoProject] {
    match role {
        "marketing-lead" => &MARKETING_LEAD,
        "agency-strategist" => &AGENCY_STRATEGIST,
        "founder" => &FOUNDER,
        _ => &[],
    }
}

/// Makes the projects of the role whose workspace this is, with new ids. Each project after the first is made a
/// minute after the one before it. A workspace of no role gets none.
pub(crate) async fn fill(
    cx: &ModuleContext,
    txn: &Txn,
    workspace: &Workspace,
) -> Result<(), PlanError> {
    let role = DEMO_ROLES
        .iter()
        .find(|role| role.workspace == workspace.name);
    let Some(role) = role else {
        return Ok(());
    };
    let first = cx.now() - SPAN;
    let of_workspace = workspace.id.uuid();
    for (minutes, DemoProject(name, domain)) in (0..).zip(projects_of(role.id)) {
        let id = cx.ids().next();
        let row = project::ActiveModel {
            id: Set(id),
            workspace_id: Set(of_workspace),
            name: Set((*name).to_owned()),
            domain: Set((*domain).to_owned()),
            market: Set(MARKET.to_owned()),
            language: Set(LANGUAGE.to_owned()),
            created_at: Set(first + Duration::minutes(minutes)),
            time_zone: Set(None),
        };
        row.insert(txn.conn()).await?;
        let line = index::ActiveModel {
            project_id: Set(id),
            workspace_id: Set(of_workspace),
            look_again_at: Set(None),
        };
        line.insert(txn.conn()).await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;

// SPDX-License-Identifier: Apache-2.0
//! The seven operations: the channels a project may use, its rules, and its alerts.

mod alerts;
mod input;
mod rules;
mod tools;
mod views;

use std::sync::Arc;

use axum::Extension;
use ever_pinler_core::access::AccessRule;
use ever_pinler_core::principal::Principal;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::TenantTxn;
use ever_pinler_http::{ApiResult, ModuleRouter, OperationPolicy, routes};
use ever_pinler_module_api::{AlertKinds, ModuleContext};
use ever_pinler_projects_api::{ProjectId, Projects};
use utoipa::openapi::RefOr;
use utoipa::openapi::schema::{ObjectBuilder, Schema, Type};
use utoipa_axum::router::UtoipaMethodRouter;
use uuid::Uuid;

/// The sentence of a channel the workspace may not use.
pub(crate) const UNAVAILABLE: &str = "This alert sink is unavailable.";

/// Every member reads, viewers and visitors too; a viewer changes nothing. No integration key, as before.
pub(crate) fn router(kinds: &AlertKinds) -> ModuleRouter<ModuleContext> {
    let people = AccessRule::signed_in().browser_too();
    let policy = |tool| OperationPolicy::new(people.clone(), tool);
    let build = Build {
        kinds: Arc::new(kinds.clone()),
        listed: kinds_schema(kinds),
    };
    let named = |route| build.route(route);
    ModuleRouter::new()
        .route(
            named(routes!(rules::list_alert_sinks)),
            policy(tools::list_alert_sinks()),
        )
        .route(
            named(routes!(rules::list_alert_rules)),
            policy(tools::list_alert_rules()),
        )
        .route(
            named(routes!(rules::create_alert_rule)),
            policy(tools::create_alert_rule()),
        )
        .route(
            named(routes!(rules::set_alert_rule_state)),
            policy(tools::set_alert_rule_state()),
        )
        .route(
            named(routes!(alerts::list_research_alerts)),
            policy(tools::list_research_alerts()),
        )
        .route(
            named(routes!(alerts::mark_research_alert_read)),
            policy(tools::mark_research_alert_read()),
        )
        .route(
            named(routes!(alerts::retry_alert_delivery)),
            policy(tools::retry_alert_delivery()),
        )
}

/// The kinds of the build, for the handlers and for the document.
struct Build {
    kinds: Arc<AlertKinds>,
    listed: RefOr<Schema>,
}

impl Build {
    /// The same route, with the kinds of the build in place of the open text its types declare, and handed to its
    /// handler.
    fn route(&self, route: UtoipaMethodRouter<ModuleContext>) -> UtoipaMethodRouter<ModuleContext> {
        let (mut schemas, paths, handler) = route;
        for (name, schema) in &mut schemas {
            if name == views::TRIGGER {
                schema.clone_from(&self.listed);
            }
        }
        let handler = handler.layer(Extension(Arc::clone(&self.kinds)));
        (schemas, paths, handler)
    }
}

/// The kinds of the build as the API document lists them, in the order of their modules.
fn kinds_schema(kinds: &AlertKinds) -> RefOr<Schema> {
    let names: Vec<String> = kinds.names().iter().map(ToString::to_string).collect();
    let described = kinds
        .all()
        .iter()
        .map(|one| format!("{}: {}.", one.decl.kind, one.decl.title))
        .collect::<Vec<_>>()
        .join(" ");
    let schema = ObjectBuilder::new()
        .schema_type(Type::String)
        .enum_values(Some(names))
        .description(Some(described));
    RefOr::T(Schema::Object(schema.build()))
}

/// A project of the caller's workspace, with a transaction in that workspace.
pub(crate) struct Opened {
    pub(crate) txn: TenantTxn,
    pub(crate) project: Uuid,
}

/// Finds the project in the caller's workspace, or answers as the projects module does when it is not there.
pub(crate) async fn open(cx: &ModuleContext, caller: &Principal, id: Uuid) -> ApiResult<Opened> {
    let scope = TenantScope::of(caller);
    let projects = cx.service::<dyn Projects>(&scope).await?;
    let call = cx.call(&caller.workspace);
    projects.find(&call, ProjectId::from(id)).await??;
    let txn = cx.txn(&scope).await?;
    Ok(Opened { txn, project: id })
}

/// The refusal of a channel the workspace may not use.
pub(crate) fn unavailable() -> Problem {
    Problem::bad_request(UNAVAILABLE)
}

#[cfg(test)]
pub(crate) mod tests;

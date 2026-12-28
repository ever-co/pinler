// SPDX-License-Identifier: Apache-2.0
//! Where an alert goes. Every project has its inbox; a channel outside of Pinler is a plugin of the build that the
//! operator lists in `PINLER_ALERT_SINK_MODULES` and grants to a workspace in `PINLER_ALERT_SINK_GRANTS`.

use std::sync::Arc;

use ever_pinler_alert_sink_api::{AlertSink, SinkAbout};
use ever_pinler_core::contract::Nothing;
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_module_api::{ModuleContext, Unavailable};
use serde::Serialize;
use utoipa::ToSchema;
use utoipa::openapi::schema::{Object, ObjectBuilder, Type};
use uuid::Uuid;

use crate::settings::{MODULES, Settings};

/// The inbox of a project, where an alert is delivered the moment it is raised.
pub(crate) const INBOX: &str = "inbox";

/// The only version of the alert a channel receives.
const VERSION: u8 = 1;
/// What a channel does.
const CAPABILITY: &str = "receive-research-alert";

/// A place an alert can go.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = AlertSink)]
pub(crate) struct AlertSinkView {
    pub(crate) id: String,
    pub(crate) name: String,
    /// Receives the versioned alert event outside inbox storage.
    pub(crate) external: bool,
    #[schema(schema_with = only_version)]
    pub(crate) version: u8,
    #[schema(schema_with = only_capability)]
    pub(crate) capability: String,
}

fn only_version() -> Object {
    let number = ObjectBuilder::new().schema_type(Type::Integer);
    number.enum_values(Some([VERSION])).build()
}

fn only_capability() -> Object {
    let text = ObjectBuilder::new().schema_type(Type::String);
    text.enum_values(Some([CAPABILITY])).build()
}

impl AlertSinkView {
    fn inbox() -> Self {
        Self {
            id: INBOX.to_owned(),
            name: "Project inbox".to_owned(),
            external: false,
            version: VERSION,
            capability: CAPABILITY.to_owned(),
        }
    }

    fn outside(about: &SinkAbout) -> Self {
        Self {
            id: about.id.clone(),
            name: about.name.clone(),
            external: true,
            version: VERSION,
            capability: CAPABILITY.to_owned(),
        }
    }
}

/// A channel outside of Pinler, with the plugin that delivers to it.
pub(crate) struct Outside {
    pub(crate) about: SinkAbout,
    pub(crate) sink: Arc<dyn AlertSink>,
}

/// The channels outside of Pinler a workspace may use, in the order of the list: listed, granted, and in the build. An
/// error says what could not be asked, for the log; it may work the next time.
pub(crate) async fn granted(cx: &ModuleContext, workspace: Uuid) -> Result<Vec<Outside>, String> {
    let settings = Settings::of(cx.env()).map_err(|problems| problems.join(" "))?;
    if settings.grants_nothing() {
        return Ok(Vec::new());
    }
    let named = cx.workspaces().get(WorkspaceId(workspace)).await;
    let named = named.map_err(|error| format!("the workspace cannot be read: {error}"))?;
    let Some(workspace) = named else {
        return Ok(Vec::new());
    };
    let wanted = settings.granted(&workspace);
    if wanted.is_empty() {
        return Ok(Vec::new());
    }
    let mut found = built(cx).await?;
    let mut channels = Vec::new();
    for id in wanted {
        if let Some(place) = found.iter().position(|one| one.about.id == id) {
            channels.push(found.swap_remove(place));
        }
    }
    Ok(channels)
}

/// Every channel outside of Pinler in the build.
async fn built(cx: &ModuleContext) -> Result<Vec<Outside>, String> {
    let built = match cx.installation_contributions::<dyn AlertSink>().await {
        Ok(built) => built.working,
        Err(Unavailable::NotInstalled) => Vec::new(),
        Err(why) => {
            return Err(format!(
                "the alert channels of the build cannot be found: {why}"
            ));
        }
    };
    let call = cx.installation_call();
    let mut found = Vec::new();
    for contribution in built {
        let about = contribution.contract.about(&call, Nothing {}).await;
        let about = about.map_err(|error| {
            format!(
                "{} did not say which channel it is: {}",
                contribution.part, error.log
            )
        })?;
        found.push(Outside {
            about,
            sink: contribution.contract,
        });
    }
    Ok(found)
}

/// Why a channel the operator listed cannot deliver, one sentence each: it is not in this build, or its own settings do
/// not hold. Nothing is sent to find out.
pub(crate) async fn start_problems(cx: &ModuleContext) -> Vec<String> {
    let Ok(settings) = Settings::of(cx.env()) else {
        return Vec::new();
    };
    if settings.listed.is_empty() {
        return Vec::new();
    }
    let found = match built(cx).await {
        Ok(found) => found,
        Err(why) => return vec![why],
    };
    let call = cx.installation_call();
    let mut problems = Vec::new();
    for id in &settings.listed {
        let Some(channel) = found.iter().find(|one| one.about.id == *id) else {
            problems.push(format!(
                "{MODULES} lists the channel {id}, which this build does not have."
            ));
            continue;
        };
        if let Err(error) = channel.sink.check_settings(&call, Nothing {}).await {
            problems.push(error.person.unwrap_or(error.log));
        }
    }
    problems
}

/// The channels a project of a workspace may use, the inbox first.
pub(crate) async fn of_workspace(
    cx: &ModuleContext,
    workspace: Uuid,
) -> Result<Vec<AlertSinkView>, String> {
    let outside = granted(cx, workspace).await?;
    let views = outside
        .iter()
        .map(|channel| AlertSinkView::outside(&channel.about));
    Ok(std::iter::once(AlertSinkView::inbox())
        .chain(views)
        .collect())
}

/// Whether a project of the workspace may send its alerts there.
pub(crate) async fn is_usable(
    cx: &ModuleContext,
    workspace: Uuid,
    channel: &str,
) -> Result<bool, String> {
    if channel == INBOX {
        return Ok(true);
    }
    Ok(outside(cx, workspace, channel).await?.is_some())
}

/// The plugin of a channel outside of Pinler the workspace may use, which a delivery goes to.
pub(crate) async fn outside(
    cx: &ModuleContext,
    workspace: Uuid,
    channel: &str,
) -> Result<Option<Arc<dyn AlertSink>>, String> {
    let channels = granted(cx, workspace).await?;
    let found = channels.into_iter().find(|one| one.about.id == channel);
    Ok(found.map(|one| one.sink))
}

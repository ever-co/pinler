// SPDX-License-Identifier: Apache-2.0
//! Reaching the plugin of a source with the account the workspace connected, and what stands in the way.

use std::sync::Arc;

use ever_pinler_core::name::PartId;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_module_api::{ModuleContext, Unavailable};
use ever_pinler_site_source_api::SiteSource;
use uuid::Uuid;

/// Why the plugin of a source cannot be called.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Unreachable {
    /// No plugin of this id is installed, or it fills no source.
    NotInstalled,
    /// The workspace switched it off.
    SwitchedOff,
    /// The workspace has no account for it.
    NotConnected,
    /// It could not be built now; a later try may work.
    Failed(String),
}

impl Unreachable {
    /// What a person reads about it.
    pub(crate) const fn sentence(&self) -> &'static str {
        match self {
            Self::NotInstalled => "This source is not installed any more.",
            Self::SwitchedOff => "This source is switched off for the workspace.",
            Self::NotConnected => {
                "The account of this source is not connected any more. Connect it again."
            }
            Self::Failed(_) => "The source could not be reached. Try again later.",
        }
    }
}

/// The source of this plugin with an account of the workspace: one it saved beside its first, or the first.
pub(crate) async fn source(
    cx: &ModuleContext,
    scope: &TenantScope,
    plugin: &str,
    account: Option<Uuid>,
) -> Result<Arc<dyn SiteSource>, Unreachable> {
    let Ok(part) = PartId::parse(plugin.to_owned()) else {
        return Err(Unreachable::NotInstalled);
    };
    cx.connected_as::<dyn SiteSource>(scope, &part, account)
        .await
        .map_err(|unavailable| match unavailable {
            Unavailable::NotInstalled => Unreachable::NotInstalled,
            Unavailable::SwitchedOff => Unreachable::SwitchedOff,
            Unavailable::NotConnected => Unreachable::NotConnected,
            Unavailable::Failed(why) => Unreachable::Failed(why),
        })
}

// SPDX-License-Identifier: Apache-2.0
//! The ways into destinations: which plugin serves one for a workspace, and how it is put to work.
//!
//! A plugin that is off, or missing in this installation, is no error. Placing an entry, handing it over and looking
//! after it then go on with the library's own method, which sends nothing: only the sending is gone, and the person
//! reads why.

use std::sync::Arc;

use ever_pinler_core::contract::{Answer, Call, Nothing};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_destination_api::{
    CheckAsked, DestinationMethod, Handoff, HandoffAsked, Method, PreparedChange, Receipt,
    ReceiptAsked, Refused, SendAsked, Standing, Talk, TargetAsked, TargetRead, is_served,
};
use ever_pinler_destinations::methods::{REGISTRY_URL, known};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_source_control_api::SourceClient;

use crate::approval::Approval;
use crate::build::Readers;
use crate::outside::{Host, Known, Outside};

const SWITCHED_OFF: &str = "Sending through GitHub is switched off for this workspace. Send this entry from your agent or by hand.";
const NOT_INSTALLED: &str = "This installation has no plugin that sends through GitHub. Send this entry from your agent or by hand.";
const NOT_STARTED: &str = "The plugin that sends through GitHub could not be started. Send this entry from your agent or by hand.";

/// A way in with the plugin that serves it, or the library's own method.
pub(crate) struct WayIn {
    method: Arc<dyn DestinationMethod>,
    /// The manifest of the plugin. The library's own method has none.
    manifest: Option<Arc<Manifest>>,
}

/// Who serves a way in for a workspace.
enum Served {
    By(WayIn),
    SwitchedOff,
    NotStarted,
    ByNobody,
}

/// The first plugin that offers the way in and is on. The manifest says what a plugin serves, so one that is off is
/// known without a call.
async fn served(cx: &ModuleContext, scope: &TenantScope, method: Method) -> Served {
    let states = cx.plugins::<dyn DestinationMethod>(scope).await;
    let mut serving = states.unwrap_or_default();
    serving.retain(|state| is_served(&state.manifest, method));
    if serving.is_empty() {
        return Served::ByNobody;
    }
    let Some(state) = serving.into_iter().find(|state| state.on) else {
        return Served::SwitchedOff;
    };
    let Ok(found) = cx.contributions::<dyn DestinationMethod>(scope).await else {
        return Served::NotStarted;
    };
    let mut working = found.working.into_iter();
    let plugin = working.find(|one| one.part == state.manifest.id);
    plugin.map_or(Served::NotStarted, |plugin| {
        Served::By(WayIn {
            method: plugin.contract,
            manifest: Some(state.manifest),
        })
    })
}

/// The way in for everything but the sending, or nothing for a destination that takes no entries.
pub(crate) async fn way_in(
    cx: &ModuleContext,
    scope: &TenantScope,
    method: Method,
) -> Option<WayIn> {
    if let Served::By(way) = served(cx, scope, method).await {
        return Some(way);
    }
    let registry = cx.env().get(REGISTRY_URL).unwrap_or_default();
    known(method, registry).map(|method| WayIn {
        method,
        manifest: None,
    })
}

/// The way in that sends, or the sentence that says why Pinler does not send now.
pub(crate) async fn sender(
    cx: &ModuleContext,
    scope: &TenantScope,
    call: &Call,
    method: Method,
) -> Result<WayIn, &'static str> {
    match served(cx, scope, method).await {
        Served::By(way) => match way.method.describe(call, Nothing {}).await {
            Ok(served) if served.sends.contains(&method) => Ok(way),
            Ok(_) => Err(NOT_INSTALLED),
            Err(_) => Err(NOT_STARTED),
        },
        Served::SwitchedOff => Err(SWITCHED_OFF),
        Served::NotStarted => Err(NOT_STARTED),
        Served::ByNobody => Err(NOT_INSTALLED),
    }
}

impl WayIn {
    fn reading<'a>(&'a self, readers: &'a Readers<'a>) -> Outside<'a> {
        Outside {
            call: &readers.call,
            manifest: self.manifest.as_deref(),
            env: readers.cx.env(),
            outbound: &readers.outbound,
            host: Host::Reading(readers),
            approval: None,
            known: Known::default(),
        }
    }

    pub(crate) async fn read_target(
        &self,
        readers: &Readers<'_>,
        asked: &TargetAsked,
    ) -> Answer<TargetRead> {
        let outside = self.reading(readers);
        let talk = Talk::new(&*self.method, &readers.call, &outside);
        talk.read_target(asked).await
    }

    pub(crate) async fn check(
        &self,
        readers: &Readers<'_>,
        asked: &CheckAsked,
    ) -> Answer<Standing> {
        let outside = self.reading(readers);
        let talk = Talk::new(&*self.method, &readers.call, &outside);
        talk.check(asked).await
    }

    pub(crate) async fn receipt(
        &self,
        call: &Call,
        asked: ReceiptAsked,
    ) -> Answer<Result<Receipt, Refused>> {
        self.method.receipt(call, asked).await
    }

    pub(crate) async fn handoff(&self, call: &Call, change: &PreparedChange) -> Answer<Handoff> {
        let change = change.clone();
        self.method.handoff(call, HandoffAsked { change }).await
    }

    /// What an earlier try of the same send opened. It only looks.
    pub(crate) async fn find_sent(
        &self,
        readers: &Readers<'_>,
        client: &SourceClient,
        asked: &SendAsked,
    ) -> Answer<Option<Receipt>> {
        let outside = Outside {
            host: Host::Sending(client),
            ..self.reading(readers)
        };
        let talk = Talk::new(&*self.method, &readers.call, &outside);
        talk.find_sent(asked).await
    }

    /// Sends the entry, and lets through what the approval covers.
    pub(crate) async fn send(
        &self,
        readers: &Readers<'_>,
        client: &SourceClient,
        approval: Approval<'_>,
        asked: &SendAsked,
    ) -> Answer<Receipt> {
        let outside = Outside {
            host: Host::Sending(client),
            approval: Some(approval),
            ..self.reading(readers)
        };
        let talk = Talk::new(&*self.method, &readers.call, &outside);
        talk.send(asked).await
    }
}

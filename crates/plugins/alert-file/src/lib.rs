// SPDX-License-Identifier: Apache-2.0
//! Alerts as receipts in a folder.
//!
//! The channel `local-file` writes each alert, as the bytes of its event and a line end, to
//! `<project>/<alert>.json` in the folder of `PINLER_ALERT_FILE_DIR`. A receipt is there whole or not at all, only the
//! account of the server may read it, and none is ever replaced: the same alert again finds its receipt and is
//! delivered, and an alert that carries the id of another one is refused. The disk has to know hard links. A setting
//! that names no absolute folder stops the start. The folder itself is looked at with each alert, as before, so a disk
//! that is mounted late keeps no server from starting.

use std::path::Path;
use std::sync::Arc;

use ever_pinler_alert_sink_api::failure::codes;
use ever_pinler_alert_sink_api::{AlertDelivery, AlertSink, Receipt, SinkAbout};
use ever_pinler_core::async_trait;
use ever_pinler_core::capability::Capability;
use ever_pinler_core::contract::{Answer, Call, CallError, Failure, Nothing};
use ever_pinler_core::env::EnvVar;
use ever_pinler_core::name::PluginId;
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::host::{Folder, HostHandle};
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::plugin::{Plugin, Registrar};

/// The folder of the receipts.
pub const FILE_DIR: &str = "PINLER_ALERT_FILE_DIR";

/// The id rules give the channel.
pub const ID: &str = "local-file";

const NO_FOLDER: &str = "An absolute receipt directory and valid event identifiers are required.";

/// The plugin.
#[derive(Debug, Clone, Copy, Default)]
pub struct AlertFile;

#[async_trait]
impl Plugin for AlertFile {
    fn manifest(&self) -> Manifest {
        Manifest::plugin(
            PluginId::from_static("ever.alerts.file"),
            "Alert receipts",
            "Writes each alert of a project as one file into a folder of the server.",
            Version::new(0, 1, 0),
        )
        .provides::<dyn AlertSink>()
        .env(EnvVar::optional(
            FILE_DIR,
            "The absolute folder that keeps a receipt of each research alert, on a disk that knows hard links.",
        ))
        .capability(Capability::Folder(FILE_DIR.to_owned()))
    }

    fn register(&self, registrar: &mut Registrar) {
        registrar.provide::<dyn AlertSink>(|host| Ok(Arc::new(FileSink { host })));
    }
}

struct FileSink {
    host: HostHandle,
}

/// Nothing is written until the operator changes the setting.
fn not_set() -> CallError {
    CallError::halt(codes::SETTINGS, NO_FOLDER).person(NO_FOLDER)
}

impl FileSink {
    /// Whether the setting names an absolute folder. It does not look at the disk.
    fn setting(&self) -> Answer<()> {
        let path = self.host.env().get(FILE_DIR).map(Path::new);
        path.is_some_and(Path::is_absolute)
            .then_some(())
            .ok_or_else(not_set)
    }

    fn folder(&self) -> Answer<&Arc<dyn Folder>> {
        self.setting()?;
        self.host.folder().map_err(|_| not_set())
    }
}

/// Why the receipt was not written, as an answer of a channel. The disk may have room again later; a receipt with other
/// bytes stays what it is.
fn not_written(error: &CallError) -> CallError {
    let log = format!("the receipt was not written: {}", error.log);
    match error.kind {
        Failure::Permanent => CallError::permanent(codes::REFUSED, log),
        Failure::Retry | Failure::Halt => CallError::retry(codes::BUSY, log),
    }
}

#[async_trait]
impl AlertSink for FileSink {
    async fn deliver(&self, call: &Call, delivery: AlertDelivery) -> Answer<Receipt> {
        delivery.check()?;
        let folder = self.folder()?;
        if call.deadline <= self.host.now() {
            let log = "The deadline of the delivery passed.";
            return Err(CallError::retry(codes::DEADLINE_PASSED, log));
        }
        let project = delivery.event.project_id.to_string();
        let name = format!("{}.json", delivery.event.id);
        let receipt = format!("{}\n", delivery.bytes);
        let kept = folder.keep(&project, &name, receipt.as_bytes()).await;
        kept.map(|()| Receipt::default())
            .map_err(|error| not_written(&error))
    }

    async fn about(&self, _: &Call, _: Nothing) -> Answer<SinkAbout> {
        Ok(SinkAbout {
            id: ID.to_owned(),
            name: "Local file receipts".to_owned(),
        })
    }

    async fn check_settings(&self, _: &Call, _: Nothing) -> Answer<Nothing> {
        self.setting().map(|()| Nothing {})
    }
}

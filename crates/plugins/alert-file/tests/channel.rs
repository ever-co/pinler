// SPDX-License-Identifier: Apache-2.0
//! The channel of receipts passes the suite of its contract over a folder in memory, and leaves the receipts the old one
//! left. What the disk itself does is tested where the folder is made, in `crates/plugin-host/src/folder.rs`.
#![expect(
    clippy::expect_used,
    reason = "a test stops at the first thing that is not as it set it up"
)]

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use ever_pinler_alert_sink_api::testing::conformance::{self, Arrived, Bench, OtherEnd, event};
use ever_pinler_alert_sink_api::{AlertDelivery, AlertSink, Receipt};
use ever_pinler_core::clock::FixedClock;
use ever_pinler_core::contract::{Answer, Call, CallError, Failure, Nothing};
use ever_pinler_core::env::Env;
use ever_pinler_core::id::CallId;
use ever_pinler_golden_cases::cases;
use ever_pinler_plugin_alert_file::{AlertFile, FILE_DIR};
use ever_pinler_plugin_api::host::{Folder, HostHandle, OTHER_BYTES, WriteMode};
use ever_pinler_plugin_api::plugin::{Plugin, Registrar, registration_problems};
use ever_pinler_test_utils::{CountedIds, TEST_NOW};
use serde_json::Value;
use time::Duration;

/// An absolute folder on the system the test runs on.
const FOLDER: &str = if cfg!(windows) {
    "C:\\pinler\\alerts"
} else {
    "/srv/pinler/alerts"
};

#[derive(Default)]
struct Disk {
    receipts: BTreeMap<String, String>,
    next: Option<OtherEnd>,
}

/// A folder in memory that keeps receipts as the disk does.
#[derive(Clone, Default)]
struct MadeUpFolder(Arc<Mutex<Disk>>);

impl MadeUpFolder {
    fn disk(&self) -> MutexGuard<'_, Disk> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[async_trait]
impl Folder for MadeUpFolder {
    async fn write(&self, file_name: &str, _: &[u8], _: WriteMode) -> Answer<()> {
        Err(CallError::permanent("not_kept", file_name))
    }

    async fn keep(&self, below: &str, file_name: &str, bytes: &[u8]) -> Answer<()> {
        let mut disk = self.disk();
        match disk.next.take() {
            Some(OtherEnd::Refuse) => return Err(CallError::permanent(OTHER_BYTES, file_name)),
            Some(_) => return Err(CallError::retry("not_written", "the disk is full")),
            None => {}
        }
        let text = String::from_utf8(bytes.to_vec()).expect("a receipt is text");
        let path = format!("{below}/{file_name}");
        let kept = disk.receipts.entry(path).or_insert_with(|| text.clone());
        if *kept == text {
            return Ok(());
        }
        Err(CallError::permanent(OTHER_BYTES, file_name))
    }
}

fn channel(folder: &str, made_up: &MadeUpFolder) -> Arc<dyn AlertSink> {
    let manifest = AlertFile.manifest();
    let source = [(FILE_DIR.to_owned(), folder.to_owned())];
    let env = Env::from_source(HashMap::from(source)).declared(&manifest.env);
    let host = HostHandle::builder(manifest.id, Arc::new(FixedClock::at(TEST_NOW)))
        .env(env.expect("the folder may be missing"))
        .folder(Arc::new(made_up.clone()))
        .build();
    let mut registrar = Registrar::default();
    AlertFile.register(&mut registrar);
    let registration = registrar.into_registrations().remove(0);
    let contract = (registration.factory)(host).expect("the channel");
    contract.get::<dyn AlertSink>().expect("an alert channel")
}

struct FileBench {
    folder: MadeUpFolder,
    sink: Arc<dyn AlertSink>,
}

impl FileBench {
    fn new() -> Self {
        let folder = MadeUpFolder::default();
        let sink = channel(FOLDER, &folder);
        Self { folder, sink }
    }
}

#[async_trait]
impl Bench for FileBench {
    fn sink(&self) -> Arc<dyn AlertSink> {
        Arc::clone(&self.sink)
    }

    fn answer_next(&self, answer: OtherEnd) {
        self.folder.disk().next = Some(answer);
    }

    async fn arrived(&self) -> Vec<Arrived> {
        let receipts = self.folder.disk().receipts.clone().into_iter();
        receipts.map(|(key, text)| Arrived { key, text }).collect()
    }
}

fn call() -> Call {
    Call::new(CallId(CountedIds::nth(0xA1ED)), TEST_NOW + Duration::MINUTE)
}

#[tokio::test]
async fn the_file_channel_keeps_the_rules_of_an_alert_channel() {
    conformance::sink(&FileBench::new()).await;
}

/// The old module on a real disk: a delivery, the same one again, then its id with other bytes.
#[tokio::test]
async fn the_recorded_receipts_are_left_again() {
    let recorded = cases!("alerts/local-file-on-disk");
    let recorded: Value = serde_json::from_str(recorded.text).expect("recorded cases");
    let case = &recorded["cases"][0];
    let events = case["input"][0]["events"].as_array().expect("events");
    let steps = case["output"].as_array().expect("steps");
    assert_eq!((events.len(), steps.len()), (3, 3));
    let bench = FileBench::new();
    for (event, step) in events.iter().zip(steps) {
        let event = serde_json::from_value(event.clone()).expect("an event");
        let delivery = AlertDelivery::of(&event).expect("written");
        let taken = bench.sink.deliver(&call(), delivery).await;
        assert_eq!(taken.is_ok(), step["delivered"] == true, "{step}");
        let receipts = bench.folder.disk().receipts.clone().into_iter();
        let receipts = receipts.map(|(path, text)| {
            let (_, name) = path.split_once('/').expect("a folder of the project");
            (name.to_owned(), Value::String(text))
        });
        let receipts = Value::Object(receipts.collect());
        assert_eq!(receipts, step["files"], "{step}");
    }
}

#[tokio::test]
async fn an_id_with_other_bytes_is_refused_for_good() {
    let bench = FileBench::new();
    let first = AlertDelivery::of(&event(1, "run-failed")).expect("written");
    let other = AlertDelivery::of(&event(1, "listing-removed")).expect("written");
    let taken = bench.sink.deliver(&call(), first).await;
    assert_eq!(taken, Ok(Receipt::default()));
    let refused = bench.sink.deliver(&call(), other).await;
    let refused = refused.expect_err("the id is taken");
    assert_eq!(refused.kind, Failure::Permanent);
    assert_eq!(bench.arrived().await.len(), 1);
}

/// Such a setting stops the start, because no alert could ever be written.
#[tokio::test]
async fn a_setting_that_names_no_absolute_folder_is_refused_at_the_start() {
    let sentence = "An absolute receipt directory and valid event identifiers are required.";
    for folder in ["", "alerts", "./alerts"] {
        let made_up = MadeUpFolder::default();
        let sink = channel(folder, &made_up);
        let refused = sink.check_settings(&call(), Nothing {}).await;
        let refused = refused.expect_err("no folder");
        assert_eq!(refused.kind, Failure::Halt, "{folder:?}");
        assert_eq!(refused.person.as_deref(), Some(sentence), "{folder:?}");
        let delivery = AlertDelivery::of(&event(1, "run-failed")).expect("written");
        let halted = sink.deliver(&call(), delivery).await;
        let halted = halted.expect_err("no folder");
        assert_eq!(halted.kind, Failure::Halt, "{folder:?}");
        assert_eq!(halted.person.as_deref(), Some(sentence), "{folder:?}");
        assert!(made_up.disk().receipts.is_empty(), "{folder:?}");
    }
}

#[test]
fn the_plugin_writes_into_its_folder_and_opens_nothing_else() {
    assert_eq!(registration_problems(&AlertFile), Vec::<String>::new());
    let manifest = AlertFile.manifest();
    assert!(!manifest.fake);
    assert_eq!(
        manifest.capabilities.len(),
        1,
        "{:?}",
        manifest.capabilities
    );
}

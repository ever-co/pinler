// SPDX-License-Identifier: Apache-2.0
//! The page that carries a mention: read when the person asks, and once a day by a job of its thread. What the job finds
//! can raise an alert; what the person sees on the screen does not.

use axum::http::{Method, StatusCode};
use ever_pinler_core::name::ModuleId;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_jobs::{Job, JobDecl, JobEnd};
use ever_pinler_module_api::testing::TestHost;
use ever_pinler_module_api::{Module as _, ModuleContext};
use ever_pinler_test_utils::{is_old_sentence, two_workspaces};
use serde_json::{Value, json};
use time::Duration;

use super::super::threads::STALE;
use super::outreach::{Opened, change, opened, ready};
use super::pitches::LISTED;
use super::send;
use super::world::World;
use crate::MentionsModule;
use crate::placements::{Asks, NOT_CHECKED, look, store_look};
use crate::threads::find;

const PLACEMENT: &str = "https://blog.example.org/placement";
const NAMES_IT: &str = "<html><body><p>Slotwise books salon appointments.</p></body></html>";
const NAMES_NOBODY: &str = "<html><body><p>Our list of booking tools.</p></body></html>";
const NOT_NAMED: &str = "The page does not mention Slotwise.";
const GONE: &str = "The page is gone.";
const NO_PROFILE: &str = "This project has no product profile yet.";

/// The kind of job that reads a page.
fn declared() -> JobDecl<ModuleContext> {
    MentionsModule.jobs().remove(1)
}

/// One server that keeps its queue, with a thread whose page is known.
struct Watch {
    world: World,
    host: TestHost,
    one: Opened,
}

impl Watch {
    /// The other side agreed, and the page is saved. Nothing read it yet.
    async fn new() -> Self {
        let mut world = ready().await;
        let one = opened(&mut world, LISTED).await;
        world.live_at("https://slotwise.example.com/");
        let host = world.host();
        let watch = Self { world, host, one };
        let agreed = json!({ "state": "agreed", "placementUrl": PLACEMENT });
        watch.patch(agreed).await;
        watch
    }

    fn serve(&self, page: &str) {
        self.world.sites.serve("/placement", page);
    }

    async fn ask(&self, method: Method, path: &str, body: Option<Value>) -> (StatusCode, Value) {
        let path = format!(
            "/v1/projects/{}/{}{path}",
            World::project().uuid(),
            self.one.thread
        );
        send(&self.host, &World::owner(), method, &path, body).await
    }

    async fn read(&self) -> Value {
        let (status, thread) = self.ask(Method::GET, "", None).await;
        assert_eq!(status, StatusCode::OK, "{thread}");
        thread
    }

    async fn patch(&self, change: Value) -> Value {
        let mut change = change;
        change["revision"] = self.read().await["revision"].clone();
        let (status, changed) = self.ask(Method::PATCH, "", Some(change)).await;
        assert_eq!(status, StatusCode::OK, "{changed}");
        changed
    }

    /// The person asks for a look at the page.
    async fn check(&self) -> Value {
        let (status, checked) = self.ask(Method::POST, "/check", None).await;
        assert_eq!(status, StatusCode::OK, "{checked}");
        checked
    }

    fn jobs(&self) -> Vec<Job> {
        let jobs = self.host.jobs().into_iter();
        jobs.filter(|job| job.kind == declared().kind).collect()
    }

    async fn run(&self, job: &Job) {
        let cx = self.host.context(&MentionsModule);
        let done = declared().handler.run(&cx, job).await;
        done.expect("the job ends well");
    }

    /// Lets days pass and runs the newest job.
    async fn after(&self, passed: Duration) -> Value {
        self.host.clock().advance(passed);
        let job = self.jobs().pop().expect("a job waits");
        self.run(&job).await;
        self.read().await
    }

    /// An owner switched a module on or off.
    async fn switched(&self, module: ModuleId, on: bool) {
        let workspace = World::owner().workspace;
        let host = &self.host;
        host.switched(&MentionsModule, &workspace, &module, on)
            .await;
    }

    fn told(&self) -> Vec<Value> {
        let events = self.world.research.finished().into_iter();
        let told = events.map(|event| {
            let run = self.world.research.run(event.run_id).expect("the record");
            let run = serde_json::to_value(run).expect("a run");
            assert_eq!(run["capability"], "placement-check");
            let details = &run["observations"][0]["details"];
            json!([event.trigger, run["status"], run["input"], details])
        });
        told.collect()
    }
}

/// Where a thread stands and what the last look found wrong.
fn found(thread: &Value) -> (&str, Option<&str>) {
    let state = thread["state"].as_str().expect("a state");
    (state, thread["placementProblem"].as_str())
}

fn version(thread: &Value) -> Value {
    json!([thread["revision"], thread["updatedAt"]])
}

#[tokio::test]
async fn a_look_at_the_page_makes_a_thread_live_then_removed() {
    let mut world = ready().await;
    let one = opened(&mut world, LISTED).await;
    let check = format!("{}/check", one.thread);
    let no_page = "Record the page that carries the mention first.";
    assert_eq!(
        world.refused(Method::POST, &check, None).await,
        (409, no_page.to_owned())
    );
    let agreed = json!({ "state": "agreed", "placementUrl": PLACEMENT });
    let placed = change(&world, &one.thread, agreed).await;
    assert_eq!(
        world.refused(Method::POST, &check, None).await,
        (409, NO_PROFILE.to_owned())
    );
    let unread = world.get(&one.thread).await;
    assert_eq!(unread["placementCheckedAt"], Value::Null);

    world.live_at("https://slotwise.example.com/");
    world.sites.serve("/placement", NAMES_IT);
    let live = world.post(&check, json!({})).await;
    assert_eq!(found(&live), ("live", None));
    assert!(live["placementCheckedAt"].is_string());
    let before = placed["revision"].as_i64().expect("a revision");
    assert_eq!(live["revision"], before + 1);

    world.sites.serve("/placement", NAMES_NOBODY);
    let dropped = world.post(&check, json!({})).await;
    assert_eq!(found(&dropped), ("removed", Some(NOT_NAMED)));
    let moved = json!({ "placementUrl": "https://blog.example.org/taken-down" });
    let moved = change(&world, &one.thread, moved).await;
    assert_eq!(
        json!([moved["placementProblem"], moved["placementCheckedAt"]]),
        json!([null, null]),
        "another page starts without what was found on the old one"
    );
    let gone = world.post(&check, json!({})).await;
    assert_eq!(found(&gone), ("removed", Some(GONE)));
    assert_eq!(world.get("outreach").await["counts"]["removed"], 1);
    let report = world.get("outreach/report").await;
    assert_eq!(found(&report[0]), ("removed", Some(GONE)));
    assert_eq!(report[0]["placementCheckedAt"], gone["placementCheckedAt"]);
    let none = change(&world, &one.thread, json!({ "placementUrl": null })).await;
    assert_eq!(
        json!([none["placementProblem"], none["placementCheckedAt"]]),
        json!([null, null])
    );
}

#[tokio::test]
async fn a_redirected_thread_is_not_checked() {
    let watch = Watch::new().await;
    let sam = json!({ "recipient": "sam@blog.example.org" });
    let (status, fresh) = watch.ask(Method::POST, "/redirect", Some(sam)).await;
    assert_eq!(status, StatusCode::OK, "{fresh}");
    let (status, refused) = watch.ask(Method::POST, "/check", None).await;
    assert_eq!(status, StatusCode::CONFLICT, "{refused}");
}

#[tokio::test]
async fn a_live_page_is_read_each_day_and_only_a_change_is_told() {
    let watch = Watch::new().await;
    watch.serve(NAMES_IT);
    let live = watch.check().await;
    assert_eq!(found(&live), ("live", None));
    let day = Duration::days(1);
    let same = watch.after(day).await;
    assert_eq!(
        version(&same),
        version(&live),
        "a day without news changes nothing"
    );
    assert_ne!(same["placementCheckedAt"], live["placementCheckedAt"]);

    watch.serve(NAMES_NOBODY);
    let early = watch.after(Duration::hours(1)).await;
    assert_eq!(early, same, "a page read today waits for tomorrow");
    let dropped = watch.after(day).await;
    assert_eq!(found(&dropped), ("removed", Some(NOT_NAMED)));
    let id = &watch.one.sent["threadId"];
    let expected = json!([[
        "mention-removed",
        "completed",
        { "threadId": id, "url": PLACEMENT },
        { "threadId": id, "problem": NOT_NAMED }
    ]]);
    assert_eq!(Value::from(watch.told()), expected);

    watch.serve(NAMES_IT);
    assert_eq!(watch.check().await["state"], "live");
    watch.serve(NAMES_NOBODY);
    assert_eq!(watch.check().await["state"], "removed");
    assert_eq!(
        watch.told().len(),
        1,
        "the person saw what their check found"
    );
    watch.serve(NAMES_IT);
    let left = watch.after(Duration::days(3)).await;
    assert_eq!(
        left["state"], "removed",
        "a removed mention is not read again"
    );
}

#[tokio::test]
async fn an_agreed_page_is_told_once_it_names_the_product() {
    let watch = Watch::new().await;
    watch.serve(NAMES_NOBODY);
    let agreed = watch.read().await;
    let day = Duration::days(1);
    let early = watch.after(Duration::hours(23)).await;
    assert_eq!(early, agreed, "a page saved today waits for tomorrow");
    let waiting = watch.after(day).await;
    assert_eq!(found(&waiting), ("agreed", Some(NOT_NAMED)));
    assert_eq!(watch.told(), Vec::<Value>::new());
    watch.serve(NAMES_IT);
    let live = watch.after(day).await;
    assert_eq!(found(&live), ("live", None));
    let id = &watch.one.sent["threadId"];
    let expected = json!([[
        "mention-live",
        "completed",
        { "threadId": id, "url": PLACEMENT },
        { "threadId": id }
    ]]);
    assert_eq!(Value::from(watch.told()), expected);
}

#[tokio::test]
async fn a_page_nobody_can_read_yet_does_not_say_it_was_read() {
    let mut world = ready().await;
    let one = opened(&mut world, LISTED).await;
    let host = world.host();
    let watch = Watch { world, host, one };
    let agreed = json!({ "state": "agreed", "placementUrl": PLACEMENT });
    let agreed = watch.patch(agreed).await;
    watch.serve(NAMES_IT);
    let day = Duration::days(1);
    let unread = watch.after(day).await;
    assert_eq!(
        unread, agreed,
        "a project without a profile has nothing to look for"
    );
    let again = watch.jobs().len();
    watch.after(day).await;
    assert_eq!(
        watch.jobs().len(),
        again + 1,
        "the day after it is tried again"
    );
    watch.world.live_at("https://slotwise.example.com/");
    let live = watch.after(day).await;
    assert_eq!(found(&live), ("live", None));
}

#[tokio::test]
async fn two_servers_with_the_same_job_read_a_page_once() {
    let watch = Watch::new().await;
    watch.serve(NAMES_IT);
    watch.host.clock().advance(Duration::days(1));
    let job = watch.jobs().pop().expect("a job waits");
    tokio::join!(watch.run(&job), watch.run(&job));
    watch.run(&job).await;
    assert_eq!(watch.read().await["state"], "live");
    assert_eq!(watch.told().len(), 1);
}

/// The record is one of the first workspace, and the job is for the second.
#[tokio::test]
async fn a_job_of_another_workspace_reads_no_page_and_queues_nothing() {
    let watch = Watch::new().await;
    watch.serve(NAMES_IT);
    watch.host.clock().advance(Duration::days(1));
    let before = (watch.read().await, watch.jobs().len());
    let [_, birch] = two_workspaces();
    let mut job = watch.jobs().pop().expect("a job waits");
    job.workspace = Some(birch.id);
    watch.run(&job).await;
    let cx = watch.host.context(&MentionsModule);
    let look = declared().handler;
    let ended = look.ended(&cx, &job, &JobEnd::PastLimit);
    ended.await.expect("the job ends well");
    assert_eq!((watch.read().await, watch.jobs().len()), before);
    assert_eq!(watch.told(), Vec::<Value>::new());
}

#[tokio::test]
async fn a_thread_edited_during_the_read_keeps_the_edit() {
    let watch = Watch::new().await;
    watch.serve(NAMES_IT);
    let cx = watch.host.context(&MentionsModule);
    let owner = World::owner();
    let scope = TenantScope::of(&owner);
    let txn = watch.world.txn().await;
    let id = watch.one.sent["threadId"].as_str().expect("its id");
    let id = id.parse().expect("an id");
    let row = find(&txn, World::project(), id).await;
    let row = row.expect("the threads").expect("the thread");
    txn.rollback().await.expect("nothing to keep");
    let call = cx.call(&owner.workspace);
    let seen = look(&cx, &scope, &call, &row).await;
    let seen = seen.unwrap_or_else(|_| panic!("the page is read"));
    let declined = watch.patch(json!({ "state": "declined" })).await;
    let txn = watch.world.txn().await;
    let kept = store_look(&cx, &call, &txn, &row, seen, Asks::Round).await;
    let kept = kept.unwrap_or_else(|_| panic!("it is stored or not"));
    txn.commit().await.expect("kept");
    assert_eq!(kept, None);
    assert_eq!(watch.read().await, declined);
    assert_eq!(watch.told(), Vec::<Value>::new());
}

#[tokio::test]
async fn a_read_that_gave_up_is_tried_again_the_day_after() {
    let watch = Watch::new().await;
    watch.serve(NAMES_IT);
    watch.host.clock().advance(Duration::days(1));
    let job = watch.jobs().pop().expect("a job waits");
    let cx = watch.host.context(&MentionsModule);
    let handler = declared().handler;
    let before = watch.jobs().len();
    let ended = handler.ended(&cx, &job, &JobEnd::Cancelled).await;
    ended.expect("told");
    assert_eq!(
        watch.jobs().len(),
        before,
        "a module that is off reads nothing"
    );
    let ended = handler.ended(&cx, &job, &JobEnd::PastLimit).await;
    ended.expect("told");
    assert_eq!(watch.jobs().len(), before + 1);
    assert_eq!(watch.read().await["state"], "agreed");
    assert_eq!(watch.after(Duration::days(1)).await["state"], "live");
}

/// The host cancels the job of a module that was off for a week. The switch queues the one that would have come, and a
/// job that still waits is not there twice.
#[tokio::test]
async fn the_daily_reads_begin_again_when_the_module_is_switched_on() {
    let watch = Watch::new().await;
    watch.serve(NAMES_IT);
    watch.host.clock().advance(Duration::days(9));
    let before = watch.jobs().len();
    let mentions = MentionsModule.id();
    watch.switched(mentions.clone(), false).await;
    let other = ModuleId::from_static("research");
    watch.switched(other, true).await;
    assert_eq!(
        watch.jobs().len(),
        before,
        "this module was not switched on"
    );
    watch.switched(mentions.clone(), true).await;
    assert_eq!(watch.jobs().len(), 1);
    assert_eq!(watch.after(Duration::ZERO).await["state"], "live");
    assert_eq!(watch.jobs().len(), 2, "the next one is for tomorrow");
    watch.switched(mentions, true).await;
    assert_eq!(watch.jobs().len(), 1, "only the one of tomorrow waits");
}

/// What a person reads who asked for a look while the thread changed, and what the log says of a read that failed.
#[test]
fn a_look_that_came_to_nothing_says_what_it_said_before() {
    assert!(is_old_sentence(STALE));
    assert!(is_old_sentence(NOT_CHECKED));
}

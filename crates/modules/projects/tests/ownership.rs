// SPDX-License-Identifier: Apache-2.0
//! What somebody who proves a site gets, beside made-up sites. The plugins that read real ones have tests of their own.
#![expect(clippy::expect_used, reason = "a test stops where it fails")]

use std::sync::Arc;

use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode, header};
use ever_pinler_core::contract::CallError;
use ever_pinler_core::name::PluginId;
use ever_pinler_core::principal::Workspace;
use ever_pinler_db::testing::TestDatabase;
use ever_pinler_jobs::{Job, JobError};
use ever_pinler_mod_projects::ProjectsModule;
use ever_pinler_module_api::Module as _;
use ever_pinler_module_api::testing::TestHost;
use ever_pinler_ownership_proof_api::OwnershipProof;
use ever_pinler_ownership_proof_api::testing::fake::{FakeSites, Place};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_test_utils::{operator_of, two_workspaces};
use serde_json::{Value, json};
use time::Duration;

const SITE: &str = "shop.example.com";

/// A server beside made-up sites. The tag is asked for before the record, so the order of the plugins decides nothing.
struct Server {
    _database: TestDatabase,
    host: TestHost,
    sites: FakeSites,
}

fn plugin(place: Place) -> Manifest {
    let id = match place {
        Place::Record => PluginId::from_static("test.ownership.record"),
        Place::Tag => PluginId::from_static("test.ownership.tag"),
    };
    let version = Version::new(0, 1, 0);
    Manifest::plugin(id, "Made-up proof", "Proves made-up sites.", version)
        .provides::<dyn OwnershipProof>()
}

async fn server(places: &[Place]) -> Server {
    let database = TestDatabase::migrated(ProjectsModule.migrations()).await;
    let sites = FakeSites::default();
    let mut host = TestHost::new(database.app().await);
    for place in places {
        let proof = Arc::new(sites.proof(*place));
        host = host.plugin::<dyn OwnershipProof>(plugin(*place), proof);
    }
    Server {
        _database: database,
        host,
        sites,
    }
}

impl Server {
    async fn ask(&self, workspace: &Workspace, request: Request<Body>) -> (StatusCode, Value) {
        let caller = operator_of(workspace);
        let answer = self.host.send(&ProjectsModule, Some(&caller), request);
        let answer = answer.await;
        let status = answer.status();
        let body = to_bytes(answer.into_body(), 100_000).await.expect("a body");
        (status, serde_json::from_slice(&body).expect("json"))
    }

    /// The address of the proof of a new project.
    async fn project(&self, workspace: &Workspace) -> String {
        let input = json!({ "name": "Shop", "domain": SITE });
        let request = Request::post("/v1/projects")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(input.to_string()));
        let (_, made) = self.ask(workspace, request.expect("a request")).await;
        let id = made["id"].as_str().expect("an id");
        format!("/v1/projects/{id}/ownership")
    }

    async fn read(&self, workspace: &Workspace, path: &str) -> (StatusCode, Value) {
        let request = Request::get(path).body(Body::empty());
        self.ask(workspace, request.expect("a request")).await
    }

    /// Checks the site when the pause after the last check is over.
    async fn check(&self, workspace: &Workspace, path: &str) -> (StatusCode, Value) {
        self.host.clock().advance(Duration::MINUTE);
        self.check_now(workspace, path).await
    }

    /// The turn of the server that finds the proofs that are due, and the jobs it queued.
    async fn turn(&self) -> Vec<Job> {
        let before = self.host.jobs().len();
        let cx = self.host.context(&ProjectsModule);
        for task in ProjectsModule.tasks() {
            task.handler.run(&cx).await.expect("a turn");
        }
        self.host.jobs().split_off(before)
    }

    async fn work(&self, job: &Job) -> Result<(), JobError> {
        let cx = self.host.context(&ProjectsModule);
        let declared = ProjectsModule.jobs();
        declared[0].handler.run(&cx, job).await
    }

    async fn check_now(&self, workspace: &Workspace, path: &str) -> (StatusCode, Value) {
        let request = Request::post(format!("{path}/check")).body(Body::empty());
        self.ask(workspace, request.expect("a request")).await
    }
}

fn token_in(proof: &Value) -> &str {
    proof["token"].as_str().expect("a token")
}

#[tokio::test]
async fn everybody_who_asks_first_at_once_gets_the_same_token() {
    let server = server(&[Place::Tag, Place::Record]).await;
    let [acme, _] = two_workspaces();
    let path = server.project(&acme).await;
    let [(_, one), (_, two), (_, three)] = {
        let ask = || server.read(&acme, &path);
        let (one, two, three) = tokio::join!(ask(), ask(), ask());
        [one, two, three]
    };
    assert_eq!(token_in(&one).len(), 24);
    assert_eq!([&two, &three], [&one, &one]);
    let another = server.project(&acme).await;
    let (_, another) = server.read(&acme, &another).await;
    assert_ne!(token_in(&another), token_in(&one));
    assert!(server.sites.asked().is_empty(), "a read looks at no site");
}

#[tokio::test]
async fn the_record_is_looked_at_first_and_the_tag_when_it_is_not_there() {
    let server = server(&[Place::Tag, Place::Record]).await;
    let [acme, _] = two_workspaces();
    let path = server.project(&acme).await;
    let (_, begun) = server.read(&acme, &path).await;
    let record = json!({ "type": "TXT", "host": SITE, "value": format!("pinler-site-verification={}", token_in(&begun)) });
    assert_eq!(begun["record"], record);

    let (_, missed) = server.check(&acme, &path).await;
    let problems = json!([
        "shop.example.com has no made-up record.",
        "shop.example.com has no made-up tag."
    ]);
    assert_eq!(missed["problems"], problems);
    server.sites.mark(Place::Tag, SITE, token_in(&begun));
    let (_, by_tag) = server.check(&acme, &path).await;
    assert_eq!(
        json!([by_tag["verified"], by_tag["method"], by_tag["problems"]]),
        json!([true, "meta", []])
    );
    server.sites.mark(Place::Record, SITE, token_in(&begun));
    let (_, by_record) = server.check(&acme, &path).await;
    assert_eq!(by_record["method"], "dns");
    let looks = server.sites.asked().into_iter().map(|(place, _)| place);
    let (record, tag) = (Place::Record, Place::Tag);
    assert_eq!(
        looks.collect::<Vec<_>>(),
        [record, tag, record, tag, record]
    );

    server.sites.clear();
    let (_, gone) = server.check(&acme, &path).await;
    assert_eq!(
        json!([gone["verified"], gone["method"], gone["verifiedAt"]]),
        json!([false, null, null])
    );
    assert_eq!(gone["problems"], problems);
    let (_, read) = server.read(&acme, &path).await;
    assert_eq!(read, gone);
}

#[tokio::test]
async fn a_look_that_breaks_off_says_so_and_the_other_one_still_counts() {
    let server = server(&[Place::Record, Place::Tag]).await;
    let [acme, _] = two_workspaces();
    let path = server.project(&acme).await;
    let (_, begun) = server.read(&acme, &path).await;
    let broken = || CallError::permanent("made_up", "what only the log says");
    server.sites.break_next(Place::Record, broken());
    let spoken = broken().person("The operator switched this off.");
    server.sites.break_next(Place::Tag, spoken);
    let (status, missed) = server.check(&acme, &path).await;
    assert_eq!(status, StatusCode::OK);
    let problems = json!([
        "This check did not run. Try again in a few minutes.",
        "The operator switched this off."
    ]);
    assert_eq!(missed["problems"], problems);

    server.sites.mark(Place::Tag, SITE, token_in(&begun));
    server.sites.break_next(Place::Record, broken());
    let (_, proven) = server.check(&acme, &path).await;
    assert_eq!(proven["method"], "meta", "{proven}");
}

/// What the owner reads about their proof, without the token.
fn standing(proof: &Value) -> Value {
    json!([proof["verified"], proof["method"], proof["problems"]])
}

#[tokio::test]
async fn a_proof_stands_while_nobody_can_look_and_ends_when_it_is_gone() {
    let server = server(&[Place::Record, Place::Tag]).await;
    let [acme, _] = two_workspaces();
    let path = server.project(&acme).await;
    let (_, begun) = server.read(&acme, &path).await;
    for (place, method, missing) in [
        (Place::Record, "dns", "record"),
        (Place::Tag, "meta", "tag"),
    ] {
        server.sites.clear();
        server.sites.mark(place, SITE, token_in(&begun));
        let (_, proven) = server.check(&acme, &path).await;
        assert_eq!(standing(&proven), json!([true, method, []]));
        assert_eq!(proven["lastSeenAt"], proven["checkedAt"]);

        // The other place answers that it has nothing, which was so before.
        server.sites.fall_silent(place);
        let (_, stands) = server.check(&acme, &path).await;
        let why = format!("{SITE} did not answer for a made-up {missing}.");
        assert_eq!(standing(&stands), json!([true, method, [why]]));
        assert_eq!(stands["verifiedAt"], proven["verifiedAt"]);
        assert_eq!(stands["lastSeenAt"], proven["checkedAt"]);
        assert_ne!(stands["checkedAt"], proven["checkedAt"]);
        let broken = CallError::permanent("made_up", "what only the log says");
        server.sites.break_next(place, broken);
        let (_, broken) = server.check(&acme, &path).await;
        assert_eq!(broken["verified"], true, "{broken}");
        assert_eq!(server.read(&acme, &path).await.1, broken);

        server.sites.speak();
        let (_, seen) = server.check(&acme, &path).await;
        assert_eq!(standing(&seen), json!([true, method, []]));
        assert_eq!(seen["verifiedAt"], proven["verifiedAt"]);
        assert_eq!(seen["lastSeenAt"], seen["checkedAt"]);
        server.sites.clear();
        let (_, gone) = server.check(&acme, &path).await;
        assert_eq!(
            json!([gone["verified"], gone["lastSeenAt"]]),
            json!([false, null])
        );
    }
}

#[tokio::test]
async fn silence_proves_nothing_and_the_silence_of_the_other_place_saves_no_proof() {
    let server = server(&[Place::Record, Place::Tag]).await;
    let [acme, _] = two_workspaces();
    let path = server.project(&acme).await;
    let (_, begun) = server.read(&acme, &path).await;
    server.sites.fall_silent(Place::Record);
    server.sites.fall_silent(Place::Tag);
    let (_, never) = server.check(&acme, &path).await;
    assert_eq!(
        json!([never["verified"], never["lastSeenAt"]]),
        json!([false, null])
    );

    server.sites.speak();
    server.sites.mark(Place::Record, SITE, token_in(&begun));
    server.check(&acme, &path).await;
    server.sites.clear();
    server.sites.fall_silent(Place::Tag);
    let (_, gone) = server.check(&acme, &path).await;
    let problems = [
        "shop.example.com has no made-up record.",
        "shop.example.com did not answer for a made-up tag.",
    ];
    assert_eq!(standing(&gone), json!([false, null, problems]));
}

#[tokio::test]
async fn a_site_is_looked_at_once_a_minute_however_often_somebody_asks() {
    let server = server(&[Place::Record, Place::Tag]).await;
    let [acme, _] = two_workspaces();
    let path = server.project(&acme).await;
    let (one, two, three) = tokio::join!(
        server.check_now(&acme, &path),
        server.check_now(&acme, &path),
        server.check_now(&acme, &path),
    );
    let mut answers = [one, two, three].map(|(status, _)| status);
    answers.sort_unstable();
    let refused = StatusCode::TOO_MANY_REQUESTS;
    assert_eq!(answers, [StatusCode::OK, refused, refused]);
    let looks = server.sites.asked().len();
    assert_eq!(looks, 2, "one look at the record and one at the tag");

    server.host.clock().advance(Duration::seconds(59));
    let (status, said) = server.check_now(&acme, &path).await;
    assert_eq!(status, refused);
    assert_eq!(
        said["message"],
        "Pinler looked at this site less than a minute ago. Wait a minute, then check again."
    );
    // Another project has a pause of its own, and what is kept can be read all the time.
    let another = server.project(&acme).await;
    assert_eq!(server.check_now(&acme, &another).await.0, StatusCode::OK);
    assert_eq!(server.read(&acme, &path).await.0, StatusCode::OK);
    server.host.clock().advance(Duration::SECOND);
    assert_eq!(server.check_now(&acme, &path).await.0, StatusCode::OK);
}

#[tokio::test]
async fn a_proof_is_looked_at_every_week_and_ends_by_itself_when_it_was_taken_away() {
    let server = server(&[Place::Record, Place::Tag]).await;
    let [acme, birch] = two_workspaces();
    let path = server.project(&acme).await;
    let (_, begun) = server.read(&acme, &path).await;
    server.sites.mark(Place::Record, SITE, token_in(&begun));
    let (_, proven) = server.check(&acme, &path).await;
    // Nothing proves this one, so nobody but a person looks at it. The clock stays where it is: the week began above.
    let theirs = server.project(&birch).await;
    server.check_now(&birch, &theirs).await;

    server
        .host
        .clock()
        .advance(Duration::WEEK - Duration::SECOND);
    assert_eq!(server.turn().await, [], "it is not due yet");
    server.host.clock().advance(Duration::SECOND);
    let due = server.turn().await;
    let [job] = due.as_slice() else {
        panic!("one proof is due: {due:?}");
    };
    assert_eq!(job.workspace, Some(acme.id));
    assert_eq!(server.turn().await, [], "it is queued once");
    server.work(job).await.expect("a look");
    let (_, seen) = server.read(&acme, &path).await;
    assert_eq!(standing(&seen), json!([true, "dns", []]));
    assert_eq!(seen["verifiedAt"], proven["verifiedAt"]);
    assert_ne!(seen["lastSeenAt"], proven["lastSeenAt"]);

    server.sites.clear();
    server.host.clock().advance(Duration::WEEK);
    let due = server.turn().await;
    server.work(&due[0]).await.expect("a look");
    let (_, gone) = server.read(&acme, &path).await;
    assert_eq!(gone["verified"], false, "{gone}");
    server.host.clock().advance(Duration::WEEK);
    assert_eq!(server.turn().await, [], "nothing is left to look at");
}

#[tokio::test]
async fn a_look_that_could_not_be_made_is_made_up_for_the_next_day() {
    let server = server(&[Place::Record, Place::Tag]).await;
    let [acme, _] = two_workspaces();
    let path = server.project(&acme).await;
    let (_, begun) = server.read(&acme, &path).await;
    server.sites.mark(Place::Record, SITE, token_in(&begun));
    server.check(&acme, &path).await;
    server.sites.fall_silent(Place::Record);
    server.host.clock().advance(Duration::WEEK);
    let silent = server.turn().await;
    server.work(&silent[0]).await.expect("a look at nothing");
    let (_, stands) = server.read(&acme, &path).await;
    assert_eq!(stands["verified"], true, "{stands}");

    server.host.clock().advance(Duration::DAY);
    let lost = server.turn().await;
    assert_eq!(lost.len(), 1, "a day later it is due again");
    // This server stopped before the job ran, and its work was lost.
    server.host.clock().advance(Duration::DAY);
    let again = server.turn().await;
    assert_eq!(again.len(), 1);
    server.sites.speak();
    server.work(&again[0]).await.expect("a look");
    let (_, seen) = server.read(&acme, &path).await;
    assert_eq!(seen["lastSeenAt"], seen["checkedAt"]);

    // A person who was faster by a moment leaves nothing to do, and so does a project that is gone.
    let looks = server.sites.asked().len();
    server.work(&again[0]).await.expect("it was just looked at");
    let gone = Job {
        record: Some(acme.id.uuid()),
        ..again[0].clone()
    };
    server.work(&gone).await.expect("no such project");
    assert_eq!(server.sites.asked().len(), looks);
}

#[tokio::test]
async fn another_workspace_neither_reads_nor_checks_it() {
    let server = server(&[Place::Record, Place::Tag]).await;
    let [acme, birch] = two_workspaces();
    let path = server.project(&acme).await;
    for (status, refused) in [
        server.read(&birch, &path).await,
        server.check(&birch, &path).await,
    ] {
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(refused["message"], "Project was not found.");
    }
    assert!(server.sites.asked().is_empty(), "nobody looks at the site");

    // The same site as a project of theirs has a token of its own.
    let (_, begun) = server.read(&acme, &path).await;
    server.sites.mark(Place::Record, SITE, token_in(&begun));
    let theirs = server.project(&birch).await;
    let (_, unproven) = server.check(&birch, &theirs).await;
    assert_eq!(unproven["verified"], false);
}

#[tokio::test]
async fn a_build_without_one_of_the_two_ways_says_it_is_not_available() {
    let server = server(&[Place::Record]).await;
    let [acme, _] = two_workspaces();
    let path = server.project(&acme).await;
    let (status, refused) = server.read(&acme, &path).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(
        refused["message"],
        "A part of Pinler this needs is not available now."
    );
}

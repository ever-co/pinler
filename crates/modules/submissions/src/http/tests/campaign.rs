// SPDX-License-Identifier: Apache-2.0
//! The campaign of a product, as the old server ran it: targets proposed from the goal's ranking, the person's
//! decisions kept through every save, and the pace capping what comes due.

use std::sync::Arc;

use axum::http::{Method, Request, StatusCode};
use ever_pinler_core::id::IdGenerator;
use ever_pinler_core::principal::{Role, Workspace};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_research_data_api::testing::FakeResearchData;
use ever_pinler_submissions_api::NO_PROFILE;
use ever_pinler_test_utils::{CountedIds, TEST_NOW, operator_of, two_workspaces};
use sea_orm::ActiveValue::Set;
use sea_orm::sea_query::Expr;
use sea_orm::{ActiveEnum as _, ColumnTrait as _, EntityTrait as _, QueryFilter as _};
use serde_json::{Value, json};
use time::Duration;
use uuid::Uuid;

use super::links::person_of;
use super::{Server, Setup, built};
use crate::campaigns::NO_CAMPAIGN;
use crate::catalogue::DESTINATION_FILES;
use crate::tables::entry;
use crate::tables::kinds::State as EntryState;

/// Six directories of research tools, the only destinations that take a product of the kind `other`.
const NAMES: [&str; 6] = ["alpha", "bravo", "charlie", "delta", "echo", "foxtrot"];

/// Four directories of one operator, whose topics fit the product best, and one of nobody else.
const FAMILY: [&str; 5] = ["east", "harbor", "north", "south", "west"];

fn files(folder: &str, names: &[&str]) -> String {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/tests");
    let each = names
        .iter()
        .map(|name| format!("{root}/{folder}/{name}.json"));
    each.collect::<Vec<_>>().join(",")
}

fn destination_files() -> String {
    files("campaign", &NAMES)
}

/// The research of the first project: a reading of one directory's site, which leads when the goal is authority.
fn research(workspace: &Workspace) -> Arc<FakeResearchData> {
    // The first two projects a test makes: the campaign's own, and the one it is copied to.
    let ids = CountedIds::default();
    let project = ids.next();
    let other = ids.next();
    let fixture = json!({
        "now": "2026-03-01T09:00:00Z",
        "projects": [
            { "id": project, "workspace": workspace.id, "domain": "example.org" },
            { "id": other, "workspace": workspace.id, "domain": "example.net" },
        ],
        "runs": [],
        "cited_sites": {},
        "site_readings": {
            project.to_string(): [{
                "site": "echo.example.com",
                "referring_domains": { "value": 300, "read_at": "2026-02-20", "run": Uuid::from_u128(4) },
            }],
        },
    });
    let fake = FakeResearchData::from_file(&fixture.to_string());
    Arc::new(fake.unwrap_or_else(|error| panic!("{error}")))
}

fn research_desk() -> Value {
    json!({
        "name": "Research desk",
        "kind": "other",
        "summary": "Tracks research evidence for a team.",
        "description": "A hosted research tracker.",
        "websiteUrl": "https://example.org",
        "pricing": "freemium",
        "openSource": false,
        "categories": ["research"],
    })
}

/// The destinations of the targets with their states, in order.
fn targets_of(view: &Value) -> Vec<String> {
    let Some(targets) = view["targets"].as_array() else {
        return Vec::new();
    };
    let each = targets.iter().map(|target| {
        let id = target["destinationId"].as_str().unwrap_or_default();
        let state = target["state"].as_str().unwrap_or_default();
        format!("{id}:{state}")
    });
    each.collect()
}

/// The destinations due now, in order.
fn due_of(view: &Value) -> Vec<&str> {
    let Some(due) = view["due"].as_array() else {
        return Vec::new();
    };
    due.iter()
        .filter_map(|target| target["destinationId"].as_str())
        .collect()
}

struct Campaign<'a> {
    server: &'a Server,
    workspace: &'a Workspace,
    project: ProjectId,
}

impl Campaign<'_> {
    fn path(&self, rest: &str) -> String {
        format!("/v1/projects/{}{rest}", self.project.uuid())
    }

    async fn call(&self, method: Method, rest: &str, body: Option<Value>) -> (StatusCode, Value) {
        let caller = operator_of(self.workspace);
        let path = self.path(rest);
        self.server.send(&caller, method, &path, body).await
    }

    async fn read(&self) -> Value {
        let (status, view) = self.call(Method::GET, "/submission-campaign", None).await;
        assert_eq!(status, StatusCode::OK, "{view}");
        view
    }

    async fn save(&self, body: Value) -> Value {
        let (status, view) = self
            .call(Method::PUT, "/submission-campaign", Some(body))
            .await;
        assert_eq!(status, StatusCode::OK, "{view}");
        view
    }

    async fn decide(&self, destination: &str, decision: &str) -> Value {
        let body = json!({ "destinationId": destination, "decision": decision });
        let (status, view) = self
            .call(Method::POST, "/submission-campaign/targets", Some(body))
            .await;
        assert_eq!(status, StatusCode::OK, "{view}");
        view
    }

    /// An entry of the project for a destination, in a state, without touching the profile.
    async fn entered(&self, destination: &str, state: EntryState) -> Uuid {
        let id = self.server.ids.next();
        let row = entry::ActiveModel {
            id: Set(id),
            workspace_id: Set(self.workspace.id.uuid()),
            project_id: Set(self.project.uuid()),
            destination_id: Set(destination.to_owned()),
            destination_revision: Set(1),
            profile_revision: Set(1),
            state: Set(state),
            route: Set(None),
            section: Set(None),
            entry_override: Set(None),
            description_override: Set(None),
            plan: Set(None),
            change: Set(json!({})),
            content_hash: Set("0".repeat(64)),
            problems: Set(json!([])),
            sections: Set(Vec::new()),
            request_key: Set(None),
            approved_hash: Set(None),
            approved_at: Set(None),
            receipt_kind: Set(None),
            receipt_url: Set(None),
            receipt_number: Set(None),
            error: Set(None),
            last_checked_at: Set(None),
            created_at: Set(TEST_NOW),
            updated_at: Set(TEST_NOW),
        };
        let scope = TenantScope::for_workspace(self.workspace.id);
        let txn = self.server.database.app().await.tenant_txn(&scope).await;
        let txn = txn.expect("a transaction");
        entry::Entity::insert(row)
            .exec_without_returning(txn.conn())
            .await
            .expect("an entry");
        txn.commit().await.expect("committed");
        id
    }

    /// Moves an entry to another state, as sending it would.
    async fn moved(&self, entry: Uuid, state: EntryState) {
        let scope = TenantScope::for_workspace(self.workspace.id);
        let txn = self.server.database.app().await.tenant_txn(&scope).await;
        let txn = txn.expect("a transaction");
        entry::Entity::update_many()
            .col_expr(entry::Column::State, Expr::value(state.to_value()))
            .filter(entry::Column::Id.eq(entry))
            .exec(txn.conn())
            .await
            .expect("moved");
        txn.commit().await.expect("committed");
    }

    async fn approve_all(&self) -> Value {
        let (status, view) = self
            .call(Method::POST, "/submission-campaign/approve-all", None)
            .await;
        assert_eq!(status, StatusCode::OK, "{view}");
        view
    }

    /// The research desk's profile, with an open entry on the first directory.
    async fn profiled(&self) -> Uuid {
        let (status, saved) = self
            .call(Method::PUT, "/profile", Some(research_desk()))
            .await;
        assert_eq!(status, StatusCode::OK, "{saved}");
        self.entered("directory:alpha", EntryState::Draft).await
    }

    /// The campaign as the person left it before anything went out: bravo dropped, charlie approved with a draft,
    /// delta and echo approved at once. Gives the entries of alpha and charlie.
    async fn planned(&self) -> (Uuid, Uuid) {
        let alpha = self.profiled().await;
        self.save(json!({ "size": 3, "paceCount": 2, "pacePer": "day" }))
            .await;
        self.decide("directory:charlie", "approve").await;
        self.decide("directory:bravo", "drop").await;
        self.save(json!({ "size": 3, "paceCount": 2, "pacePer": "day" }))
            .await;
        let draft = self.entered("directory:charlie", EntryState::Draft).await;
        self.approve_all().await;
        (alpha, draft)
    }
}

/// A server with the six directories and a reading of one of their sites, and a project of the first workspace.
async fn ready() -> (Server, [Workspace; 2], ProjectId) {
    let [acme, birch] = two_workspaces();
    let server = built(Setup {
        settings: vec![(DESTINATION_FILES, destination_files())],
        research_data: Some(research(&acme)),
        ..Setup::default()
    })
    .await;
    let project = server.project(&acme);
    (server, [acme, birch], project)
}

#[tokio::test]
async fn a_campaign_needs_a_profile_and_a_person_who_changes_the_project() {
    let (server, [acme, birch], project) = ready().await;
    let campaign = Campaign {
        server: &server,
        workspace: &acme,
        project,
    };
    let empty = campaign.read().await;
    let none = json!({ "campaign": null, "targets": [], "pace": null, "due": [] });
    assert_eq!(empty, none);
    let (status, refused) = campaign
        .call(Method::POST, "/submission-campaign/approve-all", None)
        .await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "nothing to approve before a campaign exists"
    );
    assert_eq!(refused["message"], NO_CAMPAIGN);
    let elsewhere = campaign.path("/submission-campaign");
    let (status, _) = server
        .send(&operator_of(&birch), Method::GET, &elsewhere, None)
        .await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "another workspace reads nothing"
    );
    let pace = json!({ "paceCount": 2, "pacePer": "day" });
    let (status, refused) = campaign
        .call(Method::PUT, "/submission-campaign", Some(pace.clone()))
        .await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "a campaign needs the product profile to rank destinations"
    );
    assert_eq!(refused["message"], NO_PROFILE);

    campaign.profiled().await;
    for invalid in [
        json!({ "paceCount": 0, "pacePer": "day" }),
        json!({ "paceCount": 2, "pacePer": "month" }),
        json!({ "paceCount": 2, "pacePer": "day", "goal": "popularity" }),
        json!({ "paceCount": 2, "pacePer": "day", "size": 0 }),
    ] {
        let (status, _) = campaign
            .call(Method::PUT, "/submission-campaign", Some(invalid.clone()))
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{invalid}");
    }
    let viewer = person_of(&acme, Role::Viewer);
    let request = Request::builder().method(Method::PUT).uri(&elsewhere);
    let (status, _) = server
        .send_built(&viewer, request, Some(pace.clone()), true)
        .await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "a viewer changes no campaign"
    );
    let saved = campaign.save(pace).await;
    let size = &saved["campaign"]["size"];
    assert_eq!(size, 25, "a campaign aims at 25 targets unless told");
    let proposed = targets_of(&saved).len();
    assert_eq!(
        proposed, 5,
        "every free directory is proposed below that size"
    );
}

#[tokio::test]
async fn saving_proposes_targets_and_keeps_the_decisions_of_the_person() {
    let (server, [acme, _], project) = ready().await;
    let campaign = Campaign {
        server: &server,
        workspace: &acme,
        project,
    };
    campaign.profiled().await;
    let saved = campaign
        .save(json!({ "size": 3, "paceCount": 2, "pacePer": "day" }))
        .await;
    assert_eq!(saved["campaign"]["goal"], "fit");
    assert_eq!(saved["campaign"]["paused"], false);
    let proposed = [
        "directory:bravo:proposed",
        "directory:charlie:proposed",
        "directory:delta:proposed",
    ];
    assert_eq!(
        targets_of(&saved),
        proposed,
        "a destination with an open entry is not proposed again"
    );
    let pace = json!({ "count": 2, "per": "day", "sent": 0, "remaining": 2 });
    assert_eq!(saved["pace"], pace);
    assert_eq!(
        saved["due"],
        json!([]),
        "proposed targets wait for the person"
    );

    let approved = campaign.decide("directory:charlie", "approve").await;
    assert_eq!(due_of(&approved), ["directory:charlie"]);
    assert_eq!(approved["due"][0]["next"], "prepare");
    assert_eq!(approved["due"][0]["destination"]["name"], "charlie");
    let dropped = campaign.decide("directory:bravo", "drop").await;
    assert_eq!(targets_of(&dropped)[0], "directory:bravo:dropped");
    for invalid in [
        json!({ "destinationId": "directory:bravo", "decision": "keep" }),
        json!({ "destinationId": "not a destination", "decision": "drop" }),
    ] {
        let (status, _) = campaign
            .call(
                Method::POST,
                "/submission-campaign/targets",
                Some(invalid.clone()),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{invalid}");
    }
    let unknown = json!({ "destinationId": "directory:unknown", "decision": "approve" });
    let (status, _) = campaign
        .call(Method::POST, "/submission-campaign/targets", Some(unknown))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let refreshed = campaign
        .save(json!({ "size": 3, "paceCount": 2, "pacePer": "day" }))
        .await;
    let kept = [
        "directory:bravo:dropped",
        "directory:charlie:approved",
        "directory:delta:proposed",
        "directory:echo:proposed",
    ];
    assert_eq!(
        targets_of(&refreshed),
        kept,
        "saving keeps decisions and fills the rest up to the size"
    );
}

#[tokio::test]
async fn approved_targets_come_due_as_the_pace_allows() {
    let (server, [acme, _], project) = ready().await;
    let campaign = Campaign {
        server: &server,
        workspace: &acme,
        project,
    };
    let (alpha, draft) = campaign.planned().await;
    let read = campaign.read().await;
    assert_eq!(read["due"][0]["next"], "approve");
    let entry = json!({ "id": draft, "state": "draft" });
    assert_eq!(read["due"][0]["submission"], entry);
    let approved = [
        "directory:bravo:dropped",
        "directory:charlie:approved",
        "directory:delta:approved",
        "directory:echo:approved",
    ];
    assert_eq!(targets_of(&read), approved);
    let first = ["directory:charlie", "directory:delta"];
    assert_eq!(
        due_of(&read),
        first,
        "the pace caps what comes due, in ranking order"
    );

    // An entry sent for the product, through the campaign or not, uses up the pace for its window.
    campaign.moved(draft, EntryState::Sent).await;
    server.went_out(&acme, project, draft, TEST_NOW).await;
    let earlier = TEST_NOW - Duration::days(3);
    server.went_out(&acme, project, alpha, earlier).await;
    let paced = campaign.read().await;
    let pace = json!({ "count": 2, "per": "day", "sent": 1, "remaining": 1 });
    assert_eq!(paced["pace"], pace);
    assert_eq!(due_of(&paced), ["directory:delta"]);
    assert_eq!(
        paced["targets"][1]["next"],
        Value::Null,
        "the entry of charlie went out"
    );
    let weekly = campaign
        .save(json!({ "size": 3, "paceCount": 2, "pacePer": "week" }))
        .await;
    let pace = json!({ "count": 2, "per": "week", "sent": 2, "remaining": 0 });
    assert_eq!(weekly["pace"], pace);
    assert_eq!(weekly["due"], json!([]));
}

#[tokio::test]
async fn a_destination_joins_at_the_end_and_a_pause_holds_everything() {
    let (server, [acme, _], project) = ready().await;
    let campaign = Campaign {
        server: &server,
        workspace: &acme,
        project,
    };
    campaign.planned().await;
    let added = campaign.decide("directory:foxtrot", "approve").await;
    let last = added["targets"].as_array().and_then(|all| all.last());
    let joined = last.map(|target| target["destinationId"].clone());
    assert_eq!(
        joined,
        Some(json!("directory:foxtrot")),
        "a destination outside the list joins it at the end"
    );
    let body = json!({ "size": 3, "paceCount": 5, "pacePer": "day", "paused": true });
    let paused = campaign.save(body).await;
    assert_eq!(paused["campaign"]["paused"], true);
    assert_eq!(paused["pace"]["remaining"], 5);
    assert_eq!(
        paused["due"],
        json!([]),
        "a paused campaign has nothing due"
    );

    // The goal orders the targets: a measured site leads when the campaign aims at authority.
    let body = json!({ "goal": "authority", "size": 3, "paceCount": 5, "pacePer": "day" });
    let authority = campaign.save(body).await;
    assert_eq!(authority["campaign"]["goal"], "authority");
    assert_eq!(authority["targets"][0]["destinationId"], "directory:echo");
    assert_eq!(authority["due"][0]["destinationId"], "directory:echo");
}

#[tokio::test]
async fn a_campaign_is_copied_with_its_drops_and_without_its_approvals() {
    let (server, [acme, birch], project) = ready().await;
    let source = Campaign {
        server: &server,
        workspace: &acme,
        project,
    };
    let other = Campaign {
        server: &server,
        workspace: &acme,
        project: server.project(&acme),
    };
    source.profiled().await;
    source
        .save(json!({ "size": 3, "paceCount": 2, "pacePer": "day" }))
        .await;
    source.decide("directory:charlie", "approve").await;
    source.decide("directory:bravo", "drop").await;
    let to_other = json!({ "projectIds": [other.project.uuid()] });
    let (status, refused) = source
        .call(
            Method::POST,
            "/submission-campaign/copies",
            Some(to_other.clone()),
        )
        .await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "a project without a product profile gets no campaign"
    );
    assert_eq!(refused["message"], NO_PROFILE);
    assert_eq!(
        other.read().await["campaign"],
        Value::Null,
        "nothing was copied"
    );

    other.profiled().await;
    let (status, copied) = source
        .call(
            Method::POST,
            "/submission-campaign/copies",
            Some(to_other.clone()),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{copied}");
    let copy = json!({ "projectId": other.project.uuid(), "proposed": 3, "dropped": 1 });
    assert_eq!(copied, json!({ "copies": [copy] }));
    let read = other.read().await;
    assert_eq!(read["campaign"]["size"], 3);
    assert_eq!(read["campaign"]["paceCount"], 2);
    assert_eq!(read["campaign"]["pacePer"], "day");
    let targets = [
        "directory:bravo:dropped",
        "directory:charlie:proposed",
        "directory:delta:proposed",
        "directory:echo:proposed",
    ];
    assert_eq!(
        targets_of(&read),
        targets,
        "the drop goes along, the approval stays with its own product"
    );
    let (status, again) = source
        .call(Method::POST, "/submission-campaign/copies", Some(to_other))
        .await;
    assert_eq!(status, StatusCode::OK, "{again}");
    assert_eq!(again["copies"][0]["dropped"], 0, "a drop is carried once");

    let elsewhere = server.project(&birch);
    let many: Vec<Uuid> = (0..21).map(|_| server.ids.next()).collect();
    let twice = other.project.uuid();
    for (asked, expected) in [
        (json!([]), StatusCode::BAD_REQUEST),
        (json!(many), StatusCode::BAD_REQUEST),
        (json!([twice, twice]), StatusCode::BAD_REQUEST),
        (json!([project.uuid()]), StatusCode::BAD_REQUEST),
        (json!([elsewhere.uuid()]), StatusCode::NOT_FOUND),
    ] {
        let body = json!({ "projectIds": asked });
        let (status, answer) = source
            .call(Method::POST, "/submission-campaign/copies", Some(body))
            .await;
        assert_eq!(status, expected, "{asked} {answer}");
    }
    let bare = Campaign {
        server: &server,
        workspace: &acme,
        project: server.project(&acme),
    };
    let body = json!({ "projectIds": [project.uuid()] });
    let (status, refused) = bare
        .call(Method::POST, "/submission-campaign/copies", Some(body))
        .await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "a project without a campaign has none to copy"
    );
    assert_eq!(refused["message"], NO_CAMPAIGN);
}

#[tokio::test]
async fn one_report_counts_the_entries_and_the_campaign_of_every_project() {
    let (server, [acme, birch], project) = ready().await;
    let campaign = Campaign {
        server: &server,
        workspace: &acme,
        project,
    };
    campaign.planned().await;
    let newer = server.project(&acme);
    let (status, report) = server
        .send(
            &operator_of(&acme),
            Method::GET,
            "/v1/submissions/overview",
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{report}");
    let nothing = json!({
        "prepared": 0, "sending": 0, "needsYou": 0, "sent": 0, "accepted": 0, "listed": 0, "closed": 0, "open": 0,
    });
    let first = json!({
        "projectId": newer.uuid(), "name": "Pg Bridge", "domain": "pg-bridge.example.com", "entries": nothing,
        "campaign": null,
    });
    let entries = json!({
        "prepared": 2, "sending": 0, "needsYou": 0, "sent": 0, "accepted": 0, "listed": 0, "closed": 0, "open": 2,
    });
    let brief = json!({
        "goal": "fit", "size": 3, "paceCount": 2, "pacePer": "day", "paused": false,
        "proposed": 0, "approved": 3, "dropped": 1,
    });
    let second = json!({
        "projectId": project.uuid(), "name": "Pg Bridge", "domain": "pg-bridge.example.com", "entries": entries,
        "campaign": brief,
    });
    assert_eq!(
        report,
        json!([first, second]),
        "the newest project comes first"
    );
    let (status, page) = server
        .send(
            &operator_of(&acme),
            Method::GET,
            "/v1/submissions/overview?limit=1&offset=1",
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert_eq!(page[0]["projectId"], json!(project.uuid()));
    let (status, theirs) = server
        .send(
            &operator_of(&birch),
            Method::GET,
            "/v1/submissions/overview",
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{theirs}");
    assert_eq!(
        theirs,
        json!([]),
        "another workspace sees none of these projects"
    );
}

/// The names of the destinations a list of recommendations holds, in order.
fn names_of(recommended: &Value) -> Vec<&str> {
    let items = recommended.as_array().map_or(&[][..], Vec::as_slice);
    let names = items
        .iter()
        .filter_map(|item| item["destination"]["name"].as_str());
    names.collect()
}

#[tokio::test]
async fn a_product_goes_to_at_most_two_sites_of_one_operator() {
    let [acme, _] = two_workspaces();
    let server = built(Setup {
        settings: vec![(DESTINATION_FILES, files("operators", &FAMILY))],
        ..Setup::default()
    })
    .await;
    let campaign = Campaign {
        server: &server,
        workspace: &acme,
        project: server.project(&acme),
    };
    campaign.profiled().await;
    let ranking = "/destination-recommendations?limit=10";
    let (_, ranked) = campaign.call(Method::GET, ranking, None).await;
    assert_eq!(
        names_of(&ranked),
        ["east", "north", "harbor", "south", "west"],
        "the third and the fourth site come last although they fit better"
    );
    let reasons = ranked[3]["reasons"].as_array().expect("reasons");
    assert_eq!(
        reasons.last().expect("a reason"),
        "Has the same operator as east and north. Pinler offers at most two sites of one operator for a product."
    );

    let wide = json!({ "size": 10, "paceCount": 2, "pacePer": "day" });
    let saved = campaign.save(wide.clone()).await;
    assert_eq!(
        targets_of(&saved),
        [
            "directory:east:proposed",
            "directory:north:proposed",
            "directory:harbor:proposed"
        ]
    );
    campaign.decide("directory:south", "approve").await;
    let approved = campaign.approve_all().await;
    assert_eq!(
        targets_of(&approved),
        [
            "directory:east:approved",
            "directory:north:proposed",
            "directory:harbor:approved",
            "directory:south:approved"
        ],
        "the third site of the operator waits for a decision"
    );
    let third = json!({ "destinationId": "directory:north", "decision": "approve" });
    let targets = "/submission-campaign/targets";
    let (status, refused) = campaign
        .call(Method::POST, targets, Some(third.clone()))
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(
        refused["message"],
        "This destination has the same operator as east and south. A submission plan goes to at most two sites of one operator."
    );
    campaign.decide("directory:east", "drop").await;
    campaign.decide("directory:north", "approve").await;
    let again = campaign.save(wide.clone()).await;
    assert_eq!(targets_of(&again).len(), 4, "west is not proposed: {again}");

    let other = Campaign {
        project: server.project(&acme),
        ..campaign
    };
    other.profiled().await;
    let removed = other.entered("directory:west", EntryState::Removed).await;
    let instead = format!("/submissions/{removed}/replacements");
    let (_, replacements) = other.call(Method::GET, &instead, None).await;
    assert_eq!(names_of(&replacements), ["east", "north", "harbor"]);
    other.entered("directory:south", EntryState::Sent).await;
    let saved = other.save(wide).await;
    assert_eq!(
        targets_of(&saved),
        ["directory:east:proposed", "directory:harbor:proposed"],
        "an open entry counts as one of the two"
    );
}

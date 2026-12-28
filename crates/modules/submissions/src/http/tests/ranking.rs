// SPDX-License-Identifier: Apache-2.0
//! The ranking of destinations, the replacements of an entry and the sites and lists the catalog does not cover: as
//! the old code answered on the cases in `tests/golden/submissions`, and through the operations of the module.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::Path;
use std::sync::{Arc, LazyLock};

use axum::http::{Method, StatusCode};
use ever_pinler_core::id::IdGenerator;
use ever_pinler_core::principal::{Role, Workspace};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_destination_api::Playbook;
use ever_pinler_destinations::check::read_playbook;
use ever_pinler_destinations::freshness::day;
use ever_pinler_destinations::{FactSource, in_load_order};
use ever_pinler_golden_cases::{GoldenError, cases, check_refusals};
use ever_pinler_projects_api::ProjectId;
use ever_pinler_research_data_api::testing::FakeResearchData;
use ever_pinler_research_data_api::{RunId, SiteReading};
use ever_pinler_submissions_api::{NO_PROFILE, ProductKind, RepositoryFacts};
use ever_pinler_test_utils::{CountedIds, TEST_NOW, operator_of, two_workspaces};
use sea_orm::ActiveValue::Set;
use sea_orm::{ActiveEnum as _, EntityTrait as _};
use serde::Deserialize;
use serde_json::{Number, Value, json};
use time::format_description::well_known::Rfc3339;
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use super::links::person_of;
use super::{Server, Setup, built, the_profile};
use crate::http::ranking::{CandidateView, LinkedListView, RecommendationView};
use crate::ranking::{
    Candidate, ListReading, NOT_REPLACEABLE, NoReplacements, OpenEntry, Product, Standing, Taken,
    UNKNOWN_GOAL, candidates, linked_lists, owned_hosts, rank, replacements, sites_to_measure,
};
use crate::summary::{CLOSED, Figures};
use crate::tables::event;
use crate::tables::kinds::{Goal, State as EntryState};

/// The made-up playbooks the old cases add to the shipped ones, for what no shipped one says yet: a review time, a
/// list that merged nothing, a chain of requirements and rules a product can miss.
fn extra_playbooks() -> Vec<Value> {
    let extra = |id: &str, name: &str, changes: Value| {
        let host = id.split_once(':').map_or(id, |(_, rest)| rest);
        let mut playbook = json!({
            "schemaVersion": 1, "id": id, "revision": 1, "kind": "directory", "name": name,
            "url": format!("https://{host}.example.com"), "topics": ["databases", "mcp"],
            "accepts": ["mcp-server", "cli"], "method": "web-form", "automation": "prepared",
            "form": { "url": format!("https://{host}.example.com/submit") },
            "policy": { "generatedText": "allowed" }, "verifiedAt": "2026-12-07",
        });
        if let (Some(members), Value::Object(more)) = (playbook.as_object_mut(), changes) {
            members.extend(more);
        }
        playbook
    };
    let review = |host: &str, days: u32, read: &str| json!({ "review": { "days": days, "source": format!("https://{host}.example.com/rules"), "readAt": read } });
    let mut slow = review("slow-review", 14, "2026-12-09");
    if let Some(members) = slow.as_object_mut() {
        members.insert("staleAfterDays".to_owned(), json!(30));
    }
    vec![
        extra(
            "directory:same-day-review",
            "Same Day Review",
            review("same-day-review", 0, "2026-12-08"),
        ),
        extra(
            "directory:next-day-review",
            "Next Day Review",
            review("next-day-review", 1, "2026-12-08"),
        ),
        extra("directory:slow-review", "Slow Review", slow),
        json!({
            "schemaVersion": 1, "id": "github:example-org/quiet-list", "revision": 1, "kind": "curated-list",
            "name": "Quiet List", "url": "https://github.com/example-org/quiet-list", "topics": ["databases"],
            "accepts": ["mcp-server", "library"], "method": "github-pull-request", "automation": "automatic",
            "target": { "layout": "markdown-list", "repository": "example-org/quiet-list", "file": "README.md",
                "sections": "by-heading", "ordering": "alphabetical" },
            "entry": { "template": "[{{name}}]({{url}}) - {{summary}}", "summaryMaxLength": 100 },
            "pullRequest": { "title": "Add {{name}}" },
            "throughput": { "mergedPullRequests90d": 0, "openPullRequests": 9, "measuredAt": "2026-12-01" },
            "policy": { "generatedText": "allowed" }, "verifiedAt": "2026-12-07",
        }),
        extra(
            "directory:needs-two",
            "Needs Two",
            json!({ "requires": [
            { "destination": "directory:same-day-review", "state": "accepted" },
            { "destination": "directory:not-in-catalogue", "state": "sent" },
        ] }),
        ),
        extra(
            "directory:strict-rules",
            "Strict Rules",
            json!({ "eligibility": [
            { "fact": "repository.stars", "min": 1000, "reason": "Needs a thousand stars." },
            { "fact": "repository.license", "present": true, "reason": "Needs a licence." },
        ] }),
        ),
    ]
}

fn json_files(root: &Path, folder: &Path, found: &mut BTreeMap<String, String>) {
    let entries = fs::read_dir(folder).expect("the folder of the catalog");
    for entry in entries {
        let path = entry.expect("an entry").path();
        if path.is_dir() {
            json_files(root, &path, found);
            continue;
        }
        if path.extension().is_some_and(|one| one == "json") {
            let place = path.strip_prefix(root).expect("a path in the catalog");
            let place = place.to_string_lossy().replace('\\', "/");
            found.insert(place, fs::read_to_string(&path).expect("a file"));
        }
    }
}

/// The playbooks the old code shipped, in the order they load in, then the made-up ones of the cases.
static CATALOGUE: LazyLock<Vec<Playbook>> = LazyLock::new(|| {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../packages/destinations/catalog");
    let mut files = BTreeMap::new();
    json_files(&root, &root, &mut files);
    let mut paths: Vec<String> = files.keys().cloned().collect();
    in_load_order(&mut paths);
    let shipped = paths.iter().map(|path| {
        let value: Value = serde_json::from_str(&files[path]).expect("JSON");
        read_playbook(&value).unwrap_or_else(|issues| panic!("{path}: {issues:?}"))
    });
    let extra = extra_playbooks()
        .into_iter()
        .map(|value| read_playbook(&value).unwrap_or_else(|issues| panic!("{value}: {issues:?}")));
    shipped.chain(extra).collect()
});

/// A profile as the old cases write it.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OldProfile {
    kind: ProductKind,
    summary: String,
    categories: Vec<String>,
    facts: Option<RepositoryFacts>,
    open_source: Option<bool>,
    website_url: Option<String>,
    repository_url: Option<String>,
}

impl OldProfile {
    fn product(&self) -> Product {
        Product {
            kind: self.kind,
            categories: self.categories.clone(),
            summary: self.summary.clone(),
            facts: FactSource {
                repository: self.facts.clone(),
                open_source: self.open_source,
            },
        }
    }
}

/// An entry as the old cases write it.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OldEntry {
    destination_id: String,
    state: String,
    id: String,
}

impl OldEntry {
    fn taken(&self) -> Taken {
        Taken {
            id: self.id.clone(),
            destination_id: self.destination_id.clone(),
            state: EntryState::parse(&self.state).expect("a state"),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OldReading {
    value: Number,
    read_at: String,
    run_id: String,
}

impl OldReading {
    /// The reading, its run named by the number after `run-`.
    fn reading(&self) -> SiteReading {
        let number = self
            .run_id
            .trim_start_matches("run-")
            .parse()
            .expect("a run number");
        SiteReading {
            value: self.value.clone(),
            read_at: day(&self.read_at).expect("a day"),
            run: RunId(Uuid::from_u128(number)),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OldFigures {
    referring_domains: Option<OldReading>,
    monthly_visits: Option<OldReading>,
}

/// What a project has in the old cases.
#[derive(Debug, Clone, Deserialize)]
struct Situation {
    open: Vec<OldEntry>,
    cited: HashMap<String, u64>,
    measured: HashMap<String, OldFigures>,
}

impl Situation {
    fn standing(&self, open: &[OldEntry]) -> Standing {
        let open = open
            .iter()
            .map(OldEntry::taken)
            .filter(|row| !CLOSED.contains(&row.state));
        let open = open.map(|row| {
            let entry = OpenEntry {
                id: row.id,
                state: row.state,
            };
            (row.destination_id, entry)
        });
        let measured = self.measured.iter().map(|(site, figures)| {
            let figures = Figures {
                referring_domains: figures.referring_domains.as_ref().map(OldReading::reading),
                monthly_visits: figures.monthly_visits.as_ref().map(OldReading::reading),
            };
            (site.clone(), figures)
        });
        Standing {
            open: open.collect(),
            cited: self.cited.clone(),
            measured: measured.collect(),
        }
    }
}

#[derive(Debug, Clone, Copy, Deserialize)]
struct Page {
    offset: usize,
    limit: usize,
}

impl Page {
    fn of<T>(self, items: Vec<T>) -> Vec<T> {
        items
            .into_iter()
            .skip(self.offset)
            .take(self.limit)
            .collect()
    }
}

fn moment(text: &str) -> OffsetDateTime {
    OffsetDateTime::parse(text, &Rfc3339).expect("a moment")
}

/// Names the runs of an answer as the old cases do: `run-` and their number.
fn named_runs(value: &mut Value) {
    match value {
        Value::Object(members) => {
            for (name, member) in members.iter_mut() {
                let run = member.as_str().and_then(|text| Uuid::parse_str(text).ok());
                match run {
                    Some(run) if name == "runId" => {
                        *member = json!(format!("run-{}", run.as_u128()));
                    }
                    _ => named_runs(member),
                }
            }
        }
        Value::Array(items) => items.iter_mut().for_each(named_runs),
        _ => {}
    }
}

/// The ranking as it is shown, its runs named as the old cases name them.
fn shown(ranked: Vec<crate::ranking::Ranked<'_>>, now: OffsetDateTime) -> Value {
    let views: Vec<RecommendationView> = ranked
        .into_iter()
        .map(|item| RecommendationView::of(item, now))
        .collect();
    let mut value = serde_json::to_value(views).expect("JSON");
    named_runs(&mut value);
    value
}

type Ranking = (Option<OldProfile>, Situation, String, String, Page);

#[test]
fn destinations_rank_as_before() -> Result<(), GoldenError> {
    check_refusals(
        cases!("submissions/recommend"),
        |(profile, situation, goal, now, page): Ranking| {
            let profile = profile.ok_or(NO_PROFILE)?;
            let goal = Goal::from_word(Some(&goal)).ok_or(UNKNOWN_GOAL)?;
            let now = moment(&now);
            let product = profile.product();
            let standing = situation.standing(&situation.open);
            let ranked = rank(&CATALOGUE, &product, &standing, goal, now);
            let sites = sites_to_measure(&CATALOGUE, product.kind, now);
            let asked =
                json!({ "siteMetrics": { "sites": sites, "until": null, "projectSite": null } });
            Ok::<_, &str>(
                json!({ "answer": shown(page.of(ranked), now), "asked": [asked], "unanswered": 0 }),
            )
        },
    )
}

/// The profile and the situation the old replacements were asked in: the first ranking of the cases with entries
/// under way and sites cited.
fn replacement_setting() -> (OldProfile, Situation) {
    let file: Value = serde_json::from_str(cases!("submissions/recommend").text).expect("JSON");
    let all = file["cases"].as_array().expect("cases");
    let wanted = "a server for databases, entries under way and sites cited";
    let case = all
        .iter()
        .find(|case| case["note"] == wanted)
        .expect("the case");
    let profile = serde_json::from_value(case["input"][0].clone()).expect("a profile");
    let situation = serde_json::from_value(case["input"][1].clone()).expect("a situation");
    (profile, situation)
}

#[test]
fn an_entry_taken_back_gets_the_old_replacements() -> Result<(), GoldenError> {
    let (profile, situation) = replacement_setting();
    let now = moment("2026-12-15T09:00:00.000Z");
    check_refusals(
        cases!("submissions/replacements"),
        |(rows, entry): (Vec<OldEntry>, String)| {
            let standing = situation.standing(&rows);
            let ranked = rank(&CATALOGUE, &profile.product(), &standing, Goal::Fit, now);
            let taken: Vec<Taken> = rows.iter().map(OldEntry::taken).collect();
            let chosen = replacements(ranked, &CATALOGUE, &taken, &entry);
            let chosen = chosen.map_err(|why| match why {
                NoReplacements::Missing => "Submission was not found.",
                NoReplacements::StillUsed => NOT_REPLACEABLE,
            })?;
            Ok::<_, &str>(shown(chosen, now))
        },
    )
}

type Cited = (String, Option<OldProfile>, BTreeMap<String, u64>, Page);

#[test]
fn the_cited_sites_without_a_playbook_are_the_old_ones() -> Result<(), GoldenError> {
    check_refusals(
        cases!("submissions/candidates"),
        |(domain, profile, cited, page): Cited| {
            let website = profile.and_then(|profile| profile.website_url);
            let owned = owned_hosts(&domain, website.as_deref());
            let cited = cited
                .into_iter()
                .map(|(site, citations)| Candidate { site, citations });
            let found = page.of(candidates(cited, &CATALOGUE, &owned));
            let views: Vec<CandidateView> = found.into_iter().map(CandidateView::of).collect();
            Ok::<_, &str>(views)
        },
    )
}

/// A stored reading of the lists a prepared list links to, as the old cases write it.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OldListEvent {
    submission_id: String,
    destination_id: String,
    detail: OldListDetail,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OldListDetail {
    linked_lists: Option<Vec<String>>,
}

#[test]
fn the_lists_prepared_lists_link_to_are_the_old_ones() -> Result<(), GoldenError> {
    check_refusals(
        cases!("submissions/linked-lists"),
        |(profile, rows, page): (Option<OldProfile>, Vec<OldListEvent>, Page)| {
            let readings = rows.into_iter().map(|row| ListReading {
                entry: row.submission_id,
                destination_id: row.destination_id,
                lists: row.detail.linked_lists.unwrap_or_default(),
            });
            let repository = profile.and_then(|profile| profile.repository_url);
            let found = linked_lists(readings, &CATALOGUE, repository.as_deref());
            let views: Vec<LinkedListView> =
                page.of(found).into_iter().map(LinkedListView::of).collect();
            Ok::<_, &str>(views)
        },
    )
}

#[test]
fn a_goal_is_read_as_before() -> Result<(), GoldenError> {
    check_refusals(
        cases!("submissions/goal-from"),
        |(word,): (Option<String>,)| {
            let goal = Goal::from_word(word.as_deref()).ok_or(UNKNOWN_GOAL)?;
            Ok::<_, &str>(goal.to_value())
        },
    )
}

/// The site of the made-up directory, which the research of the project cites and measured.
const DIRECTORY_SITE: &str = "directory.example.com";
pub(super) const LIST: &str = "github:example-org/awesome-databases";
const DIRECTORY: &str = "directory:example";

/// The research of the installation for the first project of the first workspace: the sites its answers cited and a
/// reading of the made-up directory's site.
pub(super) fn research(workspace: &Workspace) -> Arc<FakeResearchData> {
    let project = CountedIds::default().next();
    let fixture = json!({
        "now": "2026-12-15T09:00:00Z",
        "projects": [{ "id": project, "workspace": workspace.id, "domain": "pg-bridge.example.com" }],
        "runs": [],
        "cited_sites": {
            project.to_string(): [
                { "site": "github.com", "citations": 9 },
                { "site": "reviews.example.org", "citations": 5 },
                { "site": DIRECTORY_SITE, "citations": 3 },
                { "site": "docs.pg-bridge.example.com", "citations": 2 },
                { "site": "blog.example.net", "citations": 1 },
            ],
        },
        "site_readings": {
            project.to_string(): [{
                "site": DIRECTORY_SITE,
                "referring_domains": { "value": 900, "read_at": "2026-02-20", "run": Uuid::from_u128(7) },
            }],
        },
    });
    let fake = FakeResearchData::from_file(&fixture.to_string());
    Arc::new(fake.unwrap_or_else(|error| panic!("{error}")))
}

impl Server {
    pub(super) async fn read(&self, workspace: &Workspace, path: &str) -> (StatusCode, Value) {
        let caller = person_of(workspace, Role::Viewer);
        self.send(&caller, Method::GET, path, None).await
    }

    pub(super) async fn profiled(&self, workspace: &Workspace) -> ProjectId {
        let project = self.project(workspace);
        let caller = operator_of(workspace);
        let path = format!("/v1/projects/{}/profile", project.uuid());
        let (status, _) = self
            .send(&caller, Method::PUT, &path, Some(the_profile()))
            .await;
        assert_eq!(status, StatusCode::OK, "the profile is saved");
        project
    }

    /// A reading of the lists the file of an entry links to.
    pub(super) async fn lists_read(
        &self,
        workspace: &Workspace,
        project: ProjectId,
        entry: Uuid,
        lists: &[&str],
        at: OffsetDateTime,
    ) {
        let row = event::ActiveModel {
            id: Set(self.ids.next()),
            workspace_id: Set(workspace.id.uuid()),
            project_id: Set(project.uuid()),
            submission_id: Set(entry),
            kind: Set("prepared".to_owned()),
            state: Set(EntryState::Draft),
            from_state: Set(None),
            reason: Set(None),
            url: Set(None),
            link_read: Set(false),
            link: Set(None),
            indexable: Set(None),
            linked_lists: Set(Some(lists.iter().map(ToString::to_string).collect())),
            detail: Set(json!({})),
            created_at: Set(at),
        };
        let scope = TenantScope::for_workspace(workspace.id);
        let txn = self.database.app().await.tenant_txn(&scope).await;
        let txn = txn.expect("a transaction");
        event::Entity::insert(row)
            .exec_without_returning(txn.conn())
            .await
            .expect("an event");
        txn.commit().await.expect("committed");
    }
}

fn ids_of(answer: &Value) -> Vec<&str> {
    let Some(items) = answer.as_array() else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| item["destination"]["id"].as_str())
        .collect()
}

#[tokio::test]
async fn a_project_ranks_the_catalog_with_its_entries_and_its_research() {
    let [acme, other] = two_workspaces();
    let server = built(Setup {
        research_data: Some(research(&acme)),
        ..Setup::default()
    })
    .await;
    let project = server.profiled(&acme).await;
    let path = format!(
        "/v1/projects/{}/destination-recommendations",
        project.uuid()
    );
    let (status, ranked) = server.read(&acme, &path).await;
    assert_eq!(status, StatusCode::OK, "{ranked}");
    assert_eq!(
        ids_of(&ranked),
        [LIST, DIRECTORY],
        "the closed one is left out"
    );
    assert_eq!(ranked[0]["score"], 41);
    assert_eq!(
        ranked[0]["reasons"],
        json!([
            "Covers databases.",
            "Merged 9 outside pull requests in the 90 days to 2026-12-01.",
            "Pinler can send the entry after you approve it.",
            "Your product meets its published requirements.",
        ])
    );
    assert_eq!(
        ranked[0]["siteMetrics"],
        Value::Null,
        "a list on GitHub has no site of its own"
    );
    assert_eq!(ranked[1]["score"], 20);
    assert_eq!(
        ranked[1]["reasons"][0],
        "AI answers in this project cited directory.example.com 3 times in the last 90 days."
    );
    let metrics = &ranked[1]["siteMetrics"];
    assert_eq!(metrics["site"], DIRECTORY_SITE);
    assert_eq!(metrics["referringDomains"]["value"], 900);
    assert_eq!(metrics["referringDomains"]["readAt"], "2026-02-20");
    assert_eq!(metrics["monthlyVisits"], Value::Null);
    assert_eq!(ranked[1]["submission"], Value::Null);

    let (_, by_authority) = server.read(&acme, &format!("{path}?goal=authority")).await;
    assert_eq!(
        ids_of(&by_authority),
        [DIRECTORY, LIST],
        "the measured site leads"
    );
    let (_, second) = server
        .read(&acme, &format!("{path}?offset=1&limit=1"))
        .await;
    assert_eq!(ids_of(&second), [DIRECTORY]);

    let entry = server
        .in_state(&acme, project, LIST, EntryState::Sent)
        .await;
    let (_, with_entry) = server.read(&acme, &path).await;
    let expected = json!({ "id": entry.to_string(), "state": "sent" });
    assert_eq!(with_entry[0]["submission"], expected);

    let (status, refused) = server.read(&acme, &format!("{path}?goal=popularity")).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(refused["message"], UNKNOWN_GOAL);
    let bare = server.project(&acme);
    let bare_path = format!("/v1/projects/{}/destination-recommendations", bare.uuid());
    let (status, refused) = server.read(&acme, &bare_path).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(refused["message"], NO_PROFILE);
    let (status, _) = server.read(&other, &path).await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "another workspace reads nothing"
    );
}

#[tokio::test]
async fn an_entry_taken_back_is_replaced_by_the_next_destination() {
    let [acme, other] = two_workspaces();
    let server = built(Setup::default()).await;
    let project = server.profiled(&acme).await;
    let declined = server
        .in_state(&acme, project, LIST, EntryState::Declined)
        .await;
    let path = |entry: Uuid| {
        let project = project.uuid();
        format!("/v1/projects/{project}/submissions/{entry}/replacements")
    };
    let (status, replaced) = server.read(&acme, &path(declined)).await;
    assert_eq!(status, StatusCode::OK, "{replaced}");
    assert_eq!(ids_of(&replaced), [DIRECTORY], "the list itself is taken");
    assert_eq!(
        replaced[0]["siteMetrics"]["referringDomains"],
        Value::Null,
        "nothing measured"
    );

    let listed = server
        .in_state(&acme, project, DIRECTORY, EntryState::Listed)
        .await;
    let (status, refused) = server.read(&acme, &path(listed)).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(refused["message"], NOT_REPLACEABLE);
    let (status, refused) = server.read(&acme, &path(Uuid::from_u128(99))).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(refused["message"], "Submission was not found.");
    let (status, _) = server.read(&other, &path(declined)).await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "another workspace reads nothing"
    );
}

#[tokio::test]
async fn the_sites_and_lists_the_catalog_lacks_are_listed() {
    let [acme, _] = two_workspaces();
    let server = built(Setup {
        research_data: Some(research(&acme)),
        ..Setup::default()
    })
    .await;
    let project = server.profiled(&acme).await;
    let candidates = format!("/v1/projects/{}/destination-candidates", project.uuid());
    let (status, found) = server.read(&acme, &candidates).await;
    assert_eq!(status, StatusCode::OK, "{found}");
    let expected = json!([
        { "site": "reviews.example.org", "citations": 5 },
        { "site": "blog.example.net", "citations": 1 },
    ]);
    assert_eq!(
        found, expected,
        "GitHub, the catalog and the product's own sites are left out"
    );

    let lists = format!(
        "/v1/projects/{}/destination-candidates/lists",
        project.uuid()
    );
    let (status, none) = server.read(&acme, &lists).await;
    assert_eq!((status, none), (StatusCode::OK, json!([])));
    let entry = server
        .in_state(&acme, project, LIST, EntryState::Draft)
        .await;
    let older = TEST_NOW - Duration::days(2);
    server
        .lists_read(&acme, project, entry, &["example-org/older-only"], older)
        .await;
    let newest = [
        "example-org/Linked-One",
        "Example-Org/awesome-databases",
        "example-org/pg-bridge",
    ];
    server
        .lists_read(&acme, project, entry, &newest, TEST_NOW)
        .await;
    let (_, linked) = server.read(&acme, &lists).await;
    let expected = json!([{
        "repository": "example-org/Linked-One",
        "url": "https://github.com/example-org/Linked-One",
        "linkedFrom": [{ "id": LIST, "name": "Awesome Databases" }],
    }]);
    assert_eq!(
        linked, expected,
        "the newest reading alone, without the catalog and the product"
    );
}

#[tokio::test]
async fn without_research_nothing_is_cited_or_measured() {
    let [acme, _] = two_workspaces();
    let server = built(Setup::default()).await;
    let project = server.profiled(&acme).await;
    let path = format!(
        "/v1/projects/{}/destination-recommendations",
        project.uuid()
    );
    let (_, ranked) = server.read(&acme, &path).await;
    assert_eq!(ranked[1]["score"], 10);
    let metrics =
        json!({ "site": DIRECTORY_SITE, "referringDomains": null, "monthlyVisits": null });
    assert_eq!(ranked[1]["siteMetrics"], metrics);
    let candidates = format!("/v1/projects/{}/destination-candidates", project.uuid());
    let (status, found) = server.read(&acme, &candidates).await;
    assert_eq!((status, found), (StatusCode::OK, json!([])));
}

// SPDX-License-Identifier: Apache-2.0
//! What the founder of the public demo finds here: the profile of an invented product, and an entry at each step from
//! draft to listed.
//!
//! The host fills a demo in one transaction, and the projects of that transaction are seen by nobody else yet. So the
//! fill queues a job in it, which finds the project once the fill is kept. The entries are made by the functions that
//! make real ones, dated back. No page is read, nothing is sent, and no entry has a receipt, so nothing is followed.

use ever_pinler_auth::settings::DEMO_ROLES;
use ever_pinler_core::async_trait;
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::name::JobKind;
use ever_pinler_core::principal::{Workspace, WorkspaceKind};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::{DbErr, TenantTxn, Txn};
use ever_pinler_destination_api::{Automation, Method, Playbook};
use ever_pinler_destinations::{FactSource, PrepareInput, compare_names, prepare_submission};
use ever_pinler_jobs::{Job, JobDecl, JobError, JobHandler, NewJob};
use ever_pinler_module_api::{ModuleContext, PlanError};
use ever_pinler_projects_api::{MAX_PAGE, ProjectId, ProjectPage, Projects};
use ever_pinler_submissions_api::{Pricing, ProductKind, ProductProfile};
use sea_orm::ActiveValue::Set;
use serde_json::json;
use time::{Duration, OffsetDateTime};

use crate::build::{Built, Draft, entry_profile};
use crate::catalogue::destinations;
use crate::entries::{Happened, NewEntry, add, moved};
use crate::profiles::{self, Content};
use crate::tables::entry;
use crate::tables::kinds::{Route, State};

const FILL: JobKind = JobKind::from_static("fill-demo");
/// The role whose product is listed.
const ROLE: &str = "founder";
/// The host name of its invented site, by which its project is known.
const DOMAIN: &str = "tidepool.example";
/// How many days ago the profile was written, and the first entry prepared. Each later entry is two days younger.
const PROFILE_AGE: Duration = Duration::days(25);
const FIRST_AGE: Duration = Duration::days(24);
/// The time between two entries, and between two steps of one.
const STEP: Duration = Duration::days(2);

/// A step of an entry after its preparing.
#[derive(Debug, Clone, Copy)]
enum Step {
    Approved,
    Sent,
    /// A look at the destination found it there, with the reason a real look gives.
    Found(State, Option<&'static str>),
    Skipped,
}

const ACCEPTED: Step = Step::Found(State::Accepted, None);
const LISTED: Step = Step::Found(State::Listed, Some("shown"));
const DECLINED: Step = Step::Found(State::Declined, None);

/// The way of each entry, the oldest first.
const WAYS: [&[Step]; 7] = [
    &[Step::Approved, Step::Sent, ACCEPTED, LISTED],
    &[Step::Approved, Step::Sent, ACCEPTED],
    &[Step::Approved, Step::Sent],
    &[Step::Approved],
    &[],
    &[Step::Approved, Step::Sent, DECLINED],
    &[Step::Skipped],
];

/// Queues the entries of a demo workspace in the transaction that fills it, for the role that has a product.
pub(crate) async fn fill(
    cx: &ModuleContext,
    txn: &Txn,
    workspace: &Workspace,
) -> Result<(), PlanError> {
    let role = DEMO_ROLES.iter().find(|role| role.id == ROLE);
    if role.is_none_or(|role| role.workspace != workspace.name) {
        return Ok(());
    }
    let job = NewJob::about(FILL, workspace.id.uuid());
    cx.jobs().add(txn, job).await?;
    Ok(())
}

/// The job that adds them.
pub(crate) fn declared() -> JobDecl<ModuleContext> {
    JobDecl::new(FILL, FillDemo).also_on_a_demo()
}

/// Adds the profile and the entries of a demo workspace, once for each fill.
pub(crate) struct FillDemo;

#[async_trait]
impl JobHandler<ModuleContext> for FillDemo {
    async fn run(&self, cx: &ModuleContext, job: &Job) -> Result<(), JobError> {
        let workspace = cx.workspaces().get(WorkspaceId(job.record()?)).await?;
        let Some(workspace) = workspace.filter(|one| one.kind == WorkspaceKind::Demo) else {
            return Ok(());
        };
        let scope = TenantScope::for_workspace(workspace.id);
        let Ok(projects) = cx.service::<dyn Projects>(&scope).await else {
            return Ok(());
        };
        let page = ProjectPage {
            limit: MAX_PAGE,
            offset: 0,
        };
        let listed = projects.list(&cx.call(&workspace), page).await?;
        let Some(project) = listed.into_iter().find(|project| project.domain == DOMAIN) else {
            return Ok(());
        };
        let catalogue = destinations(cx).map_err(|problem| JobError::Permanent(problem.message))?;
        let now = cx.now();
        let txn = cx.txn(&scope).await?;
        // A visitor who was faster, or an earlier job of the same fill, has written a profile already.
        if profiles::find(&txn, project.id).await?.is_some() {
            return Ok(());
        }
        let saved = profiles::save(&txn, project.id, product(), now - PROFILE_AGE).await?;
        let Some(profile) = saved else {
            return Ok(());
        };
        let mut started = now - FIRST_AGE;
        for (playbook, steps) in chosen(catalogue.all()).into_iter().zip(WAYS) {
            enter(cx, &txn, (project.id, &profile), playbook, steps, started).await?;
            started += STEP;
        }
        txn.commit().await?;
        Ok(())
    }
}

/// The invented product.
fn product() -> Content {
    Content {
        name: "Tidepool".to_owned(),
        kind: ProductKind::Cli,
        summary: "Search and tail structured logs from the terminal with a query language close to SQL.".to_owned(),
        description: "Tidepool reads JSON and logfmt logs from files and streams, filters them with a short query language and serves the same queries to AI agents through a read-only server.".to_owned(),
        website_url: Some(format!("https://{DOMAIN}")),
        repository_url: None,
        license: Some("MIT".to_owned()),
        pricing: Pricing::OpenSource,
        open_source: true,
        categories: ["logging", "developer tools", "observability"]
            .map(str::to_owned)
            .to_vec(),
    }
}

/// The first destinations by name that take the product by a form or an issue and need no other listing first.
fn chosen(all: &[Playbook]) -> Vec<&Playbook> {
    let mut found: Vec<&Playbook> = all
        .iter()
        .filter(|playbook| playbook.accepts(ProductKind::Cli))
        .filter(|playbook| playbook.automation != Automation::Closed)
        .filter(|playbook| matches!(playbook.method, Method::WebForm | Method::GithubIssue))
        .filter(|playbook| playbook.requires.is_empty())
        .collect();
    found.sort_by(|one, other| compare_names(&one.name, &other.name));
    found.truncate(WAYS.len());
    found
}

/// Prepares the entry and takes it along its way. One with a problem stays the draft it is, as a real one would.
async fn enter(
    cx: &ModuleContext,
    txn: &TenantTxn,
    (project, profile): (ProjectId, &ProductProfile),
    playbook: &Playbook,
    steps: &[Step],
    started: OffsetDateTime,
) -> Result<(), JobError> {
    let words = entry_profile(profile);
    let facts = FactSource {
        repository: None,
        open_source: Some(profile.open_source),
    };
    let input = PrepareInput {
        playbook,
        profile: &words,
        kind: profile.kind,
        facts: &facts,
        section: None,
        file: None,
        path_exists: false,
        listed_in_search: false,
        entry: None,
        description: None,
        now: started,
    };
    let prepared = prepare_submission(&input);
    let prepared = prepared.map_err(|error| JobError::Permanent(error.to_string()))?;
    let built = Built {
        prepared,
        earlier: None,
        search: None,
        linked_lists: Vec::new(),
        list: None,
    };
    let new = NewEntry {
        id: cx.ids().next(),
        project,
        destination: &playbook.id,
        destination_revision: playbook.revision,
        profile_revision: profile.revision,
        draft: &Draft::default(),
        built: &built,
        request_key: None,
    };
    let mut entry = add(txn, new, cx.ids().next(), started).await?;
    let steps = if built.prepared.problems.is_empty() {
        steps
    } else {
        &[]
    };
    let mut at = started;
    for step in steps {
        let Some(row) = entry else {
            return Ok(());
        };
        at += STEP;
        entry = take(cx, txn, &row, (*step, playbook), at).await?;
    }
    Ok(())
}

async fn take(
    cx: &ModuleContext,
    txn: &TenantTxn,
    row: &entry::Model,
    (step, playbook): (Step, &Playbook),
    at: OffsetDateTime,
) -> Result<Option<entry::Model>, DbErr> {
    let mut change = entry::ActiveModel::default();
    let happened = match step {
        Step::Approved => {
            change.state = Set(State::Approved);
            change.approved_hash = Set(Some(row.content_hash.clone()));
            change.approved_at = Set(Some(at));
            Happened::new("approved").with("contentHash", json!(row.content_hash))
        }
        Step::Sent => {
            change.state = Set(State::Sent);
            change.route = Set(Some(Route::Manual));
            Happened::new("sent").with("route", json!("manual"))
        }
        Step::Found(state, reason) => {
            change.state = Set(state);
            Happened::new("checked")
                .from(row.state)
                .checked(reason.map(str::to_owned), playbook.url.clone())
        }
        Step::Skipped => {
            change.state = Set(State::Skipped);
            Happened::new("skipped").from(row.state)
        }
    };
    moved(txn, row, change, happened, cx.ids().next(), at).await
}

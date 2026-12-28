// SPDX-License-Identifier: Apache-2.0
//! A whole module, as small as one can be. It keeps words, tells others about a new one, and measures it in the
//! background.

use std::sync::Arc;

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::access::{AccessRule, PermissionDecl};
use ever_pinler_core::actor::Actor;
use ever_pinler_core::contract::{Answer, Call, CallError, Nothing};
use ever_pinler_core::id::{PersonId, WorkspaceId};
use ever_pinler_core::name::{
    AreaId, AuditType, EventType, JobKind, ModuleId, PermissionName, RecordKind, TableName,
    TaskName, ToolName, TurnKind,
};
use ever_pinler_core::principal::Role;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::record::RecordRef;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_core::{async_trait, contract};
use ever_pinler_db::{MigrationSet, TableDecl, TenantTxn, Txn};
use ever_pinler_events::{
    Audience, AuditDecl, AuditEntry, ConsumerDecl, Door, Event, EventConsumer, EventDecl,
    EventEnvelope,
};
use ever_pinler_http::{ApiResult, ModuleRouter, OperationPolicy, RequestKey, routes};
use ever_pinler_jobs::{Job, JobDecl, JobError, JobHandler, NewJob};
use ever_pinler_module_api::{
    DataPlan, ExportSink, FollowsRow, Module, ModuleContext, OpenPage, OpenRecords, Personal,
    PlanError, ServiceRegistrar, TurnDecl,
};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::tool::{ToolHints, ToolNote};
use ever_pinler_turns_api::{OpenTurn, OrderGroup, TurnForm};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::store;

const ID: ModuleId = ModuleId::from_static("words");
pub const ENTRIES: TableName = TableName::from_static("words_entries");
const MEASURE: JobKind = JobKind::from_static("measure");
const ADDED: AuditType = AuditType::from_static("words.entry.added");
const UNMEASURED: TurnKind = TurnKind::from_static("words.unmeasured");
const ENTRY: RecordKind = RecordKind::from_static("entry");
const MEASURE_ENTRIES: PermissionName = PermissionName::from_static("words.entries.measure");

/// A word was added.
#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WordAdded {
    /// The word.
    pub word_id: Uuid,
}

impl Event for WordAdded {
    const TYPE: EventType = EventType::from_static("words.entry.added.v1");
    const DESCRIPTION: &'static str = "Somebody added a word.";
    const AUDIENCES: &'static [Audience] = &[Audience::Parts, Audience::WebApp];

    fn record(&self) -> Option<Uuid> {
        Some(self.word_id)
    }
}

/// How many words a workspace has.
#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct WordCount {
    /// The number.
    pub words: u64,
}

contract! {
    /// What other modules may ask about words.
    pub trait Words = "words.counts" @ 1, Service {
        /// Counts the words of the workspace of the call.
        fn count(Nothing) -> WordCount as "count", resend Safe;
    }
}

/// The module.
pub struct WordsModule;

impl Module for WordsModule {
    fn id(&self) -> ModuleId {
        ID
    }

    fn manifest(&self) -> Manifest {
        Manifest::module(ID, "Words", "Keeps words.", Version::new(0, 1, 0)).provides::<dyn Words>()
    }

    fn migrations(&self) -> Option<MigrationSet> {
        let tables = vec![TableDecl::workspace(ENTRIES).entity(store::entry::Entity)];
        Some(MigrationSet::of_module(&ID, store::migrations, tables))
    }

    fn router(&self) -> ModuleRouter<ModuleContext> {
        let list = ToolNote::new(ToolName::from_static("list_words")).hints(ToolHints::reads());
        let add = ToolNote::new(ToolName::from_static("add_word")).hints(ToolHints::writes());
        let one = ToolNote::new(ToolName::from_static("get_word")).hints(ToolHints::reads());
        // The page of the example lists and adds words.
        let people = AccessRule::signed_in().browser_too();
        ModuleRouter::new()
            .route(
                routes!(list_words),
                OperationPolicy::new(people.clone(), list),
            )
            .route(routes!(get_word), OperationPolicy::new(people.clone(), one))
            .route(
                routes!(add_word),
                OperationPolicy::new(people.account_to("keep words"), add)
                    .request_key(RequestKey::StoredAnswer { required: false }),
            )
    }

    fn permissions(&self) -> Vec<PermissionDecl> {
        vec![PermissionDecl {
            name: MEASURE_ENTRIES,
            title: "Measure words".to_owned(),
            roles: vec![Role::Owner],
        }]
    }

    fn turns(&self) -> Vec<TurnDecl> {
        let form = TurnForm {
            kind: UNMEASURED,
            record: ENTRY,
            sentence: "How long is {word}?".to_owned(),
            button: "Measure".to_owned(),
            address: "/words/{record}".to_owned(),
            names_a_person: false,
            group: OrderGroup::ByHand,
            permission: MEASURE_ENTRIES,
            may_wait: true,
            area: AreaId::from_static("words"),
        };
        vec![TurnDecl::new(form, UnmeasuredWords).followed_by(HearsOfWords)]
    }

    fn jobs(&self) -> Vec<JobDecl<ModuleContext>> {
        vec![JobDecl::new(MEASURE, Measure)]
    }

    fn events(&self) -> Vec<EventDecl> {
        vec![EventDecl::of::<WordAdded>()]
    }

    fn consumers(&self) -> Vec<ConsumerDecl<ModuleContext>> {
        let name = TaskName::from_static("measure-new-words");
        vec![ConsumerDecl::of::<WordAdded>(name, MeasureNewWords)]
    }

    fn audit_entries(&self) -> Vec<AuditDecl> {
        vec![AuditDecl::new(ADDED, "Added a word")]
    }

    fn services(&self, registrar: &mut ServiceRegistrar) {
        registrar.provide::<dyn Words>(|cx| Arc::new(WordsService(cx.clone())));
    }

    fn data_plan(&self) -> Option<Arc<dyn DataPlan>> {
        Some(Arc::new(WordsData))
    }
}

/// A word to keep.
#[derive(Debug, Deserialize, ToSchema)]
pub struct AddWord {
    text: String,
}

/// A word.
#[derive(Debug, Serialize, ToSchema)]
pub struct WordView {
    id: Uuid,
    text: String,
    /// Its length. Absent until it was measured.
    length: Option<i32>,
}

impl From<store::Entry> for WordView {
    fn from(entry: store::Entry) -> Self {
        Self {
            id: entry.id,
            text: entry.text,
            length: entry.length,
        }
    }
}

/// Lists the words of the workspace.
#[utoipa::path(
    get,
    path = "/v1/words",
    operation_id = "listWords",
    responses((status = 200, body = Vec<WordView>))
)]
async fn list_words(
    State(cx): State<ModuleContext>,
    caller: SignedIn,
) -> ApiResult<Json<Vec<WordView>>> {
    let txn = cx.txn(&caller.scope()).await?;
    let entries = store::list(&txn).await?;
    Ok(Json(entries.into_iter().map(WordView::from).collect()))
}

/// One word of the workspace.
#[utoipa::path(
    get,
    path = "/v1/words/{id}",
    operation_id = "getWord",
    params(("id" = Uuid, Path, description = "The id of the word.")),
    responses((status = 200, body = WordView))
)]
async fn get_word(
    State(cx): State<ModuleContext>,
    caller: SignedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<WordView>> {
    let txn = cx.txn(&caller.scope()).await?;
    let entry = store::one(&txn, id).await?;
    let entry = entry.ok_or_else(|| Problem::not_found("Word not found."))?;
    Ok(Json(entry.into()))
}

/// Adds a word.
#[utoipa::path(
    post,
    path = "/v1/words",
    operation_id = "addWord",
    request_body = AddWord,
    responses((status = 201, body = WordView))
)]
async fn add_word(
    State(cx): State<ModuleContext>,
    caller: SignedIn,
    Json(body): Json<AddWord>,
) -> ApiResult<(StatusCode, Json<WordView>)> {
    let text = body.text.trim();
    if text.is_empty() {
        return Err(Problem::bad_request("Enter a word.").into());
    }
    let txn = cx.txn(&caller.scope()).await?;
    let entry = store::add(&txn, cx.ids().next(), text, cx.now()).await?;
    let added = WordAdded { word_id: entry.id };
    cx.events().emit(&txn, &added).await?;
    let written = AuditEntry::by_caller(ADDED, &caller.0, Door::Api).about(entry.id);
    cx.audit().write(&txn, written).await?;
    txn.commit().await?;
    Ok((StatusCode::CREATED, Json(entry.into())))
}

struct MeasureNewWords;

#[async_trait]
impl EventConsumer<ModuleContext, WordAdded> for MeasureNewWords {
    async fn consume(
        &self,
        cx: &ModuleContext,
        event: WordAdded,
        envelope: &EventEnvelope,
    ) -> Result<(), JobError> {
        let Some(scope) = envelope.scope() else {
            return Ok(());
        };
        let txn = cx.txn(&scope).await?;
        let job = NewJob::about(MEASURE, event.word_id).key(envelope.id.to_string());
        cx.jobs().add(&txn, job).await?;
        txn.commit().await?;
        Ok(())
    }
}

struct Measure;

#[async_trait]
impl JobHandler<ModuleContext> for Measure {
    async fn run(&self, cx: &ModuleContext, job: &Job) -> Result<(), JobError> {
        let txn = cx.txn(&job.scope()?).await?;
        store::measure(&txn, job.record()?).await?;
        txn.commit().await?;
        Ok(())
    }
}

struct UnmeasuredWords;

#[async_trait]
impl OpenRecords for UnmeasuredWords {
    async fn page(
        &self,
        cx: &ModuleContext,
        txn: &TenantTxn,
        page: &OpenPage,
    ) -> ApiResult<Vec<OpenTurn>> {
        assert_eq!(cx.module(), &ID, "the context of this module");
        let waiting = store::hold_unmeasured(txn, page.after, page.limit).await?;
        let rows = waiting.into_iter().map(|entry| OpenTurn {
            kind: UNMEASURED,
            record: RecordRef::new(ID, ENTRY, entry.id),
            project: page.project,
            values: [("word".to_owned(), entry.text)].into(),
            due_at: None,
            for_whom: None,
            contact: None,
        });
        Ok(rows.collect())
    }
}

/// Writes what it heard into the word, so a test can read it.
struct HearsOfWords;

#[async_trait]
impl FollowsRow for HearsOfWords {
    async fn later(
        &self,
        cx: &ModuleContext,
        txn: &TenantTxn,
        record: &RecordRef,
        until: OffsetDateTime,
        _: &Actor,
    ) -> ApiResult<()> {
        if until <= cx.now() {
            return Err(Problem::bad_request("Choose a day that comes.").into());
        }
        store::rename(txn, record.id, "later").await?;
        Ok(())
    }

    async fn give(
        &self,
        _: &ModuleContext,
        txn: &TenantTxn,
        record: &RecordRef,
        to: Option<PersonId>,
        _: &Actor,
    ) -> ApiResult<()> {
        let text = if to.is_some() { "given" } else { "free" };
        store::rename(txn, record.id, text).await?;
        Ok(())
    }
}

struct WordsService(ModuleContext);

#[async_trait]
impl Words for WordsService {
    async fn count(&self, call: &Call, _: Nothing) -> Answer<WordCount> {
        let workspace = call
            .workspace
            .ok_or_else(|| CallError::permanent("no_workspace", "the call names no workspace"))?;
        let scope = TenantScope::for_workspace(workspace.id);
        let counted = async { store::count(&self.0.txn(&scope).await?).await };
        let words = counted
            .await
            .map_err(|error| CallError::retry("database", error.to_string()))?;
        Ok(WordCount { words })
    }
}

struct WordsData;

#[async_trait]
impl DataPlan for WordsData {
    fn tables(&self) -> Vec<TableName> {
        vec![ENTRIES]
    }

    fn personal(&self) -> Personal {
        Personal::Nothing("It keeps words of a dictionary.")
    }

    async fn export(
        &self,
        _: &ModuleContext,
        txn: &Txn,
        workspace: WorkspaceId,
        sink: &mut dyn ExportSink,
    ) -> Result<(), PlanError> {
        for entry in store::all_of(txn, workspace).await? {
            sink.row(&ENTRIES, serde_json::to_value(entry)?).await?;
        }
        Ok(())
    }

    async fn erase(
        &self,
        _: &ModuleContext,
        txn: &Txn,
        workspace: WorkspaceId,
    ) -> Result<(), PlanError> {
        Ok(store::erase(txn, workspace).await?)
    }

    async fn relocate(
        &self,
        _: &ModuleContext,
        txn: &Txn,
        from: WorkspaceId,
        to: WorkspaceId,
    ) -> Result<(), PlanError> {
        Ok(store::relocate(txn, from, to).await?)
    }
}

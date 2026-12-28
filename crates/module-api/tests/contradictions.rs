// SPDX-License-Identifier: Apache-2.0
//! A module in which nothing fits together. Every contradiction has to be named.

use std::sync::Arc;

use ever_pinler_core::access::AccessRule;
use ever_pinler_core::contract::{ContractRef, Nothing};
use ever_pinler_core::declaration::Declaration;
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::name::{
    AreaId, DeclName, EventType, JobKind, ModuleId, PermissionName, RecordKind, TableName, ToolName,
};
use ever_pinler_core::principal::Principal;
use ever_pinler_core::{async_trait, contract};
use ever_pinler_db::{MigrationSet, NoPolicy, TableDecl, TenantTxn, Txn};
use ever_pinler_events::{Audience as Heard, Event, EventDecl};
use ever_pinler_http::{ApiResult, ModuleRouter, OperationPolicy, routes};
use ever_pinler_jobs::{Job, JobDecl, JobError, JobHandler};
use ever_pinler_module_api::{
    DataPlan, Erasing, ExportSink, Holds, HoldsDecl, InUse, Module, ModuleContext, OnePerson,
    OpenPage, OpenRecords, PersonPlan, Personal, PlanError, ServiceRegistrar, TurnDecl, UseDecl,
    module_problems,
};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::tool::{HandlerTurn, ToolNote};
use ever_pinler_projects_api::ProjectId;
use ever_pinler_turns_api::OpenTurn;
use ever_pinler_turns_api::testing::forms;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

contract! {
    /// Does nothing.
    trait Idle = "example.idle" @ 1, Service {
        /// Does nothing once.
        fn idle(Nothing) -> Nothing as "idle", resend Safe;
    }
}

#[derive(Serialize, Deserialize, JsonSchema)]
struct Foreign {
    title: String,
}

impl Event for Foreign {
    const TYPE: EventType = EventType::from_static("other.thing.done.v1");
    const DESCRIPTION: &'static str = "Belongs to another module.";
    const AUDIENCES: &'static [Heard] = &[];

    fn record(&self) -> Option<Uuid> {
        None
    }
}

/// Something a module says for a feature of others.
#[derive(Debug, Serialize, Deserialize, JsonSchema)]
struct Remark<const MAJOR: u16> {
    name: DeclName,
    words: String,
}

impl<const MAJOR: u16> Declaration for Remark<MAJOR> {
    const DECLARATION: ContractRef = ContractRef::from_static("example.remark", MAJOR);
    type Asked = Nothing;
    type Answer = Nothing;

    fn name(&self) -> &DeclName {
        &self.name
    }

    fn problems(&self) -> Vec<String> {
        let is_empty = self.words.is_empty();
        is_empty
            .then(|| "it has no words".to_owned())
            .into_iter()
            .collect()
    }
}

struct Idler;

#[async_trait]
impl JobHandler<ModuleContext> for Idler {
    async fn run(&self, _: &ModuleContext, _: &Job) -> Result<(), JobError> {
        Ok(())
    }
}

#[async_trait]
impl Holds for Idler {
    async fn read(
        &self,
        _: &ModuleContext,
        _: &Principal,
        _: ProjectId,
        _: &[Uuid],
        _: usize,
    ) -> ApiResult<InUse> {
        Ok(InUse::default())
    }
}

#[async_trait]
impl OpenRecords for Idler {
    async fn page(
        &self,
        _: &ModuleContext,
        _: &TenantTxn,
        _: &OpenPage,
    ) -> ApiResult<Vec<OpenTurn>> {
        Ok(Vec::new())
    }
}

#[utoipa::path(get, path = "/v1/broken", operation_id = "readBroken")]
async fn read_broken() {}

#[utoipa::path(post, path = "/v1/broken", operation_id = "changeBroken")]
async fn change_broken() {}

struct Broken;

impl Module for Broken {
    fn id(&self) -> ModuleId {
        ModuleId::from_static("broken")
    }

    fn manifest(&self) -> Manifest {
        let id = ModuleId::from_static("whole");
        Manifest::module(id, "Broken", "Fits nowhere.", Version::new(0, 1, 0))
            .provides::<dyn Idle>()
            .declares::<Remark<2>>()
    }

    fn migrations(&self) -> Option<MigrationSet> {
        let tables = vec![
            TableDecl::workspace(TableName::from_static("broken_parts")),
            TableDecl::workspace(TableName::from_static("whole_parts")),
        ];
        Some(MigrationSet::of_module(&self.id(), Vec::new, tables))
    }

    fn router(&self) -> ModuleRouter<ModuleContext> {
        let permission = PermissionName::from_static("broken.parts.change");
        let note = || ToolNote::new(ToolName::from_static("touch")).handler(HandlerTurn::Before);
        let access = AccessRule::signed_in();
        let changes = access.clone().needs(permission);
        ModuleRouter::new()
            .route(routes!(read_broken), OperationPolicy::new(access, note()))
            .route(
                routes!(change_broken),
                OperationPolicy::new(changes, note()),
            )
    }

    fn jobs(&self) -> Vec<JobDecl<ModuleContext>> {
        let idle = || JobDecl::new(JobKind::from_static("idle"), Idler);
        vec![idle(), idle()]
    }

    fn events(&self) -> Vec<EventDecl> {
        vec![EventDecl::of::<Foreign>()]
    }

    /// A kind of a module `notes`.
    fn turns(&self) -> Vec<TurnDecl> {
        let [needs_answer, ..] = forms();
        vec![TurnDecl::new(needs_answer, Idler)]
    }

    fn uses(&self) -> Vec<UseDecl> {
        let copy = UseDecl {
            name: DeclName::from_static("whole.copy"),
            from_module: self.id(),
            from: RecordKind::from_static("part"),
            makes: RecordKind::from_static("part"),
            button: "Copy".to_owned(),
            address: "/parts/new".to_owned(),
            permission: PermissionName::from_static("broken.parts.copy"),
            area: AreaId::from_static("parts"),
        };
        vec![copy]
    }

    fn holds(&self) -> Vec<HoldsDecl> {
        let part = HoldsDecl {
            of_module: self.id(),
            of: RecordKind::from_static("part"),
            record: RecordKind::from_static("machine"),
            title: "Machines".to_owned(),
            holds: Arc::new(Idler),
        };
        vec![part.clone(), part]
    }

    fn services(&self, registrar: &mut ServiceRegistrar) {
        for words in ["It is broken", ""] {
            registrar.says(Remark::<1> {
                name: DeclName::from_static("whole.remark"),
                words: words.to_owned(),
            });
        }
    }
}

#[test]
fn every_contradiction_is_named() {
    let module: Arc<dyn Module> = Arc::new(Broken);
    let problems = module_problems(module.as_ref(), &Version::new(0, 1, 0));
    let expected = [
        "the manifest names whole, the module is broken",
        "event other.thing.done.v1 starts with the id of another module",
        "other.thing.done.v1.title is free text; use an id, a list of values or x-public",
        "job idle is declared twice",
        "example.idle@1 is in the manifest and not registered",
        "table whole_parts does not start with broken_",
        "table broken_parts holds data of workspaces and no data plan covers it",
        "table whole_parts holds data of workspaces and no data plan covers it",
        "a route needs the undeclared permission broken.parts.change",
        "turn notes.needs-answer starts with the id of another module",
        "turn notes.needs-answer needs the undeclared permission notes.decide",
        "hold machine of broken.part is declared twice",
        "use whole.copy starts with the id of another module",
        "use whole.copy needs the undeclared permission broken.parts.copy",
        "use whole.copy has an address without a page or without {from}",
        "example.remark@1 whole.remark starts with the id of another module",
        "example.remark@1 whole.remark starts with the id of another module",
        "example.remark@1 whole.remark is declared twice",
        "example.remark@1 whole.remark: it has no words",
        "example.remark@2 is in the manifest and not declared",
        "example.remark@1 is declared and not in the manifest",
        "tool touch is declared twice",
        "the note of touch names a handler that is not declared",
    ];
    assert_eq!(problems, expected);
}

struct NamedLikeTheHost;

impl Module for NamedLikeTheHost {
    fn id(&self) -> ModuleId {
        ModuleId::from_static("host")
    }

    fn manifest(&self) -> Manifest {
        Manifest::module(self.id(), "Host", "Takes a name.", Version::new(0, 1, 0))
    }
}

/// Its tables and jobs would mix with those of the server.
#[test]
fn no_module_is_called_like_the_server() {
    let problems = module_problems(&NamedLikeTheHost, &Version::new(0, 1, 0));
    assert_eq!(problems, ["the id host belongs to the server itself"]);
}

mod ledger {
    use sea_orm::entity::prelude::*;

    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "ledger_entries")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) workspace_id: Uuid,
    }

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub(crate) enum Relation {}

    impl ActiveModelBehavior for ActiveModel {}
}

/// Its table has no row policy, for the whole installation adds it up, and every row names a workspace.
struct Ledger;

impl Module for Ledger {
    fn id(&self) -> ModuleId {
        ModuleId::from_static("ledger")
    }

    fn manifest(&self) -> Manifest {
        Manifest::module(self.id(), "Ledger", "Adds up.", Version::new(0, 1, 0))
    }

    fn migrations(&self) -> Option<MigrationSet> {
        let name = TableName::from_static("ledger_entries");
        let entries =
            TableDecl::listed(name, NoPolicy::Installation, "The installation adds it up.");
        let tables = vec![entries.entity(ledger::Entity)];
        Some(MigrationSet::of_module(&self.id(), Vec::new, tables))
    }
}

/// Without a row policy a table still holds data of workspaces when its rows name one, so a data plan must cover it.
#[test]
fn a_table_whose_rows_name_a_workspace_needs_a_data_plan_without_a_row_policy() {
    let problems = module_problems(&Ledger, &Version::new(0, 1, 0));
    let uncovered = "table ledger_entries holds data of workspaces and no data plan covers it";
    assert_eq!(problems, [uncovered]);
}

mod album {
    use sea_orm::entity::prelude::*;

    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "album_pictures")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) painted_by: String,
        pub(crate) contact_id: Option<Uuid>,
    }

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub(crate) enum Relation {}

    impl ActiveModelBehavior for ActiveModel {}
}

/// It keeps one table of the installation.
struct Album(TableDecl);

impl Module for Album {
    fn id(&self) -> ModuleId {
        ModuleId::from_static("album")
    }

    fn manifest(&self) -> Manifest {
        Manifest::module(self.id(), "Album", "Keeps pictures.", Version::new(0, 1, 0))
    }

    fn migrations(&self) -> Option<MigrationSet> {
        Some(MigrationSet::of_module(
            &self.id(),
            Vec::new,
            vec![self.0.clone()],
        ))
    }
}

/// Nobody could take the person out of its rows.
#[test]
fn a_table_that_never_changes_names_no_person() {
    let pictures = || {
        let name = TableName::from_static("album_pictures");
        TableDecl::listed(name, NoPolicy::Installation, "Everybody sees them.")
    };
    let problems = |table| module_problems(&Album(table), &Version::new(0, 1, 0));
    assert_eq!(problems(pictures().entity(album::Entity)), [] as [&str; 0]);
    let person = "the rows of album_pictures never change and album_pictures.contact_id names a person, who can be erased";
    assert_eq!(
        problems(pictures().entity(album::Entity).frozen()),
        [person]
    );
    let hidden = "the rows of album_pictures never change and it does not show its columns";
    assert_eq!(problems(pictures().frozen()), [hidden]);
}

/// It keeps one table about whoever its author says.
#[derive(Clone)]
struct Guests {
    manifest: Manifest,
    personal: Personal,
}

impl Guests {
    fn new(personal: Personal) -> Self {
        let id = ModuleId::from_static("guests");
        let manifest = Manifest::module(id, "Guests", "Seats people.", Version::new(0, 1, 0));
        Self { manifest, personal }
    }

    fn problems(&self) -> Vec<String> {
        module_problems(self, &Version::new(0, 1, 0))
    }
}

const SEATS: TableName = TableName::from_static("guests_seats");

impl Module for Guests {
    fn id(&self) -> ModuleId {
        ModuleId::from_static("guests")
    }

    fn manifest(&self) -> Manifest {
        self.manifest.clone()
    }

    fn migrations(&self) -> Option<MigrationSet> {
        let tables = vec![TableDecl::workspace(SEATS)];
        Some(MigrationSet::of_module(&self.id(), Vec::new, tables))
    }

    fn data_plan(&self) -> Option<Arc<dyn DataPlan>> {
        Some(Arc::new(self.clone()))
    }
}

#[async_trait]
impl DataPlan for Guests {
    fn tables(&self) -> Vec<TableName> {
        vec![SEATS]
    }

    fn personal(&self) -> Personal {
        self.personal.clone()
    }

    async fn export(
        &self,
        _: &ModuleContext,
        _: &Txn,
        _: WorkspaceId,
        _: &mut dyn ExportSink,
    ) -> Result<(), PlanError> {
        Ok(())
    }

    async fn erase(&self, _: &ModuleContext, _: &Txn, _: WorkspaceId) -> Result<(), PlanError> {
        Ok(())
    }

    async fn relocate(
        &self,
        _: &ModuleContext,
        _: &Txn,
        _: WorkspaceId,
        _: WorkspaceId,
    ) -> Result<(), PlanError> {
        Ok(())
    }
}

#[async_trait]
impl PersonPlan for Idler {
    async fn export_person(
        &self,
        _: &ModuleContext,
        _: &TenantTxn,
        _: &OnePerson,
        _: &mut dyn ExportSink,
    ) -> Result<(), PlanError> {
        Ok(())
    }

    async fn erase_person(
        &self,
        _: &ModuleContext,
        _: &TenantTxn,
        _: &OnePerson,
    ) -> Result<Erasing, PlanError> {
        Ok(Erasing::Done)
    }
}

/// Its rows would stay when a person is erased, and nobody would notice. Which contracts it names does not matter: a name
/// comes in with a text or a result just as well.
#[test]
fn a_module_with_data_says_what_it_holds_about_people() {
    let problems = |personal| Guests::new(personal).problems();
    let silent = "its data plan does not say what it holds about people";
    assert_eq!(problems(Personal::Unsaid), [silent]);
    let why = "its data plan says that nothing is about people and not why";
    assert_eq!(problems(Personal::Nothing(" ")), [why]);
    let look = "its data plan cannot be asked about people and does not say where to look";
    assert_eq!(problems(Personal::NotAsked("")), [look]);
    for said in [
        Personal::Nothing("It keeps the seats of a room."),
        Personal::NotAsked("Look at the seats."),
        Personal::Held(Arc::new(Idler)),
    ] {
        assert_eq!(problems(said), [] as [&str; 0]);
    }
}

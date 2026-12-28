// SPDX-License-Identifier: Apache-2.0
//! The tables of the host about modules, plugins, workspaces and projects. The list of workspaces itself is in
//! `crates/db`, because every table with data of workspaces points at it.

pub(crate) mod accounts;
pub(crate) mod erase_modules;
pub(crate) mod erases;
pub(crate) mod orders;
pub(crate) mod parts;
mod plan;
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "the menu of a project and its switches read and write them, in the next change"
    )
)]
pub(crate) mod projects;

use ever_pinler_core::async_trait;
use ever_pinler_core::name::TableName;
use ever_pinler_core::principal::Workspace;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::{Db, DbErr, MigrationSet, NoPolicy, TableDecl, TenantTxn, workspaces};

use crate::records::{PartRecords, SavedParts};

pub use plan::PartsPlan;

/// The migrations of these tables.
#[must_use]
pub fn migration_set() -> MigrationSet {
    let orders = "It says which workspace is erased, moved or filled for the demo, and outlives the workspace.";
    let [menus, areas, project_parts] = projects::declared();
    MigrationSet::of_host(
        "parts",
        || {
            vec![
                Box::new(parts::CreateParts),
                Box::new(orders::CreateOrders),
                Box::new(orders::AddFailures),
                Box::new(accounts::CreateAccounts),
                Box::new(erases::CreateErases),
                Box::new(erase_modules::CreateEraseModules),
                Box::new(projects::CreateProjects),
            ]
        },
        vec![
            TableDecl::workspace(TableName::from_static(parts::TABLE)).entity(parts::Entity),
            TableDecl::workspace(TableName::from_static(accounts::TABLE)).entity(accounts::Entity),
            TableDecl::listed(
                TableName::from_static(orders::TABLE),
                NoPolicy::Installation,
                orders,
            )
            .entity(orders::Entity),
            TableDecl::workspace(TableName::from_static(erases::TABLE)).entity(erases::Entity),
            TableDecl::workspace(TableName::from_static(erase_modules::TABLE))
                .entity(erase_modules::Entity),
            menus,
            areas,
            project_parts,
        ],
    )
}

/// Reads what workspaces saved from the tables of the host.
#[derive(Debug, Clone)]
pub struct PartTable {
    db: Db,
}

impl PartTable {
    /// Over these connections.
    #[must_use]
    pub const fn new(db: Db) -> Self {
        Self { db }
    }
}

#[async_trait]
impl PartRecords for PartTable {
    async fn saved(&self, scope: &TenantScope) -> Result<SavedParts, DbErr> {
        let txn = self.db.tenant_txn(scope).await?;
        let saved = saved_in(&txn).await?;
        txn.commit().await?;
        Ok(saved)
    }

    async fn workspace(
        &self,
        scope: &TenantScope,
    ) -> Result<Option<(Workspace, SavedParts)>, DbErr> {
        let txn = self.db.tenant_txn(scope).await?;
        let workspace = workspaces::by_id(&txn, scope.workspace()).await?;
        let saved = saved_in(&txn).await?;
        txn.commit().await?;
        Ok(workspace.map(|workspace| (workspace, saved)))
    }
}

/// What a workspace saved about its parts, with the accounts beside the first ones.
async fn saved_in(txn: &TenantTxn) -> Result<SavedParts, DbErr> {
    let mut saved = parts::all(txn).await?;
    for (part, more) in accounts::all(txn).await? {
        saved.entry(part).or_default().more = more;
    }
    Ok(saved)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use ever_pinler_core::id::{ContactId, IdGenerator as _, SystemIds, WorkspaceId};
    use ever_pinler_core::name::PartId;
    use ever_pinler_db::testing::{Leak, Probe, TestDatabase};
    use ever_pinler_db::{DbErr, TenantTxn};
    use ever_pinler_module_api::{OnePerson, PersonErase};
    use ever_pinler_projects_api::ProjectId;
    use ever_pinler_test_utils::{CountedIds, TEST_NOW, two_workspaces};
    use ever_pinler_vault::Sealed;
    use serde_json::{Map, json};

    use super::erase_modules::ModuleState;
    use super::erases::OpenErase;
    use super::orders::{self, OpenOrder, OpenWork};
    use super::parts::{self, Change};
    use super::*;
    use crate::records::{SavedArea, SavedProject, SavedStart};

    const NOTES: PartId = PartId::from_static("notes");

    async fn fill(txn: &TenantTxn) -> Result<(), DbErr> {
        let workspace = txn.scope().workspace().uuid();
        let settings = Map::from_iter([("whose".to_owned(), json!(workspace))]);
        let sealed = Some(Sealed(workspace.as_bytes().to_vec()));
        for change in [
            Change::Switch(true),
            Change::Settings(settings),
            Change::Account(sealed),
        ] {
            parts::change(txn, &NOTES, change, TEST_NOW).await?;
        }
        let more = Sealed(workspace.as_bytes().to_vec());
        accounts::save(txn, &NOTES, MORE, "Shop", more, TEST_NOW).await?;
        order_an_erase(txn).await?;
        fill_project(txn).await
    }

    /// Both workspaces chose something for a project with the same id, so nothing but the workspace keeps them apart.
    const PROJECT: uuid::Uuid = uuid::Uuid::from_u128(11);

    async fn fill_project(txn: &TenantTxn) -> Result<(), DbErr> {
        let start = SavedStart {
            answers: vec![txn.scope().workspace().to_string()],
            chosen_at: Some(TEST_NOW),
        };
        projects::menus::save(txn, PROJECT, start, TEST_NOW).await?;
        projects::areas::show(txn, PROJECT, "press", false, TEST_NOW).await?;
        projects::areas::used(txn, PROJECT, "content", TEST_NOW).await?;
        projects::parts::switch(txn, PROJECT, &NOTES, false, TEST_NOW).await
    }

    /// The id of an account beside the first one.
    const MORE: uuid::Uuid = uuid::Uuid::from_u128(7);

    async fn remove_more(txn: &TenantTxn) -> Result<bool, DbErr> {
        accounts::remove(txn, &NOTES, MORE).await
    }

    #[tokio::test]
    async fn two_workspaces_never_see_what_the_other_one_saved() -> Result<(), Leak> {
        let database = TestDatabase::migrated([migration_set()]).await;
        let probe = Probe::start(&database, fill).await?;
        probe.read("everything", parts::all).await?;
        let held = async |txn: &TenantTxn| parts::held(txn, &NOTES, TEST_NOW).await;
        probe.read("one part", held).await?;
        probe.write("holding one part", held).await?;
        let off = async |txn: &TenantTxn| {
            parts::change(txn, &NOTES, Change::Switch(false), TEST_NOW).await
        };
        probe.write("switching it off", off).await?;
        probe
            .read("the accounts beside the first", accounts::all)
            .await?;
        let more = async |txn: &TenantTxn| accounts::one(txn, &NOTES, MORE).await;
        probe.read("one account beside the first", more).await?;
        probe
            .write("removing an account beside the first", remove_more)
            .await?;
        let project = async |txn: &TenantTxn| projects::saved(txn, PROJECT).await;
        probe.read("what was chosen for a project", project).await?;
        probe.write("choosing for a project", fill_project).await?;
        probe.write("everything that can be saved", fill).await
    }

    /// Orders to erase somebody. One module was asked and failed.
    async fn order_an_erase(txn: &TenantTxn) -> Result<OpenErase, DbErr> {
        let open = OpenErase {
            id: SystemIds.next(),
            workspace: txn.scope().workspace(),
            person: OnePerson {
                ids: vec![ContactId(CountedIds::nth(3))],
                project: Some(ProjectId(CountedIds::nth(4))),
                before: None,
            },
            ordered_at: TEST_NOW,
            modules: BTreeMap::new(),
        };
        let order = PersonErase {
            id: open.id,
            person: open.person.clone(),
            ordered_at: open.ordered_at,
        };
        erases::place(txn, open.workspace, order).await?;
        let state = ModuleState {
            failed: 1,
            problem: Some("no answer".to_owned()),
            next_at: Some(TEST_NOW),
            ..ModuleState::default()
        };
        erase_modules::note_module(txn, &open, "notes", state).await?;
        Ok(open)
    }

    #[tokio::test]
    async fn two_workspaces_never_see_whom_the_other_one_erases() -> Result<(), Leak> {
        let database = TestDatabase::migrated([migration_set()]).await;
        let probe = Probe::start(&database, fill).await?;
        let orders = TableName::from_static(erases::TABLE);
        for id in probe.ids_of_the_other(&orders).await? {
            let order = async |txn: &TenantTxn| erases::one(txn, id).await;
            probe.read("an order by its id", order).await?;
            let modules =
                async |txn: &TenantTxn| erase_modules::of(txn, txn.scope().workspace(), id).await;
            probe.read("how far the modules are", modules).await?;
        }
        Ok(())
    }

    #[tokio::test]
    async fn an_erase_is_read_back_as_it_was_ordered_until_it_is_done() -> Result<(), DbErr> {
        let database = TestDatabase::migrated([migration_set()]).await;
        let [acme, _] = two_workspaces();
        let scope = TenantScope::for_workspace(acme.id);
        let txn = database.app().await.tenant_txn(&scope).await?;
        let ordered = order_an_erase(&txn).await?;
        txn.commit().await?;

        let owner = database.owner().await;
        let txn = owner.txn().await?;
        let open = erases::open_erases(&txn).await?;
        let [erase] = open.as_slice() else {
            panic!("one order, not {open:?}");
        };
        assert_eq!((erase.id, erase.workspace), (ordered.id, acme.id));
        assert_eq!(erase.person, ordered.person);
        let failed = &erase.modules["notes"];
        assert_eq!((failed.failed, failed.next_at), (1, Some(TEST_NOW)));
        assert_eq!(failed.problem.as_deref(), Some("no answer"));

        let gone = ModuleState {
            gone_at: Some(TEST_NOW),
            is_over: true,
            ..ModuleState::default()
        };
        erase_modules::note_module(&txn, erase, "notes", gone.clone()).await?;
        let again = erases::open_erases(&txn).await?;
        assert_eq!(again[0].modules["notes"], gone, "the failure is forgotten");
        erases::finish_erase(&txn, erase, TEST_NOW).await?;
        assert_eq!(erases::open_erases(&txn).await?, []);
        Ok(())
    }

    #[tokio::test]
    async fn a_project_nobody_chose_for_has_nothing_saved() -> Result<(), DbErr> {
        let database = TestDatabase::migrated([migration_set()]).await;
        let [acme, birch] = two_workspaces();
        let db = database.app().await;
        let txn = db.tenant_txn(&TenantScope::for_workspace(acme.id)).await?;
        fill_project(&txn).await?;
        let other_project = CountedIds::nth(5);
        let nothing = SavedProject::default();
        assert_eq!(projects::saved(&txn, other_project).await?, nothing);
        txn.commit().await?;
        let txn = db.tenant_txn(&TenantScope::for_workspace(birch.id)).await?;
        assert_eq!(projects::saved(&txn, PROJECT).await?, nothing);
        Ok(())
    }

    #[tokio::test]
    async fn a_use_brings_an_area_in_once_and_never_back() -> Result<(), DbErr> {
        let database = TestDatabase::migrated([migration_set()]).await;
        let [acme, _] = two_workspaces();
        let db = database.app().await;
        let txn = db.tenant_txn(&TenantScope::for_workspace(acme.id)).await?;
        let later = TEST_NOW + time::Duration::days(1);
        let area = |in_menu, first_used_at| SavedArea {
            in_menu,
            first_used_at,
        };
        let of = async |name: &str| {
            projects::areas::of(&txn, PROJECT)
                .await
                .map(|all| all[name])
        };

        projects::areas::used(&txn, PROJECT, "content", TEST_NOW).await?;
        projects::areas::used(&txn, PROJECT, "content", later).await?;
        assert_eq!(of("content").await?, area(true, Some(TEST_NOW)));

        projects::areas::show(&txn, PROJECT, "content", false, later).await?;
        projects::areas::used(&txn, PROJECT, "content", later).await?;
        assert_eq!(of("content").await?, area(false, Some(TEST_NOW)));

        projects::areas::show(&txn, PROJECT, "press", false, TEST_NOW).await?;
        projects::areas::used(&txn, PROJECT, "press", later).await?;
        assert_eq!(of("press").await?, area(false, Some(later)));
        projects::areas::show(&txn, PROJECT, "press", true, later).await?;
        assert_eq!(of("press").await?, area(true, Some(later)));
        Ok(())
    }

    #[tokio::test]
    async fn a_second_answer_and_a_second_switch_replace_the_first() -> Result<(), DbErr> {
        let database = TestDatabase::migrated([migration_set()]).await;
        let [acme, _] = two_workspaces();
        let db = database.app().await;
        let txn = db.tenant_txn(&TenantScope::for_workspace(acme.id)).await?;
        fill_project(&txn).await?;
        let unanswered = SavedStart {
            answers: Vec::new(),
            chosen_at: None,
        };
        projects::menus::save(&txn, PROJECT, unanswered.clone(), TEST_NOW).await?;
        projects::parts::switch(&txn, PROJECT, &NOTES, true, TEST_NOW).await?;
        let saved = projects::saved(&txn, PROJECT).await?;
        assert_eq!(saved.start, Some(unanswered));
        assert_eq!(saved.parts, BTreeMap::from([(NOTES, true)]));
        Ok(())
    }

    #[tokio::test]
    async fn a_change_leaves_the_rest_of_the_row_as_it_was() -> Result<(), DbErr> {
        let database = TestDatabase::migrated([migration_set()]).await;
        let [acme, _] = two_workspaces();
        let scope = TenantScope::for_workspace(acme.id);
        let db = database.app().await;
        let txn = db.tenant_txn(&scope).await?;
        fill(&txn).await?;
        parts::change(&txn, &NOTES, Change::Switch(false), TEST_NOW).await?;
        txn.commit().await?;
        let saved = PartTable::new(db.clone()).saved(&scope).await?;
        let notes = &saved[&NOTES];
        assert_eq!(notes.on, Some(false));
        assert_eq!(notes.settings["whose"], json!(acme.id.uuid()));
        assert!(notes.account.is_some());

        let txn = db.tenant_txn(&scope).await?;
        parts::change(&txn, &NOTES, Change::Account(None), TEST_NOW).await?;
        txn.commit().await?;
        let records = PartTable::new(db);
        let (workspace, saved) = records.workspace(&scope).await?.expect("the workspace");
        assert_eq!(workspace, acme);
        assert!(saved[&NOTES].account.is_none());
        assert_eq!(saved[&NOTES].on, Some(false));
        let nobody = TenantScope::for_workspace(WorkspaceId(CountedIds::nth(1)));
        assert_eq!(records.workspace(&nobody).await?, None);
        Ok(())
    }

    #[tokio::test]
    async fn an_order_counts_once_its_transaction_is_kept() -> Result<(), DbErr> {
        let database = TestDatabase::migrated([migration_set()]).await;
        let [acme, birch] = two_workspaces();
        let db = database.app().await;
        let erase = OpenWork::Erase(acme.id);
        let txn = db.plain_txn().await?;
        orders::place(&txn, CountedIds::nth(1), erase, TEST_NOW).await?;
        txn.rollback().await?;
        let txn = db.plain_txn().await?;
        assert_eq!(orders::open_orders(&txn).await?, []);

        let move_on = OpenWork::Move {
            from: birch.id,
            to: acme.id,
        };
        orders::place(&txn, CountedIds::nth(3), erase, TEST_NOW).await?;
        orders::place(&txn, CountedIds::nth(2), move_on, TEST_NOW).await?;
        let order = |count, work| OpenOrder {
            id: CountedIds::nth(count),
            work,
            ordered_at: TEST_NOW,
            failed: 0,
            next_at: None,
        };
        let expected = [order(2, move_on), order(3, erase)];
        assert_eq!(orders::open_orders(&txn).await?, expected);
        assert!(orders::finish_order(&txn, CountedIds::nth(2), TEST_NOW).await?);
        let again = orders::finish_order(&txn, CountedIds::nth(2), TEST_NOW).await?;
        assert!(!again, "it is done");
        assert_eq!(orders::open_orders(&txn).await?, [order(3, erase)]);

        let open = order(3, erase);
        for failed in 1..=2 {
            let failed_before = OpenOrder {
                failed: failed - 1,
                ..open
            };
            orders::postpone_order(&txn, &failed_before, "no answer", TEST_NOW).await?;
            let expected = OpenOrder {
                failed,
                next_at: Some(TEST_NOW),
                ..open
            };
            assert_eq!(orders::open_orders(&txn).await?, [expected]);
        }
        Ok(())
    }

    /// A fill of the demo is read back as it was placed, waits until it is done, and counts as a fill from then on.
    #[tokio::test]
    async fn a_fill_of_the_demo_is_read_back_and_counts_once_it_is_done() -> Result<(), DbErr> {
        let database = TestDatabase::migrated([migration_set()]).await;
        let [acme, birch] = two_workspaces();
        let db = database.app().await;
        let txn = db.plain_txn().await?;
        let fill = OpenWork::FillDemo(acme.id);
        orders::place(&txn, CountedIds::nth(1), fill, TEST_NOW).await?;
        let placed = OpenOrder {
            id: CountedIds::nth(1),
            work: fill,
            ordered_at: TEST_NOW,
            failed: 0,
            next_at: None,
        };
        assert_eq!(orders::open_orders(&txn).await?, [placed]);
        assert!(orders::fill_waits(&txn, acme.id).await?);
        assert!(!orders::fill_waits(&txn, birch.id).await?);
        assert!(!orders::demos_filled(&txn, &[acme.id]).await?, "it waits");

        assert!(orders::finish_order(&txn, CountedIds::nth(1), TEST_NOW).await?);
        assert!(!orders::fill_waits(&txn, acme.id).await?);
        assert!(orders::demos_filled(&txn, &[acme.id]).await?);
        let erase = OpenWork::Erase(birch.id);
        orders::place(&txn, CountedIds::nth(2), erase, TEST_NOW).await?;
        assert!(orders::finish_order(&txn, CountedIds::nth(2), TEST_NOW).await?);
        let both = orders::demos_filled(&txn, &[acme.id, birch.id]).await?;
        assert!(!both, "an erase fills nothing");
        Ok(())
    }
}

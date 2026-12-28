// SPDX-License-Identifier: Apache-2.0
//! What the marks of a workspace tell and what they do not, and who is who after a move.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use ever_pinler_core::env::Env;
use ever_pinler_core::id::{IdGenerator as _, SystemIds};
use ever_pinler_core::name::WorkspaceName;
use ever_pinler_core::principal::{Workspace, WorkspaceKind};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::testing::{Role, Sent, TestDatabase};
use ever_pinler_db::{Db, workspaces};
use ever_pinler_module_api::testing::TestHost;
use ever_pinler_module_api::{DataPlan as _, Module as _};
use ever_pinler_test_utils::{TEST_NOW, two_workspaces};
use ever_pinler_vault::MasterKeyVault;

use super::*;
use crate::PeopleModule;
use crate::data::PeoplePlan;
use crate::tables::tests::{a_person, a_source};

/// A database with the tables of this module, and the module over it with a vault that seals.
pub(crate) async fn running() -> (TestDatabase, ModuleContext) {
    let (database, host) = hosted(Role::Runtime).await;
    let cx = host.context(&PeopleModule);
    (database, cx)
}

/// The same with the host around the module.
pub(crate) async fn hosted(role: Role) -> (TestDatabase, TestHost) {
    let database = TestDatabase::migrated(PeopleModule.migrations()).await;
    let host = TestHost::new(database.app_as(role).await).vault(a_vault());
    (database, host)
}

/// The same with a list of every statement the module sends.
pub(crate) async fn counted() -> (TestDatabase, TestHost, Sent) {
    let database = TestDatabase::migrated(PeopleModule.migrations()).await;
    let (app, sent) = database.app_counted().await;
    let host = TestHost::new(app).vault(a_vault());
    (database, host, sent)
}

/// A vault that seals.
fn a_vault() -> Arc<MasterKeyVault> {
    let variables = [("PINLER_CREDENTIALS_SECRET", "7a".repeat(32))];
    let variables = variables.map(|(name, value)| (name.to_owned(), value));
    let env: Env<std::collections::HashMap<String, String>> = Env::from_source(variables.into());
    let sealing = env.declared(&MasterKeyVault::variables());
    let vault = MasterKeyVault::read(&sealing.expect("its variables"));
    Arc::new(vault.expect("a key"))
}

pub(crate) async fn begin(db: &Db, workspace: WorkspaceId) -> TenantTxn {
    let scope = TenantScope::for_workspace(workspace);
    db.tenant_txn(&scope).await.expect("a transaction")
}

fn an_address(text: &str) -> Address {
    Address::parse(text).expect("an address")
}

/// The id the workspace of a transaction has for an address, made when it has none.
pub(crate) async fn id_of(cx: &ModuleContext, txn: &TenantTxn, address: &str) -> Uuid {
    let address = an_address(address);
    let behind = find_or_make(cx, txn, Who::Address(&address), false).await;
    behind.expect("an id").id
}

/// What a workspace says when a project adds somebody, or when they sign up themselves.
async fn asked(cx: &ModuleContext, workspace: WorkspaceId, by_themselves: bool) -> Behind {
    let txn = begin(cx.db(), workspace).await;
    let ann = an_address("ann@example.com");
    let behind = find_or_make(cx, &txn, Who::Address(&ann), by_themselves).await;
    txn.commit().await.expect("kept");
    behind.expect("an answer")
}

/// Somebody who was erased in a workspace that moved in here: its key, and the mark made with it.
pub(crate) async fn erased_elsewhere(cx: &ModuleContext, txn: &TenantTxn, address: &str) {
    let workspace = txn.scope().workspace();
    let key = new_token::<32>().expect("a key");
    let sealed = cx.vault().seal(&sealed_for(workspace), &key);
    let sealed = sealed.expect("sealed").0;
    let mark = Key::open(cx.vault(), workspace, sealed.clone()).expect("the key");
    let key = former_key::ActiveModel {
        workspace_id: Set(workspace.uuid()),
        id: Set(SystemIds.next()),
        mark_key: Set(sealed),
    };
    let key = former_key::Entity::insert(key).exec_with_returning(txn.conn());
    let erased = contact::ActiveModel {
        workspace_id: Set(workspace.uuid()),
        id: Set(SystemIds.next()),
        kind: Set(contact::Kind::Address),
        mark: Set(mark.address(&an_address(address)).0),
        former_key: Set(Some(key.await.expect("the key").id)),
        erased: Set(contact::Erased::Yes),
    };
    let erased = contact::Entity::insert(erased).exec_without_returning(txn.conn());
    erased.await.expect("their row");
}

/// Adds somebody to a new project of a workspace, and says which one it is and which id they have.
async fn add(cx: &ModuleContext, workspace: WorkspaceId, address: &str) -> (Uuid, Uuid) {
    let txn = begin(cx.db(), workspace).await;
    let id = id_of(cx, &txn, address).await;
    let person = person::ActiveModel {
        address: Set(Some(address.to_owned())),
        first_address: Set(Some(address.to_owned())),
        ..a_person(&txn, id)
    };
    let project = person.project_id.clone().take().expect("a project");
    let added = person::Entity::insert(person).exec_without_returning(txn.conn());
    added.await.expect("a person");
    let source = crate::tables::source::Entity::insert(a_source(&txn, project, id));
    let source = source.exec_without_returning(txn.conn());
    source.await.expect("a source");
    txn.commit().await.expect("kept");
    (project, id)
}

async fn moved(cx: &ModuleContext, database: &TestDatabase, from: WorkspaceId, to: WorkspaceId) {
    let owner = database.owner().await;
    let txn = owner.txn().await.expect("a transaction");
    let moved = PeoplePlan.relocate(cx, &txn, from, to).await;
    moved.expect("moved");
    txn.commit().await.expect("kept");
}

/// One more workspace that knows nothing of the others.
async fn another_workspace(database: &TestDatabase) -> WorkspaceId {
    let id = WorkspaceId(SystemIds.next());
    let name = format!("team-{}", id.uuid().simple());
    let workspace = Workspace {
        id,
        name: WorkspaceName::parse(name).expect("a name"),
        kind: WorkspaceKind::Team,
    };
    let owner = database.owner().await;
    let txn = owner.txn().await.expect("a transaction");
    let added = workspaces::add(&txn, &workspace, TEST_NOW).await;
    assert!(added.expect("a workspace"), "it is new");
    txn.commit().await.expect("kept");
    id
}

async fn note_erased(txn: &TenantTxn, id: Uuid) {
    note(txn, id, contact::Erased::Yes).await;
}

async fn note(txn: &TenantTxn, id: Uuid, state: contact::Erased) {
    let said = contact::Entity::update_many()
        .col_expr(contact::Column::Erased, Expr::value(state))
        .filter(contact::Column::Id.eq(id))
        .exec(txn.conn())
        .await;
    assert_eq!(said.expect("written").rows_affected, 1);
}

async fn everybody(txn: &Txn, workspace: WorkspaceId) -> Vec<contact::Model> {
    let rows = contact::Entity::find().filter(contact::Column::WorkspaceId.eq(workspace.uuid()));
    rows.all(txn.conn()).await.expect("an answer")
}

#[tokio::test]
async fn the_mark_of_one_address_differs_between_two_workspaces() {
    let (_database, cx) = running().await;
    let [acme, birch] = two_workspaces().map(|workspace| workspace.id);
    let mia = an_address("mia@example.com");
    let of = async |workspace| {
        let txn = begin(cx.db(), workspace).await;
        let marks = Marks::of(&cx, &txn).await.expect("the marks");
        txn.commit().await.expect("kept");
        marks
    };
    let (first, second, again) = (of(acme).await, of(birch).await, of(acme).await);
    let [first, second, again] = [first.own, second.own, again.own];
    assert!(first.address(&mia) == again.address(&mia), "found again");
    assert!(first.address(&mia) != second.address(&mia), "not elsewhere");
    assert_eq!(first.address(&mia).0.len(), 32);
    assert!(first.address(&mia) != first.address(&an_address("mio@example.com")));

    let login = first.login("Code.Example.com", "MiaWrites");
    assert!(login == first.login("code.example.com", "miawrites"));
    assert!(login != first.login("code.example.com", "miawrote"));
    assert!(login != first.login("other.example.com", "miawrites"));
    let as_login = first.login("mia@example.com", "");
    assert!(as_login != first.address(&mia), "the two kinds never meet");
}

#[tokio::test]
async fn two_first_people_at_once_get_one_key() {
    let (_database, cx) = running().await;
    let acme = two_workspaces()[0].id;
    let mia = an_address("mia@example.com");
    let first = begin(cx.db(), acme).await;
    let mark = Marks::of(&cx, &first).await.expect("the marks");
    let mark = mark.own.address(&mia);
    let beside = tokio::spawn({
        let (cx, mia) = (cx.clone(), mia.clone());
        async move {
            let txn = begin(cx.db(), acme).await;
            let marks = Marks::of(&cx, &txn).await.expect("the marks");
            txn.commit().await.expect("kept");
            marks.own.address(&mia)
        }
    });
    first.commit().await.expect("kept");
    assert!(beside.await.expect("it ended") == mark);
}

/// Without its key a workspace would take everybody for new, erased people too. So it stops, and nothing makes another.
#[tokio::test]
async fn a_key_that_does_not_open_is_never_replaced() {
    let (database, cx) = running().await;
    let acme = two_workspaces()[0].id;
    let without = TestHost::new(database.app().await).context(&PeopleModule);
    let txn = begin(without.db(), acme).await;
    let refused = Marks::of(&without, &txn).await.err();
    assert!(matches!(refused, Some(NoMarks::Key(VaultError::NoKey))));
    drop(txn);

    let txn = begin(cx.db(), acme).await;
    let row = workspace::ActiveModel {
        workspace_id: Set(acme.uuid()),
        mark_key: Set(vec![1; 61]),
    };
    let added = workspace::Entity::insert(row).exec_without_returning(txn.conn());
    added.await.expect("a key that is none");
    let refused = Marks::of(&cx, &txn).await.err();
    assert!(matches!(
        refused,
        Some(NoMarks::Key(VaultError::DoesNotOpen))
    ));
    let kept = key_of(&txn, acme).await.expect("an answer");
    assert_eq!(kept.expect("the row").mark_key, vec![1; 61]);
}

#[tokio::test]
async fn a_workspace_without_people_takes_every_mark_as_it_is() {
    let (database, cx) = running().await;
    let [acme, birch] = two_workspaces().map(|workspace| workspace.id);
    let txn = begin(cx.db(), acme).await;
    let mia = id_of(&cx, &txn, "mia@example.com").await;
    let gone = id_of(&cx, &txn, "gone@example.com").await;
    note_erased(&txn, gone).await;
    txn.commit().await.expect("kept");

    let owner = database.owner().await;
    let txn = owner.txn().await.expect("a transaction");
    PeoplePlan
        .relocate(&cx, &txn, acme, birch)
        .await
        .expect("moved");
    txn.commit().await.expect("kept");

    let txn = begin(cx.db(), birch).await;
    assert_eq!(id_of(&cx, &txn, "mia@example.com").await, mia);
    assert_eq!(id_of(&cx, &txn, "gone@example.com").await, gone);
    let rows = everybody(&txn, birch).await;
    let erased = rows.iter().find(|row| row.id == gone);
    assert_eq!(erased.expect("their row").erased, contact::Erased::Yes);
    let txn = begin(cx.db(), acme).await;
    assert!(key_of(&txn, acme).await.expect("an answer").is_none());
    assert_eq!(everybody(&txn, acme).await.len(), 0);
}

/// Each workspace has a key of its own here, so the marks of the one that goes mean nothing in the other.
#[tokio::test]
async fn somebody_both_workspaces_know_becomes_one() {
    let (database, cx) = running().await;
    let [acme, birch] = two_workspaces().map(|workspace| workspace.id);
    let add = async |workspace, address: &str| add(&cx, workspace, address).await;
    let (_, there) = add(birch, "both@example.com").await;
    let (of_both, both) = add(acme, "both@example.com").await;
    let (of_new, new) = add(acme, "new@example.com").await;
    let (_, unwanted) = add(birch, "gone@example.com").await;
    let (of_gone, gone) = add(acme, "gone@example.com").await;
    let txn = begin(cx.db(), birch).await;
    leave::forget(&txn, birch, unwanted).await.expect("erased");
    note_erased(&txn, unwanted).await;
    txn.commit().await.expect("kept");
    // Her address is another one by now, and the one she had still leads to her.
    let (of_moved, moved) = add(acme, "before@example.com").await;
    let txn = begin(cx.db(), acme).await;
    person::Entity::update_many()
        .col_expr(person::Column::Address, Expr::value("now@example.com"))
        .filter(person::Column::ContactId.eq(moved))
        .exec(txn.conn())
        .await
        .expect("another address");
    txn.commit().await.expect("kept");
    // Somebody no project knows any more.
    let txn = begin(cx.db(), acme).await;
    id_of(&cx, &txn, "nobody@example.com").await;
    txn.commit().await.expect("kept");

    let owner = database.owner().await;
    let txn = owner.txn().await.expect("a transaction");
    PeoplePlan
        .relocate(&cx, &txn, acme, birch)
        .await
        .expect("moved");
    let id_in = async |project: Uuid| {
        let rows = person::Entity::find()
            .filter(person::Column::WorkspaceId.eq(birch.uuid()))
            .filter(person::Column::ProjectId.eq(project))
            .all(txn.conn());
        let rows = rows.await.expect("an answer");
        rows.into_iter()
            .map(|row| row.contact_id)
            .collect::<Vec<_>>()
    };
    assert_eq!(id_in(of_both).await, [there], "the id of the workspace");
    assert_eq!(id_in(of_new).await, [new], "an id of their own");
    assert_eq!(id_in(of_moved).await, [moved], "nobody is lost");
    assert!(id_in(of_gone).await.is_empty(), "erased stays erased");
    let sources = crate::tables::source::Entity::find()
        .filter(crate::tables::source::Column::SubjectId.is_in([both, gone]))
        .all(txn.conn());
    assert_eq!(sources.await.expect("an answer").len(), 0);
    assert_eq!(everybody(&txn, acme).await.len(), 0);
    assert_eq!(everybody(&txn, birch).await.len(), 4);
    let former = former_keys_of(&txn, birch).await.expect("an answer");
    assert_eq!(former.len(), 0, "nobody who was erased needs one");
    txn.commit().await.expect("kept");

    let txn = begin(cx.db(), birch).await;
    assert_eq!(id_of(&cx, &txn, "new@example.com").await, new);
    assert_eq!(id_of(&cx, &txn, "before@example.com").await, moved);
}

/// An import of a project never brings somebody back who was erased, wherever their workspace went in the meantime.
#[tokio::test]
async fn whoever_was_erased_stays_erased_through_every_move() {
    let (database, cx) = running().await;
    let [acme, birch] = two_workspaces().map(|workspace| workspace.id);
    let cedar = another_workspace(&database).await;
    let ann = asked(&cx, acme, false).await;
    assert!(!ann.erased);
    let txn = begin(cx.db(), acme).await;
    note_erased(&txn, ann.id).await;
    txn.commit().await.expect("kept");

    for (from, to) in [(acme, birch), (birch, cedar)] {
        // The other workspace has people of its own, so it keeps its key.
        add(&cx, to, "somebody@example.com").await;
        moved(&cx, &database, from, to).await;
        assert!(asked(&cx, to, false).await.erased, "still erased");
        let txn = begin(cx.db(), to).await;
        let address = an_address("ann@example.com");
        let found = find(&cx, &txn, Who::Address(&address), false).await;
        assert!(found.expect("an answer").erased, "a question says it too");
        let new = an_address("new@example.com");
        let new = find_or_make(&cx, &txn, Who::Address(&new), false).await;
        assert!(!new.expect("an id").erased, "nobody else is");
        let former = former_keys_of(&txn, to).await.expect("an answer");
        assert_eq!(former.len(), 1);
        let txn = begin(cx.db(), from).await;
        assert_eq!(everybody(&txn, from).await.len(), 0);
        let left = former_keys_of(&txn, from).await.expect("an answer");
        assert_eq!(left.len(), 0);
    }

    let back = asked(&cx, cedar, true).await;
    assert!(!back.erased, "she signed up herself");
    let again = asked(&cx, cedar, false).await;
    assert_eq!(again.id, back.id);
    assert!(
        again.erased,
        "a project she did not sign up in cannot add her"
    );
    let txn = begin(cx.db(), cedar).await;
    let marks = Marks::of(&cx, &txn).await.expect("the marks");
    let own = marks.own.address(&an_address("ann@example.com"));
    let rows = everybody(&txn, cedar).await;
    let hers: Vec<_> = rows.iter().filter(|row| row.mark == own.0).collect();
    assert_eq!(hers.len(), 1);
    assert_eq!(hers[0].erased, contact::Erased::Back);
    assert!(rows.iter().all(|row| row.former_key.is_none()));
    assert_eq!(
        marks.former.len(),
        0,
        "nobody needs the former key any more"
    );
}

#[tokio::test]
async fn of_two_states_the_stricter_one_stays() {
    use contact::Erased::{Back, No, Yes};
    let (database, cx) = running().await;
    for (here, there) in [(Back, No), (No, Back), (Yes, No), (Yes, Back)] {
        let from = another_workspace(&database).await;
        let to = another_workspace(&database).await;
        let (theirs, hers) = add(&cx, to, "ann@example.com").await;
        let ours = if here == Yes {
            let ann = asked(&cx, from, false).await.id;
            let txn = begin(cx.db(), from).await;
            note(&txn, ann, Yes).await;
            txn.commit().await.expect("kept");
            None
        } else {
            let (project, ann) = add(&cx, from, "ann@example.com").await;
            let txn = begin(cx.db(), from).await;
            note(&txn, ann, here).await;
            txn.commit().await.expect("kept");
            Some(project)
        };
        let txn = begin(cx.db(), to).await;
        note(&txn, hers, there).await;
        txn.commit().await.expect("kept");
        moved(&cx, &database, from, to).await;

        let case = format!("{here:?} moves to {there:?}");
        let asked_now = asked(&cx, to, false).await;
        assert!(asked_now.erased, "{case}: no other project adds her");
        assert_eq!(asked_now.id, hers, "{case}: one id");
        let txn = begin(cx.db(), to).await;
        let rows = tables::everywhere(&txn, to, hers).await;
        let rows = rows.expect("an answer").into_iter();
        let mut knowing: Vec<Uuid> = rows.map(|row| row.project_id).collect();
        let mut expected: Vec<Uuid> = ours.into_iter().chain([theirs]).collect();
        knowing.sort_unstable();
        expected.sort_unstable();
        assert_eq!(knowing, expected, "{case}: whoever knew her still does");
        let states = everybody(&txn, to).await.into_iter();
        let strictest = states.map(|row| row.erased).max();
        assert_eq!(strictest, Some(here.max(there)), "{case}");
        drop(txn);

        assert!(!asked(&cx, to, true).await.erased, "{case}: she comes back");
        let txn = begin(cx.db(), to).await;
        let rows = everybody(&txn, to).await;
        let rows: Vec<_> = rows.iter().map(|row| (row.id, row.erased)).collect();
        assert_eq!(rows, [(hers, Back)], "{case}");
    }
}

/// An erase reaches every project. If a row was left all the same, a move takes the row away and never the memory of the
/// erase.
#[tokio::test]
async fn a_row_that_was_left_does_not_undo_an_erase() {
    use contact::Erased::Yes;
    let (database, cx) = running().await;
    for remembered_there in [false, true] {
        let from = another_workspace(&database).await;
        let to = another_workspace(&database).await;
        add(&cx, to, "somebody@example.com").await;
        let (_, ann) = add(&cx, from, "ann@example.com").await;
        let txn = begin(cx.db(), from).await;
        note(&txn, ann, Yes).await;
        txn.commit().await.expect("kept");
        if remembered_there {
            let hers = asked(&cx, to, false).await.id;
            let txn = begin(cx.db(), to).await;
            note(&txn, hers, Yes).await;
            txn.commit().await.expect("kept");
        }
        moved(&cx, &database, from, to).await;

        let case = format!("remembered there: {remembered_there}");
        let txn = begin(cx.db(), to).await;
        let rows = tables::everywhere(&txn, to, ann).await;
        let rows = rows.expect("an answer");
        assert!(rows.is_empty(), "{case}: no row is left");
        let erased = everybody(&txn, to).await.into_iter();
        let erased = erased.filter(|row| row.erased == Yes);
        assert_eq!(erased.count(), 1, "{case}: it is remembered once");
        let former = former_keys_of(&txn, to).await.expect("an answer");
        assert_eq!(former.len(), usize::from(!remembered_there), "{case}");
        drop(txn);
        assert!(asked(&cx, to, false).await.erased, "{case}");
    }
}

/// Each one costs a mark whenever somebody is looked for, so there is an end. It is said before anybody is forgotten.
#[tokio::test]
async fn a_workspace_takes_in_only_so_many_with_erased_people() {
    let (database, cx) = running().await;
    let birch = two_workspaces()[1].id;
    add(&cx, birch, "somebody@example.com").await;
    let owner = database.owner().await;
    for number in 1..=MOST_FORMER + 1 {
        let from = another_workspace(&database).await;
        let ann = asked(&cx, from, false).await.id;
        let txn = begin(cx.db(), from).await;
        note_erased(&txn, ann).await;
        txn.commit().await.expect("kept");
        let txn = owner.txn().await.expect("a transaction");
        let moved = PeoplePlan.relocate(&cx, &txn, from, birch).await;
        assert_eq!(moved.is_ok(), number <= MOST_FORMER, "workspace {number}");
        if moved.is_ok() {
            txn.commit().await.expect("kept");
        }
    }
    assert!(asked(&cx, birch, false).await.erased);
}

fn sources_below(folder: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(folder).expect("a folder") {
        let path = entry.expect("an entry").path();
        if path.is_dir() {
            sources_below(&path, found);
        } else {
            found.push(path);
        }
    }
}

/// The compiler refuses a query for these entities elsewhere. A query that writes the name of a table as text would
/// pass it, so this reads the files.
#[test]
fn no_other_file_names_these_tables() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    sources_below(&root, &mut files);
    let naming = files.into_iter().filter(|path| {
        let text = std::fs::read_to_string(path).expect("text");
        let names = ["people_contacts", "people_workspaces", "people_former_keys"];
        names.iter().any(|name| text.contains(name))
    });
    let mut naming: Vec<String> = naming
        .map(|path| {
            let path = path.strip_prefix(&root).expect("below the root");
            path.to_string_lossy().replace('\\', "/")
        })
        .collect();
    naming.sort_unstable();
    assert_eq!(naming, ["known.rs", "known/tests.rs", "migrations.rs"]);
}

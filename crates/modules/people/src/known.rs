// SPDX-License-Identifier: Apache-2.0
//! What a workspace keeps of a person across its projects: an id, and a mark by which it finds the same address or the
//! same login again. The mark needs a key only this workspace has, so nobody can read an address out of it or try
//! addresses against it, and the marks of two workspaces have nothing in common.
//!
//! When one workspace moves into another that has people of its own, whoever was erased there stays erased. Their marks
//! need the key they were made with, so it comes along as a former key, for as long as somebody erased stands behind it.
//!
//! This file alone reads and writes the three tables. Their entities are private to it, so a query in another file does
//! not compile, and a test finds their names nowhere else. Whatever another part of the module did with them could tell
//! a project that another one knows somebody.

use std::collections::{BTreeMap, BTreeSet};

use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::name::TableName;
use ever_pinler_db::{DbErr, TableDecl, TenantTxn, Txn, erase_rows, move_rows, page_of};
use ever_pinler_mail_api::Address;
use ever_pinler_module_api::{ExportSink, ModuleContext, PlanError};
use ever_pinler_vault::{Sealed, SealedFor, Vault, VaultError, new_token};
use hmac::{Hmac, KeyInit as _, Mac as _};
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{IntoCondition, OnConflict};
use sea_orm::{Condition, QueryOrder as _, QuerySelect as _, QueryTrait as _};
use sha2::Sha256;
use uuid::Builder;

use crate::leave;
use crate::same::nightly;
use crate::tables::{self, person};

pub(crate) const WORKSPACES: TableName = TableName::from_static("people_workspaces");
const FORMER_KEYS: TableName = TableName::from_static("people_former_keys");
const CONTACTS: TableName = TableName::from_static("people_contacts");

/// How many former keys a workspace has. Each look for somebody makes one more mark with each of them.
const MOST_FORMER: usize = 10;

/// What the key of the marks is sealed for. It never changes, or every person of a workspace would be a stranger.
const MARKS: &str = "people.marks";

mod workspace {
    //! The key of the marks of a workspace.

    use sea_orm::entity::prelude::*;

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "people_workspaces")]
    pub(super) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(super) workspace_id: Uuid,
        /// Random, and sealed for the workspace.
        pub(super) mark_key: Vec<u8>,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

mod former_key {
    //! The key of a workspace that moved in, for as long as the mark of somebody who was erased there needs it.

    use sea_orm::entity::prelude::*;

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "people_former_keys")]
    pub(super) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(super) workspace_id: Uuid,
        /// Random. It says neither when a workspace moved in nor which one.
        #[sea_orm(primary_key, auto_increment = false)]
        pub(super) id: Uuid,
        /// Sealed for the workspace that has it now.
        pub(super) mark_key: Vec<u8>,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

mod contact {
    //! The id behind an address or a login, with no date: it would tell a project since when another one knows somebody.

    use sea_orm::entity::prelude::*;

    /// What a mark was made of.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, EnumIter, DeriveActiveEnum)]
    #[sea_orm(rs_type = "String", db_type = "Text")]
    pub(super) enum Kind {
        /// An address.
        #[sea_orm(string_value = "address")]
        Address,
        /// A login at a host.
        #[sea_orm(string_value = "login")]
        Login,
    }

    /// Whether the person was erased. Of two states the greater one is the stricter one.
    #[derive(
        Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, EnumIter, DeriveActiveEnum,
    )]
    #[sea_orm(rs_type = "String", db_type = "Text")]
    pub(super) enum Erased {
        /// They were not.
        #[sea_orm(string_value = "no")]
        No,
        /// They were, and signed up again. A project they did not sign up in still cannot add them.
        #[sea_orm(string_value = "back")]
        Back,
        /// They were, and nobody but themselves can bring them back.
        #[sea_orm(string_value = "yes")]
        Yes,
    }

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "people_contacts")]
    pub(super) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(super) workspace_id: Uuid,
        /// Random. An id made from the time would be a date as well.
        #[sea_orm(primary_key, auto_increment = false)]
        pub(super) id: Uuid,
        pub(super) kind: Kind,
        pub(super) mark: Vec<u8>,
        /// The key the mark was made with, when it is not the one of this workspace. Only somebody who was erased has one.
        pub(super) former_key: Option<Uuid>,
        pub(super) erased: Erased,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

/// The three tables, the keys first.
pub(crate) fn declared() -> Vec<TableDecl> {
    vec![
        TableDecl::workspace(WORKSPACES).entity(workspace::Entity),
        TableDecl::workspace(FORMER_KEYS).entity(former_key::Entity),
        TableDecl::workspace(CONTACTS).entity(contact::Entity),
    ]
}

const fn sealed_for(workspace: WorkspaceId) -> SealedFor {
    SealedFor::workspace(workspace, MARKS)
}

/// Why a workspace has no marks. None of it says anything about a person.
#[derive(Debug, thiserror::Error)]
pub(crate) enum NoMarks {
    /// The database did not answer.
    #[error(transparent)]
    Database(#[from] DbErr),
    /// The key does not open, or this installation has none to seal with. A new key in its place would forget who was
    /// erased, so nothing makes one.
    #[error("the key of the marks of a workspace: {0}")]
    Key(#[from] VaultError),
    /// The key is not one.
    #[error("the key of the marks of a workspace is not one")]
    NotOne,
    /// Another workspace with erased people does not fit in. To leave its key behind would forget who was erased there.
    #[error("the workspace has the keys of {MOST_FORMER} others already, and cannot keep one more")]
    TooManyKeys,
}

impl From<NoMarks> for PlanError {
    fn from(error: NoMarks) -> Self {
        Self::new(error)
    }
}

/// What a workspace finds an address or a login by.
#[derive(Clone, PartialEq, Eq)]
struct Mark(Vec<u8>);

/// Everything a workspace can find one address or one login by.
struct Traces {
    /// Made with the key of the workspace.
    own: Mark,
    /// Made with each former key. Behind one of these stands nobody but somebody who was erased.
    former: Vec<Mark>,
}

impl Traces {
    fn anybody(&self) -> Condition {
        Condition::any()
            .add(contact::Column::Mark.eq(self.own.0.clone()))
            .add(self.erased_elsewhere())
    }

    /// Whoever was erased in a workspace before it moved in here.
    fn erased_elsewhere(&self) -> Condition {
        use contact::Column as C;
        let former = self.former.iter().map(|mark| mark.0.clone());
        Condition::all()
            .add(C::Mark.is_in(former))
            .add(C::FormerKey.is_not_null())
            .add(C::Erased.ne(contact::Erased::No))
    }
}

impl Traces {
    fn marks(&self) -> impl Iterator<Item = Vec<u8>> {
        let every = std::iter::once(&self.own).chain(&self.former);
        every.map(|mark| mark.0.clone())
    }

    /// The same as [`Self::anybody`], of a row that was read.
    fn lead_to(&self, row: &contact::Model) -> bool {
        if row.former_key.is_none() || row.erased == contact::Erased::No {
            return row.mark == self.own.0;
        }
        self.marks().any(|mark| mark == row.mark)
    }
}

/// Makes the marks of one key.
struct Key(Hmac<Sha256>);

/// Makes the marks of one workspace.
struct Marks {
    own: Key,
    former: Vec<Key>,
}

impl Marks {
    /// With the keys of the workspace of this transaction. Its own one is made for the first person.
    async fn of(cx: &ModuleContext, txn: &TenantTxn) -> Result<Self, NoMarks> {
        let workspace = txn.scope().workspace();
        if let Some(row) = key_of(txn, workspace).await? {
            return Self::open(cx.vault(), txn, row).await;
        }
        let key = new_token::<32>()?;
        let row = workspace::ActiveModel {
            workspace_id: Set(workspace.uuid()),
            mark_key: Set(cx.vault().seal(&sealed_for(workspace), &key)?.0),
        };
        // Of two first people at once the second waits for the first here, and then takes its key.
        let once = OnConflict::new().do_nothing().to_owned();
        workspace::Entity::insert(row)
            .on_conflict(once)
            .exec_without_returning(txn.conn())
            .await?;
        nightly::ask_about(txn, workspace, cx.now()).await?;
        let row = key_of(txn, workspace).await?;
        Self::open(cx.vault(), txn, row.ok_or(NoMarks::NotOne)?).await
    }

    async fn open(vault: &dyn Vault, txn: &Txn, row: workspace::Model) -> Result<Self, NoMarks> {
        let workspace = WorkspaceId(row.workspace_id);
        let own = Key::open(vault, workspace, row.mark_key)?;
        let former = former_keys_of(txn, workspace).await?.into_iter();
        let former = former.map(|row| Key::open(vault, workspace, row.mark_key));
        let former = former.collect::<Result<_, _>>()?;
        Ok(Self { own, former })
    }

    fn of_who(&self, who: Who<'_>) -> Traces {
        let mark = |key: &Key| match who {
            Who::Address(address) => key.address(address),
            Who::Login { host, login } => key.login(host, login),
        };
        Traces {
            own: mark(&self.own),
            former: self.former.iter().map(mark).collect(),
        }
    }

    /// What somebody is found by as a project knows them, or nothing when that is not what this kind of mark is made of.
    fn of_person(&self, kind: contact::Kind, person: &person::Model) -> Option<Traces> {
        match kind {
            contact::Kind::Address => {
                let address = Address::parse(person.first_address.as_deref()?).ok()?;
                Some(self.of_who(Who::Address(&address)))
            }
            contact::Kind::Login => {
                let (host, login) = (person.host.as_deref()?, person.login.as_deref()?);
                Some(self.of_who(Who::Login { host, login }))
            }
        }
    }
}

impl Key {
    fn open(vault: &dyn Vault, workspace: WorkspaceId, sealed: Vec<u8>) -> Result<Self, NoMarks> {
        let key = vault.open(&sealed_for(workspace), &Sealed(sealed))?;
        let mac = Hmac::<Sha256>::new_from_slice(key.reveal().as_bytes());
        mac.map(Self).map_err(|_| NoMarks::NotOne)
    }

    /// The mark of an address, in the one form in which addresses are kept.
    fn address(&self, address: &Address) -> Mark {
        self.mark(&["address", address.as_str()])
    }

    /// The mark of a login, however it is written.
    fn login(&self, host: &str, login: &str) -> Mark {
        let (host, login) = (host.trim(), login.trim());
        self.mark(&["login", &host.to_lowercase(), &login.to_lowercase()])
    }

    /// No part holds a line break, so two different ones never read the same together.
    fn mark(&self, parts: &[&str]) -> Mark {
        let mut mac = self.0.clone();
        mac.update(parts.join("\n").as_bytes());
        Mark(mac.finalize().into_bytes().to_vec())
    }
}

/// Whom a workspace knows by an address or by a login.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Who<'a> {
    /// By this address.
    Address(&'a Address),
    /// By this login.
    Login {
        /// The host.
        host: &'a str,
        /// The name they have there.
        login: &'a str,
    },
}

/// What a workspace has for an address or a login.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Behind {
    /// The id. When the workspace has none it is one nobody ever gets, so whoever asks goes on in the same way and does
    /// not tell by the time it takes that another project knows somebody.
    pub(crate) id: Uuid,
    /// They were erased and did not sign up themselves this time. Then only a project that knows them already may go on.
    pub(crate) erased: bool,
}

/// The id behind an address or a login, made when the workspace has none.
///
/// The same statements run for somebody new and for somebody another project knows. Nobody waits for another project
/// longer than for this insert.
pub(crate) async fn find_or_make(
    cx: &ModuleContext,
    txn: &TenantTxn,
    who: Who<'_>,
    by_themselves: bool,
) -> Result<Behind, NoMarks> {
    let traces = Marks::of(cx, txn).await?.of_who(who);
    let row = contact::ActiveModel {
        workspace_id: Set(txn.scope().workspace().uuid()),
        id: Set(random_id()?),
        kind: Set(match who {
            Who::Address(_) => contact::Kind::Address,
            Who::Login { .. } => contact::Kind::Login,
        }),
        mark: Set(traces.own.0.clone()),
        former_key: Set(None),
        erased: Set(contact::Erased::No),
    };
    let once = OnConflict::new().do_nothing().to_owned();
    contact::Entity::insert(row)
        .on_conflict(once)
        .exec_without_returning(txn.conn())
        .await?;
    if by_themselves {
        come_back(txn, &traces).await?;
    }
    behind(txn, &traces, by_themselves).await
}

/// Notes that somebody who was erased signed up themselves. From here on the workspace knows them by its own key.
async fn come_back(txn: &TenantTxn, traces: &Traces) -> Result<(), DbErr> {
    use contact::{Column as C, Erased};
    let workspace = txn.scope().workspace();
    let found = everybody_behind(txn, workspace, traces).await?;
    if found.iter().all(|one| one.erased == Erased::No) {
        return Ok(());
    }
    contact::Entity::update_many()
        .col_expr(C::Erased, Expr::value(Erased::Back))
        .filter(one_of(workspace, C::Mark.eq(traces.own.0.clone())))
        .exec(txn.conn())
        .await?;
    // The row they have now says it all, so what came with a former key is not needed any more.
    for before in found.iter().filter(|one| one.former_key.is_some()) {
        let rows = tables::everywhere(txn, workspace, before.id).await?;
        if rows.is_empty() {
            take_away(txn, workspace, before.id).await?;
        }
    }
    drop_unused_keys(txn, workspace).await
}

/// The same without making an id, for a question and for a change that may still be refused.
pub(crate) async fn find(
    cx: &ModuleContext,
    txn: &TenantTxn,
    who: Who<'_>,
    by_themselves: bool,
) -> Result<Behind, NoMarks> {
    let traces = match key_of(txn, txn.scope().workspace()).await? {
        Some(key) => Marks::open(cx.vault(), txn, key).await?.of_who(who),
        // Without a key nobody is known. The mark of nobody asks the same question.
        None => Traces {
            own: Mark(vec![0; 32]),
            former: Vec::new(),
        },
    };
    behind(txn, &traces, by_themselves).await
}

/// The ids behind these addresses, for a question about many. An address the workspace has none for is left out.
pub(crate) async fn find_addresses(
    cx: &ModuleContext,
    txn: &TenantTxn,
    addresses: &BTreeSet<Address>,
) -> Result<BTreeMap<Address, Uuid>, NoMarks> {
    let workspace = txn.scope().workspace();
    let key = match key_of(txn, workspace).await? {
        Some(key) if !addresses.is_empty() => key,
        _ => return Ok(BTreeMap::new()),
    };
    let marks = Marks::open(cx.vault(), txn, key).await?;
    let traces = addresses.iter();
    let traces = traces.map(|address| (address, marks.of_who(Who::Address(address))));
    let traces: Vec<(&Address, Traces)> = traces.collect();
    let every = traces.iter().flat_map(|(_, traces)| traces.marks());
    let found = contact::Entity::find()
        .filter(one_of(workspace, contact::Column::Mark.is_in(every)))
        .all(txn.conn())
        .await?;
    let ids = traces.iter().filter_map(|(address, traces)| {
        let theirs = || found.iter().filter(|row| traces.lead_to(row));
        let own = theirs().find(|row| row.former_key.is_none());
        let row = own.or_else(|| theirs().next())?;
        Some(((*address).clone(), row.id))
    });
    Ok(ids.collect())
}

async fn behind(txn: &TenantTxn, traces: &Traces, by_themselves: bool) -> Result<Behind, NoMarks> {
    let found = everybody_behind(txn, txn.scope().workspace(), traces).await?;
    let own = found.iter().find(|one| one.former_key.is_none());
    let mut states = found.iter().map(|one| one.erased);
    Ok(Behind {
        id: own.or(found.first()).map_or(Uuid::nil(), |one| one.id),
        erased: states.any(|state| state != contact::Erased::No) && !by_themselves,
    })
}

/// Whoever a workspace has behind these marks: the one it knows by its own key, and whoever was erased elsewhere before.
async fn everybody_behind(
    txn: &Txn,
    workspace: WorkspaceId,
    traces: &Traces,
) -> Result<Vec<contact::Model>, DbErr> {
    contact::Entity::find()
        .filter(one_of(workspace, traces.anybody()))
        .all(txn.conn())
        .await
}

fn one_of(workspace: WorkspaceId, which: impl IntoCondition) -> Condition {
    Condition::all()
        .add(contact::Column::WorkspaceId.eq(workspace.uuid()))
        .add(which.into_condition())
}

async fn take_away(txn: &Txn, workspace: WorkspaceId, id: Uuid) -> Result<(), DbErr> {
    contact::Entity::delete_many()
        .filter(one_of(workspace, contact::Column::Id.eq(id)))
        .exec(txn.conn())
        .await
        .map(drop)
}

/// Parts somebody who is erased from their id, for good, and says which one stands in its place. Whoever is gone already
/// stays gone.
///
/// The rows of the projects follow to an id nobody was told. A project that adds them at this moment is waited for, and
/// one that comes later finds the old id gone and nothing to write to. So no row of them can be left over.
pub(crate) async fn part(
    txn: &Txn,
    workspace: WorkspaceId,
    contact: Uuid,
) -> Result<Option<Uuid>, NoMarks> {
    let apart = contact::Entity::update_many()
        .col_expr(contact::Column::Id, Expr::value(random_id()?))
        .col_expr(contact::Column::Erased, Expr::value(contact::Erased::Yes))
        .filter(contact::Column::WorkspaceId.eq(workspace.uuid()))
        .filter(contact::Column::Id.eq(contact))
        .exec_with_returning(txn.conn())
        .await?;
    Ok(apart.first().map(|row| row.id))
}

/// An id that says nothing, not even when it was made.
fn random_id() -> Result<Uuid, NoMarks> {
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).map_err(|_| VaultError::NoRandomness)?;
    Ok(Builder::from_random_bytes(bytes).into_uuid())
}

async fn key_of(txn: &Txn, workspace: WorkspaceId) -> Result<Option<workspace::Model>, DbErr> {
    workspace::Entity::find_by_id(workspace.uuid())
        .one(txn.conn())
        .await
}

async fn former_keys_of(
    txn: &Txn,
    workspace: WorkspaceId,
) -> Result<Vec<former_key::Model>, DbErr> {
    former_key::Entity::find()
        .filter(former_key::Column::WorkspaceId.eq(workspace.uuid()))
        .all(txn.conn())
        .await
}

/// Lets every former key go that nobody stands behind any more.
async fn drop_unused_keys(txn: &Txn, workspace: WorkspaceId) -> Result<(), DbErr> {
    let used = contact::Entity::find()
        .select_only()
        .column(contact::Column::FormerKey)
        .filter(one_of(workspace, contact::Column::FormerKey.is_not_null()))
        .into_query();
    former_key::Entity::delete_many()
        .filter(former_key::Column::WorkspaceId.eq(workspace.uuid()))
        .filter(former_key::Column::Id.not_in_subquery(used))
        .exec(txn.conn())
        .await
        .map(drop)
}

/// The tables as they leave with a workspace: without the keys and without the marks. Elsewhere they are worth nothing,
/// and together with its key a mark would say whether an address was here.
pub(crate) async fn export(
    txn: &Txn,
    workspace: WorkspaceId,
    sink: &mut dyn ExportSink,
) -> Result<(), PlanError> {
    let tables = [
        (WORKSPACES, "workspace_id", "mark_key"),
        (FORMER_KEYS, "id", "mark_key"),
        (CONTACTS, "id", "mark"),
    ];
    for (table, key, hidden) in tables {
        for page in 0.. {
            let rows = page_of(txn, &table, workspace, key, page).await?;
            if rows.is_empty() {
                break;
            }
            for mut row in rows {
                if let Some(row) = row.as_object_mut() {
                    row.remove(hidden);
                }
                sink.row(&table, row).await?;
            }
        }
    }
    Ok(())
}

/// Erases all three. Nobody of the module refers to them any more by then.
pub(crate) async fn erase(txn: &Txn, workspace: WorkspaceId) -> Result<(), DbErr> {
    for table in [CONTACTS, FORMER_KEYS, WORKSPACES] {
        erase_rows(txn, &table, workspace).await?;
    }
    Ok(())
}

/// Gives the people of one workspace to another. The first one's key goes along, sealed again, so every mark stays what
/// it is. A workspace that has a key keeps its own: then each mark is made anew from what a project knows, and somebody
/// both know becomes one. Of somebody who was erased no project knows the address. Their mark stays as it is, and the key
/// it was made with comes along as a former one.
pub(crate) async fn relocate(
    cx: &ModuleContext,
    txn: &Txn,
    from: WorkspaceId,
    to: WorkspaceId,
) -> Result<(), PlanError> {
    use workspace::Column as C;
    let Some(own) = key_of(txn, from).await? else {
        return Ok(());
    };
    let own = sealed_again(cx, own.mark_key, from, to)?;
    let Some(theirs) = key_of(txn, to).await? else {
        workspace::Entity::update_many()
            .col_expr(C::WorkspaceId, Expr::value(to.uuid()))
            .col_expr(C::MarkKey, Expr::value(own))
            .filter(C::WorkspaceId.eq(from.uuid()))
            .exec(txn.conn())
            .await?;
        give_former_keys(cx, txn, from, to).await?;
        return Ok(move_rows(txn, &CONTACTS, from, to).await?);
    };
    let marks = Marks::open(cx.vault(), txn, theirs).await?;
    let moving = contact::Entity::find()
        .filter(one_of(from, contact::Column::FormerKey.is_null()))
        .order_by_asc(contact::Column::Id)
        .all(txn.conn())
        .await?;
    // Always in one order, so that a move that was stopped does the same again.
    for known in moving {
        join(txn, &marks, known, to).await?;
    }
    keep_erased(txn, own, from, to).await?;
    give_former_keys(cx, txn, from, to).await?;
    drop_unused_keys(txn, to).await?;
    if former_keys_of(txn, to).await?.len() > MOST_FORMER {
        return Err(NoMarks::TooManyKeys.into());
    }
    // What is left has nobody behind it: people no project knows any more, and nobody asked to erase.
    Ok(erase(txn, from).await?)
}

fn sealed_again(
    cx: &ModuleContext,
    key: Vec<u8>,
    from: WorkspaceId,
    to: WorkspaceId,
) -> Result<Vec<u8>, NoMarks> {
    let (before, after) = (sealed_for(from), sealed_for(to));
    Ok(cx.vault().reseal(&Sealed(key), &before, &after)?.0)
}

/// Gives the former keys of one workspace to another. Whoever stands behind one goes along.
async fn give_former_keys(
    cx: &ModuleContext,
    txn: &Txn,
    from: WorkspaceId,
    to: WorkspaceId,
) -> Result<(), NoMarks> {
    use former_key::Column as C;
    for key in former_keys_of(txn, from).await? {
        let sealed = sealed_again(cx, key.mark_key, from, to)?;
        former_key::Entity::update_many()
            .col_expr(C::WorkspaceId, Expr::value(to.uuid()))
            .col_expr(C::MarkKey, Expr::value(sealed))
            .filter(C::WorkspaceId.eq(from.uuid()))
            .filter(C::Id.eq(key.id))
            .exec(txn.conn())
            .await?;
    }
    Ok(())
}

/// Gives everybody who was erased and is still behind the key of the first workspace to the other one, together with that
/// key, which is sealed for it already.
async fn keep_erased(
    txn: &Txn,
    key: Vec<u8>,
    from: WorkspaceId,
    to: WorkspaceId,
) -> Result<(), NoMarks> {
    use contact::Column as C;
    let id = random_id()?;
    let key = former_key::ActiveModel {
        workspace_id: Set(to.uuid()),
        id: Set(id),
        mark_key: Set(key),
    };
    former_key::Entity::insert(key)
        .exec_without_returning(txn.conn())
        .await?;
    contact::Entity::update_many()
        .col_expr(C::WorkspaceId, Expr::value(to.uuid()))
        .col_expr(C::FormerKey, Expr::value(id))
        .filter(one_of(from, C::FormerKey.is_null()))
        .filter(C::Erased.ne(contact::Erased::No))
        .exec(txn.conn())
        .await?;
    Ok(())
}

/// Gives one person some project knows to a workspace that has a key of its own.
async fn join(
    txn: &Txn,
    marks: &Marks,
    known: contact::Model,
    to: WorkspaceId,
) -> Result<(), DbErr> {
    use contact::{Column as C, Erased};
    let from = WorkspaceId(known.workspace_id);
    let rows = tables::everywhere(txn, from, known.id).await?;
    let mut by_row = rows.iter();
    let Some(traces) = by_row.find_map(|row| marks.of_person(known.kind, row)) else {
        // An address that was taken away is written nowhere. Its mark stays as it is and finds nobody any more, unless they
        // were erased: then it goes along with its key.
        if !rows.is_empty() && known.erased == Erased::No {
            let moved = contact::Entity::update_many()
                .col_expr(C::WorkspaceId, Expr::value(to.uuid()))
                .filter(one_of(from, C::Id.eq(known.id)));
            moved.exec(txn.conn()).await?;
        }
        return Ok(());
    };
    let found = everybody_behind(txn, to, &traces).await?;
    let states = found.iter().map(|one| one.erased);
    let strictest = states.fold(known.erased, Ord::max);
    if strictest == Erased::Yes {
        // They were erased on one of the two sides, and an old row of them does not undo that.
        // Nobody reads an answer here, so what may still carry their name in the notes and the companies is not said.
        leave::forget(txn, from, known.id).await?;
        // When only this side remembers it, their mark goes along with its key.
        if found.iter().any(|one| one.erased == Erased::Yes) {
            take_away(txn, from, known.id).await?;
        }
        return Ok(());
    }
    let there = found.iter().find(|one| one.former_key.is_none());
    let Some(there) = there else {
        // Whoever refers to the row follows it.
        let moved = contact::Entity::update_many()
            .col_expr(C::WorkspaceId, Expr::value(to.uuid()))
            .col_expr(C::Mark, Expr::value(traces.own.0))
            .col_expr(C::Erased, Expr::value(strictest))
            .filter(one_of(from, C::Id.eq(known.id)));
        return moved.exec(txn.conn()).await.map(drop);
    };
    tables::give(txn, (from, known.id), (to, there.id)).await?;
    contact::Entity::update_many()
        .col_expr(C::Erased, Expr::value(strictest))
        .filter(one_of(to, C::Id.eq(there.id)))
        .exec(txn.conn())
        .await?;
    take_away(txn, from, known.id).await
}

#[cfg(test)]
pub(crate) mod tests;

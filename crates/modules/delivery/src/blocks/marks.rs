// SPDX-License-Identifier: Apache-2.0
//! What the list finds an address, a person or a company by: a mark that is made with a key only this workspace has. So
//! an entry still holds after the address in it was erased, nobody can read an address out of a mark or try addresses
//! against it, and the marks of two workspaces have nothing in common.
//!
//! The key never changes, because nothing could make the mark of somebody who was erased anew. When a workspace moves
//! into another one that has a key, its key comes along as a former one, and every mark stays what it is.
//!
//! This file alone reads and writes the keys. Their entity is private to it.

use ever_pinler_core::id::{ContactId, WorkspaceId};
use ever_pinler_core::name::TableName;
use ever_pinler_db::{DbErr, TableDecl, TenantTxn, Txn, create_workspace_table, erase_rows};
use ever_pinler_mail_api::Address;
use ever_pinler_module_api::ModuleContext;
use ever_pinler_vault::{Sealed, SealedFor, Vault, VaultError, new_token};
use hmac::{Hmac, KeyInit as _, Mac as _};
use sea_orm::ActiveValue::Set;
use sea_orm::Condition;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{ConditionalStatement as _, Index, OnConflict, Table};
use sea_orm_migration::SchemaManager;
use sea_orm_migration::schema::{blob, boolean, text, uuid};
use sha2::Sha256;

use secret::Use;

const SECRETS: TableName = TableName::from_static("delivery_secrets");

/// What the key is sealed for. It never changes, or nobody on the list would be found again.
const ADDRESSES: &str = "delivery.addresses";

mod secret {
    //! A key of a workspace, sealed for it.

    use sea_orm::entity::prelude::*;

    /// What a key is for.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, EnumIter, DeriveActiveEnum)]
    #[sea_orm(rs_type = "String", db_type = "Text")]
    pub(super) enum Use {
        /// The marks of the list "do not write".
        #[sea_orm(string_value = "addresses")]
        Addresses,
    }

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "delivery_secrets")]
    pub(super) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(super) workspace_id: Uuid,
        #[sea_orm(primary_key, auto_increment = false)]
        pub(super) id: Uuid,
        pub(super) purpose: Use,
        /// It came with a workspace that moved in here. It finds what was noted there, and makes nothing new.
        pub(super) former: bool,
        pub(super) sealed: Vec<u8>,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

pub(crate) fn declared() -> TableDecl {
    TableDecl::workspace(SECRETS).entity(secret::Entity)
}

/// Makes the table of the keys.
pub(crate) async fn create_table(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use secret::Column as C;
    let secrets = Table::create()
        .table(secret::Entity)
        .col(uuid(C::Id))
        .col(text(C::Purpose))
        .col(boolean(C::Former))
        .col(blob(C::Sealed))
        .primary_key(Index::create().col(C::WorkspaceId).col(C::Id))
        .to_owned();
    create_workspace_table(manager, secrets).await?;
    let one_own = Index::create()
        .name("delivery_secrets_one_own")
        .table(secret::Entity)
        .col(C::WorkspaceId)
        .col(C::Purpose)
        .unique()
        .and_where(C::Former.eq(false))
        .to_owned();
    manager.create_index(one_own).await
}

/// Why a workspace has no marks. None of it says anything about a person.
#[derive(Debug, thiserror::Error)]
pub(crate) enum NoMarks {
    /// The database did not answer.
    #[error(transparent)]
    Database(#[from] DbErr),
    /// The key does not open, or this installation has none to seal with. A new key in its place would forget who is on
    /// the list, so nothing makes one.
    #[error("the key of the list \"do not write\": {0}")]
    Key(#[from] VaultError),
    /// The key is not one.
    #[error("the key of the list \"do not write\" is not one")]
    NotOne,
}

const fn sealed_for(workspace: WorkspaceId) -> SealedFor {
    SealedFor::workspace(workspace, ADDRESSES)
}

/// What something is found by, 32 bytes.
pub(crate) type Mark = Vec<u8>;

/// What gets a mark.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Name<'a> {
    /// An address, in the one form in which addresses are kept.
    Address(&'a Address),
    /// A person, by one of the ids they have.
    Contact(ContactId),
    /// Everybody at a domain and below it.
    Company(&'a str),
    /// The lines of a list from elsewhere.
    Lines(&'a str),
}

impl Name<'_> {
    /// The address or the domain a person reads.
    pub(super) fn shown(&self) -> Option<String> {
        match self {
            Self::Address(address) => Some(address.as_str().to_owned()),
            Self::Company(domain) => Some((*domain).to_owned()),
            Self::Contact(_) | Self::Lines(_) => None,
        }
    }
}

/// Makes the marks of one key.
struct Key(Hmac<Sha256>);

impl Key {
    fn open(vault: &dyn Vault, workspace: WorkspaceId, sealed: Vec<u8>) -> Result<Self, NoMarks> {
        let key = vault.open(&sealed_for(workspace), &Sealed(sealed))?;
        let mac = Hmac::<Sha256>::new_from_slice(key.reveal().as_bytes());
        mac.map(Self).map_err(|_| NoMarks::NotOne)
    }

    /// What it is stands before it, so an address and a domain never have the same mark.
    fn mark(&self, name: &Name<'_>) -> Mark {
        let (kind, text) = match name {
            Name::Address(address) => ("address", address.as_str().to_owned()),
            Name::Contact(id) => ("contact", id.uuid().to_string()),
            Name::Company(domain) => ("company", (*domain).to_owned()),
            Name::Lines(lines) => ("lines", (*lines).to_owned()),
        };
        let mut mac = self.0.clone();
        mac.update(kind.as_bytes());
        mac.update(b"\n");
        mac.update(text.as_bytes());
        mac.finalize().into_bytes().to_vec()
    }
}

/// Makes the marks of one workspace.
pub(crate) struct Marks {
    own: Key,
    former: Vec<Key>,
}

impl Marks {
    /// With the keys of the workspace of this transaction. Nothing while it has none, and then nobody is on its list.
    pub(crate) async fn find(cx: &ModuleContext, txn: &TenantTxn) -> Result<Option<Self>, NoMarks> {
        let workspace = txn.scope().workspace();
        let (mut own, mut former) = (None, Vec::new());
        for row in keys_of(txn, workspace).await? {
            let key = Key::open(cx.vault(), workspace, row.sealed)?;
            if row.former {
                former.push(key);
            } else {
                own = Some(key);
            }
        }
        Ok(own.map(|own| Self { own, former }))
    }

    /// The same, with a key that is made for the first entry.
    pub(crate) async fn of(cx: &ModuleContext, txn: &TenantTxn) -> Result<Self, NoMarks> {
        if let Some(marks) = Self::find(cx, txn).await? {
            return Ok(marks);
        }
        let workspace = txn.scope().workspace();
        let key = new_token::<32>()?;
        let row = secret::ActiveModel {
            workspace_id: Set(workspace.uuid()),
            id: Set(cx.ids().next()),
            purpose: Set(Use::Addresses),
            former: Set(false),
            sealed: Set(cx.vault().seal(&sealed_for(workspace), &key)?.0),
        };
        // Of two first entries at once the second waits for the first here, and then takes its key.
        let once = OnConflict::new().do_nothing().to_owned();
        secret::Entity::insert(row)
            .on_conflict(once)
            .exec_without_returning(txn.conn())
            .await?;
        Self::find(cx, txn).await?.ok_or(NoMarks::NotOne)
    }

    /// The mark something new gets.
    pub(crate) fn own(&self, name: &Name<'_>) -> Mark {
        self.own.mark(name)
    }

    /// Every mark something may stand on the list with.
    pub(crate) fn every(&self, name: &Name<'_>) -> Vec<Mark> {
        let keys = std::iter::once(&self.own).chain(&self.former);
        keys.map(|key| key.mark(name)).collect()
    }
}

fn of_the_list(workspace: WorkspaceId) -> Condition {
    Condition::all()
        .add(secret::Column::WorkspaceId.eq(workspace.uuid()))
        .add(secret::Column::Purpose.eq(Use::Addresses))
}

async fn keys_of(txn: &Txn, workspace: WorkspaceId) -> Result<Vec<secret::Model>, DbErr> {
    secret::Entity::find()
        .filter(of_the_list(workspace))
        .all(txn.conn())
        .await
}

/// Gives the keys of one workspace to another, sealed for it. One that has a key keeps its own, and those that come are
/// former ones there.
pub(crate) async fn relocate(
    cx: &ModuleContext,
    txn: &Txn,
    from: WorkspaceId,
    to: WorkspaceId,
) -> Result<(), NoMarks> {
    use secret::Column as C;
    let there = keys_of(txn, to).await?;
    let has_one = there.iter().any(|key| !key.former);
    for key in keys_of(txn, from).await? {
        let (before, after) = (sealed_for(from), sealed_for(to));
        let sealed = cx.vault().reseal(&Sealed(key.sealed), &before, &after)?;
        secret::Entity::update_many()
            .col_expr(C::WorkspaceId, Expr::value(to.uuid()))
            .col_expr(C::Sealed, Expr::value(sealed.0))
            .col_expr(C::Former, Expr::value(key.former || has_one))
            .filter(of_the_list(from).add(C::Id.eq(key.id)))
            .exec(txn.conn())
            .await?;
    }
    Ok(())
}

/// Erases the keys. Nobody is found on the list without them.
pub(crate) async fn erase(txn: &Txn, workspace: WorkspaceId) -> Result<(), DbErr> {
    erase_rows(txn, &SECRETS, workspace).await
}

// SPDX-License-Identifier: Apache-2.0
//! The kinds of row a module may open in "Your turn", and how the open ones are found again.
//!
//! A module opens and closes its rows with `turns.list@1`, in the transaction that changes its record. The list is
//! filled once from the records themselves: after an update that brings a kind, and when the list was switched off for a
//! while. Only the module knows which of its records wait, so it declares each kind with a reader of them. The module of
//! the list asks for them with [`ModuleContext::waiting`].

use std::sync::Arc;

use ever_pinler_core::actor::Actor;
use ever_pinler_core::async_trait;
use ever_pinler_core::id::PersonId;
use ever_pinler_core::name::{ModuleId, TurnKind};
use ever_pinler_core::record::RecordRef;
use ever_pinler_db::TenantTxn;
use ever_pinler_http::ApiResult;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_turns_api::{OpenTurn, TurnForm};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::context::ModuleContext;
use crate::directory::Unavailable;
use crate::others::{Neighbour, in_time};

/// A page of the records of one project that wait.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenPage {
    /// The project.
    pub project: ProjectId,
    /// The id of the last record of the page before, or nothing for the first one.
    pub after: Option<Uuid>,
    /// How many at most.
    pub limit: u32,
}

/// Finds the records of one kind of row that wait for a person now. It runs in the context of its own module.
#[async_trait]
pub trait OpenRecords: Send + Sync + 'static {
    /// The rows of the records that wait, ordered by the id of the record. An empty page is the end.
    ///
    /// Whoever fills the list opens the rows in the same transaction. The reader holds the records until then by writing
    /// each as it is, so a change of one waits until its row is there, and then closes it.
    async fn page(
        &self,
        cx: &ModuleContext,
        txn: &TenantTxn,
        page: &OpenPage,
    ) -> ApiResult<Vec<OpenTurn>>;
}

/// Hears what a person does with a row beside deciding it. For a kind whose record says itself until when it waits or who
/// has it, so that the row and the record agree. It runs in the context of its own module, in the transaction that changes
/// the row, and a refusal of it leaves the row as it was.
#[async_trait]
pub trait FollowsRow: Send + Sync + 'static {
    /// Somebody put the row off until this time.
    async fn later(
        &self,
        cx: &ModuleContext,
        txn: &TenantTxn,
        record: &RecordRef,
        until: OffsetDateTime,
        by: &Actor,
    ) -> ApiResult<()>;

    /// Somebody gave the row to a person, or to nobody in particular.
    async fn give(
        &self,
        cx: &ModuleContext,
        txn: &TenantTxn,
        record: &RecordRef,
        to: Option<PersonId>,
        by: &Actor,
    ) -> ApiResult<()>;
}

/// A kind of row a module may open.
#[derive(Clone)]
pub struct TurnDecl {
    /// Its sentence, its button, its place in the list and who may decide.
    pub form: TurnForm,
    open: Arc<dyn OpenRecords>,
    follows: Option<Arc<dyn FollowsRow>>,
}

impl TurnDecl {
    /// A kind of this form, whose records this reader finds.
    #[must_use]
    pub fn new(form: TurnForm, open: impl OpenRecords) -> Self {
        Self {
            form,
            open: Arc::new(open),
            follows: None,
        }
    }

    /// Whose record hears when a row is put off or given to somebody.
    #[must_use]
    pub fn followed_by(mut self, follows: impl FollowsRow) -> Self {
        self.follows = Some(Arc::new(follows));
        self
    }
}

impl std::fmt::Debug for TurnDecl {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "TurnDecl({})", self.form.kind)
    }
}

/// A kind of row of the build, with the module that declares it.
#[derive(Debug, Clone)]
pub struct DeclaredTurn {
    /// The module.
    pub module: ModuleId,
    /// The kind.
    pub decl: TurnDecl,
}

/// The kinds of row of a build, in the order of its modules and, within a module, as it declares them.
#[derive(Debug, Clone, Default)]
pub struct TurnKinds(Vec<DeclaredTurn>);

impl TurnKinds {
    /// These kinds, in this order.
    #[must_use]
    pub const fn new(kinds: Vec<DeclaredTurn>) -> Self {
        Self(kinds)
    }

    /// Every kind, in order.
    #[must_use]
    pub fn all(&self) -> &[DeclaredTurn] {
        &self.0
    }

    /// The kind of this name.
    #[must_use]
    pub fn named(&self, kind: &TurnKind) -> Option<&DeclaredTurn> {
        self.0.iter().find(|one| one.decl.form.kind == *kind)
    }

    /// Each kind two modules declare, naming both, for the start to refuse.
    #[must_use]
    pub fn problems(&self) -> Vec<String> {
        let mut problems = Vec::new();
        for (place, one) in self.0.iter().enumerate() {
            let kind = &one.decl.form.kind;
            let mut earlier = self.0[..place].iter();
            let first = earlier.find(|it| it.decl.form.kind == *kind);
            if let Some(first) = first {
                problems.push(format!(
                    "turn {kind} is declared by both {} and {}",
                    first.module, one.module
                ));
            }
        }
        problems
    }
}

/// The records of every module that wait for a person, from [`ModuleContext::waiting`].
#[derive(Debug, Clone, Copy)]
pub struct Waiting<'a>(&'a ModuleContext);

impl ModuleContext {
    /// What waits for a person in the records of other modules. For the module that keeps the list "Your turn".
    #[must_use]
    pub const fn waiting(&self) -> Waiting<'_> {
        Waiting(self)
    }
}

impl Waiting<'_> {
    /// A page of the records of this kind that wait now, held until the transaction ends.
    pub async fn page(
        self,
        txn: &TenantTxn,
        kind: &TurnKind,
        page: &OpenPage,
    ) -> ApiResult<Vec<OpenTurn>> {
        let (neighbour, decl) = self.declared(txn, kind).await?;
        in_time(decl.open.page(&neighbour.cx, txn, page)).await
    }

    /// Tells the module of the record that a person put its row off. Nothing happens for a kind that does not listen.
    pub async fn later(
        self,
        txn: &TenantTxn,
        kind: &TurnKind,
        record: &RecordRef,
        until: OffsetDateTime,
        by: &Actor,
    ) -> ApiResult<()> {
        let (neighbour, decl) = self.declared(txn, kind).await?;
        let Some(follows) = decl.follows else {
            return Ok(());
        };
        in_time(follows.later(&neighbour.cx, txn, record, until, by)).await
    }

    /// Tells the module of the record that a person gave its row to somebody. Nothing happens for a kind that does not
    /// listen.
    pub async fn give(
        self,
        txn: &TenantTxn,
        kind: &TurnKind,
        record: &RecordRef,
        to: Option<PersonId>,
        by: &Actor,
    ) -> ApiResult<()> {
        let (neighbour, decl) = self.declared(txn, kind).await?;
        let Some(follows) = decl.follows else {
            return Ok(());
        };
        in_time(follows.give(&neighbour.cx, txn, record, to, by)).await
    }

    async fn declared(
        self,
        txn: &TenantTxn,
        kind: &TurnKind,
    ) -> Result<(Neighbour, TurnDecl), Unavailable> {
        let neighbour = self.0.neighbour(txn.scope(), kind.module()).await?;
        let mut declared = neighbour.module.turns().into_iter();
        let decl = declared.find(|one| one.form.kind == *kind);
        let decl = decl.ok_or(Unavailable::NotInstalled)?;
        Ok((neighbour, decl))
    }
}

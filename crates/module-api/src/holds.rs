// SPDX-License-Identifier: Apache-2.0
//! Where a record is in use: the records of other modules that name it, such as the campaigns that write to a segment.
//! For "Where is this in use" and for the warning before something is deleted. Whoever shows it asks with
//! [`ModuleContext::holds`].
//!
//! **The answer is for reading and is no lock.** Another record may name it a moment later, so nobody may count on it: a
//! module whose record goes away keeps working, and says on its own page what is missing.

use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::name::{ModuleId, RecordKind};
use ever_pinler_core::principal::Principal;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_http::ApiResult;
use ever_pinler_projects_api::ProjectId;
use futures_util::future::join_all;
use uuid::Uuid;

use crate::cards::{Card, MAX_CARDS};
use crate::context::ModuleContext;
use crate::directory::Unavailable;
use crate::others::Neighbour;

/// How many records of one kind are named for each record that is asked about.
pub const MAX_HOLDERS: usize = 20;

/// A record that uses one of those that were asked about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Holder {
    /// The record that is used.
    pub held: Uuid,
    /// The one that uses it.
    pub card: Card,
}

/// What a module found about the records it was asked for.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct InUse {
    /// The records that use them.
    pub holders: Vec<Holder>,
    /// Those of them that a record uses which the caller may not see. That is all the caller hears of it: no name, no
    /// number and no kind, but not that nobody uses it either.
    pub unseen: Vec<Uuid>,
}

/// Finds the records of its module that use a record of another one. It runs in the context of its own module.
#[async_trait]
pub trait Holds: Send + Sync + 'static {
    /// The records of a project that use one of these, up to `limit` **for each** of them, the ones that work now before
    /// those that ended. One that uses two of them comes twice. A limit for all of them together would let one that is
    /// used often hide the others.
    async fn read(
        &self,
        cx: &ModuleContext,
        caller: &Principal,
        project: ProjectId,
        ids: &[Uuid],
        limit: usize,
    ) -> ApiResult<InUse>;
}

/// A kind of record of this module that uses a kind of record of another one, or of its own.
#[derive(Clone)]
pub struct HoldsDecl {
    /// The module of the record that is used. Nobody asks where that module is not in the build.
    pub of_module: ModuleId,
    /// The kind of that record.
    pub of: RecordKind,
    /// The kind of record that uses it.
    pub record: RecordKind,
    /// What a person calls several of those, such as "Campaigns".
    pub title: String,
    /// Finds them.
    pub holds: Arc<dyn Holds>,
}

impl HoldsDecl {
    fn is_about(&self, module: &ModuleId, kind: &RecordKind) -> bool {
        self.of_module == *module && self.of == *kind
    }

    /// Its name among those of its module, for the start to compare.
    pub(crate) fn name(&self) -> String {
        format!("{} of {}.{}", self.record, self.of_module, self.of)
    }
}

impl std::fmt::Debug for HoldsDecl {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "HoldsDecl({})", self.name())
    }
}

/// The records of one kind that use what was asked about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldBy {
    /// The module they belong to.
    pub module: ModuleId,
    /// Their kind.
    pub record: RecordKind,
    /// What a person calls several of them.
    pub title: String,
    /// They, or why this module could not be asked, for the log. The page says that this part could not be read, and never
    /// that nothing uses the record.
    pub answer: Result<FoundHolders, Unavailable>,
}

/// What was found of one kind.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FoundHolders {
    /// Up to [`MAX_HOLDERS`] for each record that was asked about.
    pub holders: Vec<Holder>,
    /// The records that more of this kind use than are named here.
    pub more: Vec<Uuid>,
    /// The records that something of this kind uses which the caller may not see. The page says "also used where you
    /// cannot look".
    pub unseen: Vec<Uuid>,
}

/// Where the records of a module are in use, from [`ModuleContext::holds`].
#[derive(Debug, Clone, Copy)]
pub struct AllHolds<'a>(&'a ModuleContext);

impl ModuleContext {
    /// Which records of this installation use a record.
    #[must_use]
    pub const fn holds(&self) -> AllHolds<'_> {
        AllHolds(self)
    }
}

impl AllHolds<'_> {
    /// Which records of a project use these, which are all of one kind: one entry for each kind that may, also when it finds
    /// none. All modules are asked at once, each has two seconds, and one that fails, is off or was left out by the
    /// operator stops no other: its entry says that it could not be read.
    pub async fn of(
        self,
        caller: &Principal,
        project: ProjectId,
        (module, kind): (&ModuleId, &RecordKind),
        ids: &[Uuid],
    ) -> ApiResult<Vec<HeldBy>> {
        if ids.len() > MAX_CARDS {
            let sentence = format!("Ask for at most {MAX_CARDS} records at once.");
            return Err(Problem::bad_request(sentence).into());
        }
        let running = self.0.neighbours(&TenantScope::of(caller)).await?;
        let everyone = self.0.directory().everyone().await?;
        let mut declared = Vec::new();
        for installed in &everyone {
            let id = installed.module.id();
            let neighbour = running.iter().find(|one| one.module.id() == id);
            let mut kinds = installed.module.holds();
            kinds.retain(|decl| decl.is_about(module, kind));
            declared.extend(kinds.into_iter().map(|decl| (id.clone(), neighbour, decl)));
        }
        let asked = declared.iter().map(async |(_, neighbour, decl)| {
            let neighbour: &Neighbour = neighbour.ok_or(Unavailable::NotInstalled)?;
            let (cx, limit) = (&neighbour.cx, MAX_HOLDERS + 1);
            let read = decl.holds.read(cx, caller, project, ids, limit);
            let found = neighbour.read(read).await?;
            Ok(found.asked_for(project, ids))
        });
        let answers = join_all(asked).await;
        let found = declared.into_iter().zip(answers);
        let found = found.map(|((module, _, decl), answer)| HeldBy {
            module,
            record: decl.record,
            title: decl.title,
            answer,
        });
        Ok(found.collect())
    }
}

impl InUse {
    /// What the page shows of it. A module that answers with a record of another project, or about one nobody asked for,
    /// shows nothing by it. Whether there is more is looked at before that, so that such an answer does not look whole.
    fn asked_for(self, project: ProjectId, ids: &[Uuid]) -> FoundHolders {
        let mut found = FoundHolders::default();
        for id in ids {
            let of_this_one = self.holders.iter().filter(|one| one.held == *id);
            if of_this_one.clone().count() > MAX_HOLDERS {
                found.more.push(*id);
            }
            let here = of_this_one.filter(|one| one.card.project == project);
            found.holders.extend(here.take(MAX_HOLDERS).cloned());
            if self.unseen.contains(id) {
                found.unseen.push(*id);
            }
        }
        found
    }
}

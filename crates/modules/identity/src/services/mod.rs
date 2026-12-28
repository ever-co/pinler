// SPDX-License-Identifier: Apache-2.0
//! What other modules ask of this one: the contract `identity-api` on the tables.

use std::collections::BTreeSet;
use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError, Nothing};
use ever_pinler_core::id::{PersonId, WorkspaceId};
use ever_pinler_core::problem::Problem;
use ever_pinler_core::transaction::Transaction;
use ever_pinler_db::{DbErr, TenantTxn, Txn, unanswered};
use ever_pinler_identity_api::{
    Accounts, BrowserCookies, EndedKeySession, People, PersonCard, RunPlace, Session,
    SessionDigest, Sessions, SignIn, SignInOffer, VisitorLimit, Visitors, WorkspaceOwner,
    check_count, no_verified_account, sign_in_is_off, visitor_workspace,
};
use ever_pinler_module_api::{ModuleContext, ServiceRegistrar};
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::ExprTrait as _;

use crate::people;
use crate::sessions;
use crate::settings::IdentitySettings;
use crate::tables::visitor_start;

/// All five services. The settings do not change while the program runs, so they are read once.
struct IdentityService {
    cx: ModuleContext,
    settings: IdentitySettings,
}

pub(crate) fn register(registrar: &mut ServiceRegistrar) {
    registrar.provide::<dyn Sessions>(|cx| Arc::new(IdentityService::new(cx)));
    registrar.provide::<dyn People>(|cx| Arc::new(IdentityService::new(cx)));
    registrar.provide::<dyn Accounts>(|cx| Arc::new(IdentityService::new(cx)));
    registrar.provide::<dyn SignIn>(|cx| Arc::new(IdentityService::new(cx)));
    registrar.provide::<dyn Visitors>(|cx| Arc::new(IdentityService::new(cx)));
}

impl IdentityService {
    fn new(cx: &ModuleContext) -> Self {
        Self {
            cx: cx.clone(),
            settings: IdentitySettings::of(cx),
        }
    }

    async fn begin(&self) -> Result<Txn, DbErr> {
        self.cx.db().plain_txn().await
    }

    async fn session(&self, digest: SessionDigest) -> Result<Option<Session>, DbErr> {
        let txn = self.begin().await?;
        sessions::find(&txn, &self.settings.bindings, &digest).await
    }

    async fn end_key(&self, ended: &EndedKeySession) -> Result<(), DbErr> {
        let txn = self.begin().await?;
        sessions::end_key_session(&txn, ended).await?;
        txn.commit().await
    }
}

#[async_trait]
impl Sessions for IdentityService {
    async fn find(&self, _: &Call, digest: SessionDigest) -> Answer<Option<Session>> {
        self.session(digest).await.map_err(unanswered)
    }

    async fn end_key_session(&self, _: &Call, ended: EndedKeySession) -> Answer<Nothing> {
        self.end_key(&ended).await.map_err(unanswered)?;
        Ok(Nothing {})
    }

    async fn key_session_has_ended(&self, _: &Call, digest: SessionDigest) -> Answer<bool> {
        let txn = self.begin().await.map_err(unanswered)?;
        let found = sessions::key_session_has_ended(&txn, &digest).await;
        found.map_err(unanswered)
    }
}

#[async_trait]
impl People for IdentityService {
    async fn find(&self, _: &Call, ids: Vec<PersonId>) -> Answer<Vec<PersonCard>> {
        check_count(&ids)?;
        let txn = self.begin().await.map_err(unanswered)?;
        let found = people::with_ids(&txn, &self.settings.bindings, &ids).await;
        let mut found = found.map_err(unanswered)?;
        // Taking a card out answers an id that was asked twice once.
        Ok(ids.iter().filter_map(|id| found.remove(id)).collect())
    }

    async fn owners_of(
        &self,
        _: &Call,
        workspaces: Vec<WorkspaceId>,
    ) -> Answer<Vec<WorkspaceOwner>> {
        check_count(&workspaces)?;
        let txn = self.begin().await.map_err(unanswered)?;
        let owners = people::owning(&txn, &self.settings.bindings, &workspaces).await;
        let owners = owners.map_err(unanswered)?;
        let mut seen = BTreeSet::new();
        let each_once = workspaces.into_iter().filter(|id| seen.insert(*id));
        let of_one = |workspace: WorkspaceId| {
            let its = owners
                .iter()
                .filter(move |one| one.own_workspace.id == workspace);
            its.cloned()
                .map(move |person| WorkspaceOwner { workspace, person })
        };
        Ok(each_once.flat_map(of_one).collect())
    }
}

#[async_trait]
impl Accounts for IdentityService {
    async fn verified(
        &self,
        _: &Call,
        cookies: BrowserCookies,
    ) -> Answer<Result<Session, Problem>> {
        if !self.settings.offer.methods.any() {
            return Ok(Err(sign_in_is_off()));
        }
        let value = cookies.session(self.settings.is_encrypted);
        let keys = self.settings.keys.as_ref();
        let digest = value
            .zip(keys)
            .and_then(|(value, keys)| keys.session_digest(value));
        let Some(digest) = digest else {
            return Ok(Err(no_verified_account()));
        };
        let session = self.session(digest).await.map_err(unanswered)?;
        let verified = session.filter(|session| session.person.is_proven());
        Ok(verified.ok_or_else(no_verified_account))
    }
}

#[async_trait]
impl SignIn for IdentityService {
    async fn offer(&self, _: &Call, _: Nothing) -> Answer<SignInOffer> {
        Ok(self.settings.offer.clone())
    }
}

#[async_trait]
impl Visitors for IdentityService {
    async fn take_project(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        _: Nothing,
    ) -> Answer<Result<Nothing, Problem>> {
        take(call, transaction, VisitorLimit::Projects).await
    }

    async fn take_run(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        run: RunPlace,
    ) -> Answer<Result<Nothing, Problem>> {
        let is_visitor = visitor_workspace(call)?.is_some();
        if is_visitor && run.audit_pages > VisitorLimit::AuditPages.most() {
            return Ok(Err(VisitorLimit::AuditPages.refusal()));
        }
        take(call, transaction, VisitorLimit::Runs).await
    }
}

/// Takes one place in the workspace of a visitor. One statement checks and counts, so what is asked at the same moment
/// cannot all get the last place.
async fn take(
    call: &Call,
    transaction: &dyn Transaction,
    limit: VisitorLimit,
) -> Answer<Result<Nothing, Problem>> {
    let Some(workspace) = visitor_workspace(call)? else {
        return Ok(Ok(Nothing {}));
    };
    let txn = TenantTxn::of_caller(transaction).map_err(unanswered)?;
    if txn.scope() != &call.scope()? {
        let log = "the transaction is for another workspace than the call";
        return Err(CallError::permanent("other_workspace", log));
    }
    let count = match limit {
        VisitorLimit::Projects => visitor_start::Column::ProjectsTaken,
        VisitorLimit::Runs | VisitorLimit::AuditPages => visitor_start::Column::RunsTaken,
    };
    let taken = visitor_start::Entity::update_many()
        .col_expr(count, Expr::col(count).add(1))
        .filter(visitor_start::Column::VisitorWorkspaceId.eq(workspace.uuid()))
        .filter(count.lt(limit.most()))
        .exec(txn.conn())
        .await;
    let taken = taken.map_err(unanswered)?;
    if taken.rows_affected == 0 {
        return Ok(Err(limit.refusal()));
    }
    Ok(Ok(Nothing {}))
}

#[cfg(test)]
mod tests;

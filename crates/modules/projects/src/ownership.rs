// SPDX-License-Identifier: Apache-2.0
//! Finding out whether the people of a workspace run the site of a project.
//!
//! A site is proven by one of two things only its owner can put there, a record of the domain or a tag on the home page.
//! Each is a plugin of [`OwnershipProof`]. Both hold the token of the project, which is made once and never changes. Each
//! check looks again at what stands there now, the record first, so a proof ends at the check after it was taken away. It
//! does not end while nobody can look: a site that is down for an hour is still the site of its owner. A proof that
//! holds is looked at again every week.

pub(crate) mod again;

use std::sync::Arc;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use ever_pinler_core::contract::Call;
use ever_pinler_core::principal::Workspace;
use ever_pinler_core::problem::Problem;
use ever_pinler_http::{ApiError, ApiResult};
use ever_pinler_module_api::{ModuleContext, Unavailable};
use ever_pinler_ownership_proof_api::{Claim, Marker, OwnershipProof, Proof, ProofToken};
use ever_pinler_projects_api::{Project, ProjectId, project_not_found};
use time::Duration;

use crate::proof::OwnershipView;
use crate::store;
use crate::store::proofs::{Checked, Kept};
use crate::tables::ownership::Method;

const TOKEN_BYTES: usize = 18;
/// How long a person waits for a check: the name servers, then a home page behind three redirects.
const LOOK_WITHIN: Duration = Duration::MINUTE;
/// Stands beside the other problems when a proof broke off without a sentence of its own.
const NOT_LOOKED: &str = "This check did not run. Try again in a few minutes.";
const TOO_SOON: &str =
    "Pinler looked at this site less than a minute ago. Wait a minute, then check again.";
/// How long whoever checked too soon waits at the most.
const WAIT_SECONDS: u64 = 60;

/// The proof of a project's site for the people of one workspace.
pub(crate) struct Ownership<'a> {
    cx: &'a ModuleContext,
    call: Call,
}

/// One way to prove a site.
struct Way {
    method: Method,
    /// What the owner puts there.
    written: String,
    proof: Arc<dyn OwnershipProof>,
}

impl<'a> Ownership<'a> {
    pub(crate) fn of(cx: &'a ModuleContext, workspace: &Workspace) -> Self {
        let mut call = cx.call(workspace);
        call.deadline = cx.now() + LOOK_WITHIN;
        Self { cx, call }
    }

    /// Where the proof stands. The first who asks makes the token.
    pub(crate) async fn read(&self, id: ProjectId) -> ApiResult<OwnershipView> {
        let (project, kept) = self.kept(id).await?;
        let ways = self.ways(&token_of(&kept)?).await?;
        Ok(view(project, kept, ways))
    }

    /// Looks at the site again and keeps what was found.
    pub(crate) async fn check(&self, id: ProjectId) -> ApiResult<OwnershipView> {
        let (project, kept) = self.kept(id).await?;
        let token = token_of(&kept)?;
        let ways = self.ways(&token).await?;
        self.begin(id).await?;
        // No transaction waits for somebody else's site.
        let host = project.domain.clone();
        let checked = self.look(&ways, Claim { host, token }, kept.method).await;
        let txn = self.cx.txn(&self.call.scope()?).await?;
        store::proofs::save(&txn, id, checked, self.cx.now()).await?;
        let saved = store::proofs::find(&txn, id).await?;
        let saved = saved.ok_or_else(project_not_found)?;
        txn.commit().await?;
        Ok(view(project, saved, ways))
    }

    /// Nobody's button makes this server ask a site again and again.
    async fn begin(&self, id: ProjectId) -> ApiResult<()> {
        let txn = self.cx.txn(&self.call.scope()?).await?;
        if !store::proofs::may_look(&txn, id, self.cx.now()).await? {
            let refused = Problem::new(429, "checked_just_now", TOO_SOON);
            return Err(ApiError::from(refused).retry_after(WAIT_SECONDS));
        }
        txn.commit().await?;
        Ok(())
    }

    async fn kept(&self, id: ProjectId) -> ApiResult<(Project, Kept)> {
        let txn = self.cx.txn(&self.call.scope()?).await?;
        let project = store::find(&txn, id).await?;
        let project = project.ok_or_else(project_not_found)?;
        if let Some(kept) = store::proofs::find(&txn, id).await? {
            return Ok((project, kept));
        }
        let token = new_token().map_err(ApiError::internal)?;
        store::proofs::begin(&txn, id, token, self.cx.now()).await?;
        let kept = store::proofs::find(&txn, id).await?;
        let kept = kept.ok_or_else(project_not_found)?;
        txn.commit().await?;
        Ok((project, kept))
    }

    /// The record of the domain, then the tag on its home page. A build without one of them proves no site, because
    /// what an owner reads names both.
    async fn ways(&self, token: &ProofToken) -> ApiResult<[Way; 2]> {
        let scope = self.call.scope()?;
        let proofs = self.cx.contributions::<dyn OwnershipProof>(&scope).await?;
        for broken in &proofs.broken {
            tracing::warn!(part = ?broken.part, "a proof of a site could not be built");
        }
        let mut record = None;
        let mut tag = None;
        for found in proofs.working {
            let proof = found.contract;
            let marker = proof.instructions(&self.call, token.clone()).await?;
            let (place, method, written) = match marker {
                Marker::Record { value } => (&mut record, Method::Dns, value),
                Marker::Tag { html } => (&mut tag, Method::Meta, html),
            };
            place.get_or_insert(Way {
                method,
                written,
                proof,
            });
        }
        let both = record.zip(tag).map(|(record, tag)| [record, tag]);
        both.ok_or_else(|| Unavailable::NotInstalled.into())
    }

    /// Tries the ways in their order and stops at the first that holds. When none does, the way that proved the site
    /// `before` decides: only when it was looked for and is not there, the proof is over.
    async fn look(&self, ways: &[Way], claim: Claim, before: Option<Method>) -> Checked {
        let mut problems = Vec::new();
        let mut stands = None;
        for way in ways {
            let problem = match self.look_for(way, claim.clone()).await {
                Proof::Proven => return Checked::Proven(way.method),
                Proof::Missing { why } => why,
                Proof::NotLooked { why } => {
                    if before == Some(way.method) {
                        stands = Some(why.clone());
                    }
                    why
                }
            };
            problems.push(problem);
        }
        stands.map_or(Checked::NotProven(problems), Checked::Stands)
    }

    /// A way that broke off did not look either.
    async fn look_for(&self, way: &Way, claim: Claim) -> Proof {
        let found = way.proof.check(&self.call, claim).await;
        found.unwrap_or_else(|error| {
            tracing::warn!(method = ?way.method, code = %error.code, "a proof of a site was not checked");
            let why = error.person.unwrap_or_else(|| NOT_LOOKED.to_owned());
            Proof::NotLooked { why }
        })
    }
}

fn view(project: Project, kept: Kept, ways: [Way; 2]) -> OwnershipView {
    let [record, tag] = ways.map(|way| way.written);
    OwnershipView::new(project.domain, kept, record, tag)
}

/// What only this server knows until it stands on the site.
fn new_token() -> Result<String, getrandom::Error> {
    let mut bytes = [0; TOKEN_BYTES];
    getrandom::fill(&mut bytes)?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

fn token_of(kept: &Kept) -> ApiResult<ProofToken> {
    let token = ProofToken::new(kept.token.clone());
    token.map_err(ApiError::internal)
}

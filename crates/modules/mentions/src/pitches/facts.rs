// SPDX-License-Identifier: Apache-2.0
//! What a pitch is checked against: the sites of the project, what its product profile says, who writes, and the page.

use ever_pinler_core::contract::Call;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_host_rules::site::belongs_to_site;
use ever_pinler_http::ApiResult;
use ever_pinler_module_api::ModuleContext;
use ever_pinler_projects_api::Project;
use ever_pinler_submissions_api::ProductProfile;

use crate::domain::pitches::checks::Context;
use crate::domain::pitches::fields::profile_text;
use crate::domain::pitches::kinds::ConsentRegion;
use crate::domain::pitches::message::{Draft, Sender};
use crate::domain::product::{Product, host_of_site};
use crate::domain::threads::kinds::PitchPurpose;
use crate::domain::threads::steps::{outreach_checks, quote_source};
use crate::neighbours::profile;
use crate::tables::pitch::{self, Checks};
use crate::threads::replies;

/// What the project and its product profile say. It is read before a transaction, because another module answers it.
#[derive(Debug, Clone)]
pub(crate) struct Facts {
    /// The own sites of the project.
    pub(crate) own_hosts: Vec<String>,
    website: Option<String>,
    domain: String,
    profile_text: String,
}

/// What a message is about, as far as its checks depend on it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct About<'a> {
    pub(crate) purpose: PitchPurpose,
    /// The site of the prospect.
    pub(crate) host: &'a str,
    /// What a quote may come from: the page, and for an answer also the replies it answers.
    pub(crate) quotable: Option<&'a str>,
    pub(crate) consent_region: Option<ConsentRegion>,
}

impl<'a> About<'a> {
    pub(crate) const fn of(
        row: &'a pitch::Model,
        host: &'a str,
        quotable: Option<&'a str>,
    ) -> Self {
        Self {
            purpose: row.purpose,
            host,
            quotable,
            consent_region: row.consent_region,
        }
    }
}

/// What a quote in a stored pitch may come from, as it is in this transaction.
pub(crate) async fn quotable(txn: &TenantTxn, row: &pitch::Model) -> Result<Option<String>, DbErr> {
    let texts = replies::texts_for(txn, row.purpose, row.thread_id).await?;
    Ok(quote_source(row.purpose, row.page_text.as_deref(), &texts))
}

impl Facts {
    pub(crate) async fn read(
        cx: &ModuleContext,
        scope: &TenantScope,
        call: &Call,
        project: &Project,
    ) -> ApiResult<Self> {
        let profile = profile(cx, scope, call, project.id).await?;
        Ok(Self::of(project, profile.as_ref()))
    }

    pub(crate) fn of(project: &Project, profile: Option<&ProductProfile>) -> Self {
        Self {
            own_hosts: Product::of(project, profile).terms().hosts,
            website: profile.and_then(|profile| profile.website_url.clone()),
            domain: project.domain.clone(),
            profile_text: profile_text(profile),
        }
    }

    fn is_own(&self, address: &str) -> bool {
        let host = host_of_site(address);
        host.is_some_and(|host| self.own_hosts.iter().any(|own| belongs_to_site(&host, own)))
    }

    /// The page a pitch proposes: one of the project's own sites, by default the website of the product.
    pub(crate) fn target(&self, asked: Option<String>) -> Result<String, Problem> {
        if let Some(asked) = asked {
            if self.is_own(&asked) {
                return Ok(asked);
            }
            let sites = self.own_hosts.join(" or ");
            let sentence = format!("Propose a page of your own site, such as one on {sites}.");
            return Err(Problem::bad_request(sentence));
        }
        let website = self.website.clone().filter(|website| self.is_own(website));
        Ok(website.unwrap_or_else(|| format!("https://{}/", self.domain)))
    }

    /// The findings of a message now.
    pub(crate) fn checks(
        &self,
        draft: &Draft,
        about: About<'_>,
        sender: Option<&Sender>,
    ) -> Checks {
        let context = Context {
            own_hosts: self.own_hosts.clone(),
            prospect_host: about.host.to_owned(),
            page_text: about.quotable.map(str::to_owned),
            profile_text: self.profile_text.clone(),
            sender: sender.cloned(),
            consent_region: about.consent_region,
        };
        Checks(outreach_checks(draft, &context, about.purpose))
    }
}

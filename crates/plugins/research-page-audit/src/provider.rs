// SPDX-License-Identifier: Apache-2.0
//! The audit behind `research.provider@1`.

use std::sync::Arc;

use ever_pinler_apart::Apart;
use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError, Nothing};
use ever_pinler_core::name::PartId;
use ever_pinler_page_reader::{Reader, Waits};
use ever_pinler_page_rule_api::{LeftOut, PageMethod, PageRuleBook, PageRules, RulePage};
use ever_pinler_plugin_api::client::log_only;
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::outbound::Outbound;
use ever_pinler_plugin_api::plugin::not_offered;
use ever_pinler_research_provider_api::{
    KeywordOverview, KeywordOverviewRequest, Plan, Project, ResearchProvider, RunRequest,
    RunResult, ServedRun, UNKNOWN_OPERATION,
};

use crate::coverage::{self, Missing};
use crate::evidence::append;
use crate::input::{Asked, Source, UNKNOWN_OR_BROKEN_RULE, UNKNOWN_RULE};
use crate::live::{self, Live};
use crate::page::{self, Sheet, UNREADABLE, Way};
use crate::served::ServedPages;
use crate::{AUDIT, AuditLimits};

/// Audits pages with the client and the page rules of its handle.
#[derive(Debug, Clone)]
pub struct SiteAudit {
    host: HostHandle,
    limits: AuditLimits,
}

/// The page rules an audit asks.
struct Rules {
    book: PageRuleBook,
    /// The plugins the book was made of, in its order.
    plugins: Vec<PartId>,
    /// The plugins whose rules are not in the book.
    missing: Vec<Missing>,
}

fn refused(sentence: impl Into<String>) -> CallError {
    let sentence = sentence.into();
    CallError::permanent("invalid_input", sentence.clone()).person(sentence)
}

impl SiteAudit {
    /// The audit of this handle, with the limits of the product.
    #[must_use]
    pub fn new(host: HostHandle) -> Self {
        Self {
            host,
            limits: AuditLimits::default(),
        }
    }

    /// With other limits.
    #[must_use]
    pub const fn limits(mut self, limits: AuditLimits) -> Self {
        self.limits = limits;
        self
    }

    /// The page rules that are on for the caller, each plugin asked apart from the audit. An audit goes on without one
    /// that cannot run, and its result says so, because a page would look better than it is.
    async fn rules(&self, call: &Call) -> Answer<Rules> {
        let mut plugins = Vec::new();
        let mut working = Vec::new();
        let mut missing = Vec::new();
        for (plugin, rules) in self.host.contracts::<dyn PageRules>()? {
            match rules {
                Ok(rules) => {
                    plugins.push(plugin);
                    let apart = Apart::new(rules, self.limits.rules);
                    working.push(Arc::new(apart) as Arc<dyn PageRules>);
                }
                Err(why) => missing.push(Missing::everywhere(&plugin, &why)),
            }
        }
        let book = PageRuleBook::read(call, working).await;
        let refused = book.left_out().iter();
        let refused = refused.filter_map(|one| Some((plugins.get(one.place)?, &one.why)));
        missing.extend(refused.map(|(plugin, why)| Missing::everywhere(plugin, why)));
        Ok(Rules {
            book,
            plugins,
            missing,
        })
    }

    /// Checks everything a person can fill in.
    async fn checked(&self, call: &Call, request: &RunRequest) -> Answer<(Asked, Rules)> {
        if request.operation != AUDIT {
            let log = format!("no offer {}", request.operation);
            return Err(CallError::permanent("unknown_operation", log).person(UNKNOWN_OPERATION));
        }
        let asked = Asked::read(request).map_err(refused)?;
        let rules = self.rules(call).await?;
        let chosen = asked.rule.as_deref();
        if chosen.is_some_and(|rule| !rules.book.can_choose(rule)) {
            let is_whole = rules.missing.is_empty();
            let sentence = if is_whole {
                UNKNOWN_RULE
            } else {
                UNKNOWN_OR_BROKEN_RULE
            };
            return Err(refused(sentence));
        }
        Ok((asked, rules))
    }

    async fn audit(
        &self,
        call: &Call,
        request: &RunRequest,
        pages: &Arc<dyn Outbound>,
    ) -> Answer<RunResult> {
        let checked = self.checked(call, request).await.map_err(log_only)?;
        let (asked, rules) = checked;
        let Rules {
            book,
            plugins,
            mut missing,
        } = rules;
        let judged = self.judge(call, &book, &asked, &request.project, pages);
        let (mut result, failed) = judged.await?;
        for one in failed {
            if let Some(plugin) = plugins.get(one.place) {
                Missing::on_a_page(&mut missing, plugin, &one.why);
            }
        }
        if !missing.is_empty() {
            let row = coverage::of_missing_rules(&asked.start, &missing);
            result.observations.push(row);
        }
        Ok(result)
    }

    async fn judge(
        &self,
        call: &Call,
        rules: &PageRuleBook,
        asked: &Asked,
        project: &Project,
        pages: &Arc<dyn Outbound>,
    ) -> Answer<(RunResult, Vec<LeftOut>)> {
        let (pages_asked, sitemaps) = match &asked.source {
            Source::Pasted(html) => return self.pasted(call, rules, asked, html, project).await,
            Source::Site { pages, sitemaps } => (*pages, sitemaps.as_ref()),
        };
        let reader = Reader::new(Arc::clone(pages), Arc::new(Waits::from_now()));
        live::audit(Live {
            call,
            rules,
            reader: &reader,
            limits: &self.limits,
            project,
            asked,
            pages: pages_asked,
            sitemaps,
        })
        .await
    }

    /// Judges a page somebody pasted. Nothing is read from the site.
    async fn pasted(
        &self,
        call: &Call,
        rules: &PageRuleBook,
        asked: &Asked,
        html: &str,
        project: &Project,
    ) -> Answer<(RunResult, Vec<LeftOut>)> {
        let sheet = Sheet::new(&asked.start, PageMethod::Snapshot);
        let way = Way {
            site: asked.domain.clone(),
            ..Way::default()
        };
        let own = page::judge(html.to_owned(), sheet, asked.start.clone(), None, way);
        let (own, _) = own
            .await
            .ok_or_else(|| live::not_audited(UNREADABLE, UNREADABLE))?;
        let page = RulePage {
            url: asked.start.to_string(),
            html: html.to_owned(),
            method: PageMethod::Snapshot,
            project: project.clone(),
        };
        let mut result = RunResult::default();
        let rule = asked.rule.as_deref();
        let inspected = rules.inspect(call, &page, rule, &mut result).await;
        let failed = inspected
            .map_err(|limit| CallError::permanent("too_many_findings", limit.to_string()))?;
        append(&mut result, own);
        Ok((result, failed))
    }
}

#[async_trait]
impl ResearchProvider for SiteAudit {
    async fn plan(&self, call: &Call, request: RunRequest) -> Answer<Plan> {
        self.checked(call, &request).await?;
        Ok(Plan::FREE)
    }

    async fn run(&self, call: &Call, request: RunRequest) -> Answer<RunResult> {
        self.audit(call, &request, self.host.http()?).await
    }

    async fn configured(&self, _: &Call, _: Nothing) -> Answer<bool> {
        Ok(true)
    }

    async fn run_served(&self, call: &Call, served: ServedRun) -> Answer<RunResult> {
        let pages: Arc<dyn Outbound> = Arc::new(ServedPages::new(served.pages));
        self.audit(call, &served.run, &pages).await
    }

    async fn keyword_overview(
        &self,
        _: &Call,
        _: KeywordOverviewRequest,
    ) -> Answer<KeywordOverview> {
        Err(not_offered("keyword-overview"))
    }
}

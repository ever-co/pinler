// SPDX-License-Identifier: Apache-2.0
//! The job that sends one event to one webhook: six tries, each later than the one before.
//!
//! A delivery is marked as sending before the site is asked, and as delivered only with its answer. A server that stops
//! in between leaves it sending; the job runs again and the site gets the same id once more. The body is made for each
//! try from the version the event is about, so a late delivery never sends a newer text.

use std::time::Duration;

use ever_pinler_article_output::NofollowRule;
use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{CallError, Failure};
use ever_pinler_core::principal::Workspace;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_jobs::{Job, JobDecl, JobEnd, JobError, JobHandler, RetrySchedule};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_projects_api::{ProjectId, Projects};
use ever_pinler_vault::VaultError;
use ever_pinler_webhook_delivery_api::failure::NOT_REACHED;
use ever_pinler_webhook_delivery_api::{
    Answered, Delivery, DeliveryId, EventName, WebhookDelivery,
};
use url::Url;

use crate::articles::{find as find_article, version};
use crate::deliveries::{DELIVER, Outcome, begin, by_id, end};
use crate::drafts::Draft;
use crate::headlines::find as find_headline;
use crate::publishing::Published;
use crate::rendering::{NoHtml, html_of};
use crate::settings::find as find_settings;
use crate::site::{article_url, find as find_site};
use crate::tables::kinds::ArticleEvent;
use crate::tables::{delivery, webhook};
use crate::views::EventView;
use crate::webhooks::{REMOVED, of_delivery, secret_of};

/// How long one try may run, the answer of the site and what is around it.
const LONGEST: Duration = Duration::from_mins(2);
/// How many events one server sends at once.
const AT_ONCE: usize = 4;

const TURNED_OFF: &str = "The webhook was turned off. Turn it on and send the event again.";
const SHUT: &str =
    "The signing secret of this webhook does not open. Remove the webhook and add it again.";
const NO_SENDER: &str = "Pinler cannot send webhooks right now.";
const UNFINISHED: &str = "Pinler could not finish sending this event. Send it again.";

pub(crate) fn declared() -> JobDecl<ModuleContext> {
    JobDecl::new(DELIVER, Deliver)
        .parallel(AT_ONCE)
        .limit(LONGEST)
}

struct Deliver;

/// Why an event did not go out.
struct NotSent {
    /// For the person.
    sentence: String,
    log: String,
    /// Whether another try later may arrive.
    again: bool,
}

#[async_trait]
impl JobHandler<ModuleContext> for Deliver {
    async fn run(&self, cx: &ModuleContext, job: &Job) -> Result<(), JobError> {
        let (scope, id) = (job.scope()?, job.record()?);
        let attempt = i32::try_from(job.attempt).unwrap_or(i32::MAX);
        let now = cx.now();
        let txn = cx.txn(&scope).await?;
        let Some(delivery) = begin(&txn, id, attempt, now + LONGEST, now).await? else {
            txn.rollback().await?;
            return Ok(());
        };
        let webhook = of_delivery(&txn, &delivery).await?;
        txn.commit().await?;
        let webhook = webhook.ok_or_else(|| gone("webhook"))?;
        let unwanted = match (webhook.removed_at, webhook.enabled) {
            (Some(_), _) => Some(REMOVED),
            (None, false) => Some(TURNED_OFF),
            (None, true) => None,
        };
        if let Some(sentence) = unwanted {
            let failed = Outcome::Failed(sentence.to_owned());
            return keep(cx, &scope, &delivery, None, failed).await;
        }
        let (status, not_sent) = match send(cx, &scope, &delivery, &webhook).await? {
            Ok(answer) => {
                let status = Some(answer.status);
                let Some(sentence) = answer.problem() else {
                    return keep(cx, &scope, &delivery, status, Outcome::Delivered).await;
                };
                let log = sentence.clone();
                let again = true;
                (
                    status,
                    NotSent {
                        sentence,
                        log,
                        again,
                    },
                )
            }
            Err(not_sent) => (None, not_sent),
        };
        let wait = RetrySchedule::USUAL.wait_after(job.attempt);
        let Some(wait) = wait.filter(|_| not_sent.again) else {
            let failed = Outcome::Failed(not_sent.sentence);
            return keep(cx, &scope, &delivery, status, failed).await;
        };
        let later = Outcome::Later(not_sent.sentence, cx.now() + wait);
        keep(cx, &scope, &delivery, status, later).await?;
        Err(JobError::retry(not_sent.log))
    }

    /// The person sees that nobody tries any more, and can send the event again.
    async fn ended(&self, cx: &ModuleContext, job: &Job, _: &JobEnd) -> Result<(), JobError> {
        let scope = job.scope()?;
        let txn = cx.txn(&scope).await?;
        let delivery = by_id(&txn, job.record()?).await?;
        txn.rollback().await?;
        let Some(delivery) = delivery else {
            return Ok(());
        };
        let failed = Outcome::Failed(UNFINISHED.to_owned());
        keep(cx, &scope, &delivery, None, failed).await
    }
}

fn gone(what: &str) -> JobError {
    JobError::Permanent(format!("the {what} of the delivery is gone"))
}

async fn keep(
    cx: &ModuleContext,
    scope: &TenantScope,
    delivery: &delivery::Model,
    status: Option<u16>,
    outcome: Outcome,
) -> Result<(), JobError> {
    let txn = cx.txn(scope).await?;
    end(&txn, delivery, status, outcome, cx.now()).await?;
    txn.commit().await?;
    Ok(())
}

/// Signs the event and sends it. The outer error is one of ours, about which the site knows nothing.
async fn send(
    cx: &ModuleContext,
    scope: &TenantScope,
    delivery: &delivery::Model,
    webhook: &webhook::Model,
) -> Result<Result<Answered, NotSent>, JobError> {
    let workspace = cx.workspaces().get(scope.workspace()).await?;
    let workspace = workspace.ok_or_else(|| gone("workspace"))?;
    let found = cx.contributions::<dyn WebhookDelivery>(scope).await;
    let sender = match found {
        Ok(found) => found.working.into_iter().next(),
        Err(why) => return Ok(Err(no_sender(why.to_string()))),
    };
    let Some(sender) = sender else {
        return Ok(Err(no_sender("no plugin sends webhooks".to_owned())));
    };
    let secret = match secret_of(cx.vault(), scope.workspace(), webhook) {
        Ok(secret) => secret,
        Err(error) => return Ok(Err(shut(error))),
    };
    let body = body_of(cx, scope, &workspace, delivery).await?;
    let ours = |error: String| JobError::Permanent(error);
    let id = DeliveryId::new(delivery.id.to_string()).map_err(|error| ours(error.to_string()))?;
    let event = EventName::new(delivery.event.name()).map_err(|error| ours(error.to_string()))?;
    let url = Url::parse(&webhook.url).map_err(|error| ours(error.to_string()))?;
    let signed = Delivery::sign(id, event, url, body, &secret, cx.now());
    let signed = signed.map_err(|error| ours(error.to_string()))?;
    let sent = sender.contract.deliver(&cx.call(&workspace), signed).await;
    Ok(sent.map_err(not_sent))
}

fn no_sender(log: String) -> NotSent {
    NotSent {
        sentence: NO_SENDER.to_owned(),
        log,
        again: true,
    }
}

/// The operator may put the old key back, so it is tried again.
fn shut(error: VaultError) -> NotSent {
    NotSent {
        sentence: SHUT.to_owned(),
        log: format!("the secret of a webhook: {error}"),
        again: true,
    }
}

fn not_sent(error: CallError) -> NotSent {
    NotSent {
        again: error.kind == Failure::Retry,
        sentence: error.person.unwrap_or_else(|| NOT_REACHED.to_owned()),
        log: error.log,
    }
}

/// The event in JSON, with the article at the version it is about and at the address it has on the site today.
async fn body_of(
    cx: &ModuleContext,
    scope: &TenantScope,
    workspace: &Workspace,
    delivery: &delivery::Model,
) -> Result<String, JobError> {
    let projects = cx.service::<dyn Projects>(scope).await?;
    let id = ProjectId::from(delivery.project_id);
    let project = projects.find(&cx.call(workspace), id).await?;
    let project = project.map_err(|refused| JobError::Permanent(refused.message))?;
    let txn = cx.txn(scope).await?;
    let told = told(&txn, delivery).await?;
    let site = find_site(&txn, project.id).await?;
    let choices = find_settings(&txn, project.id).await?.choices;
    txn.rollback().await?;
    let told = told.ok_or_else(|| gone("article"))?;
    let nofollow = NofollowRule::new(
        choices.nofollow_external_links,
        &project.domain,
        &choices.followed_domains,
    );
    let html = match delivery.event {
        ArticleEvent::Published => {
            let draft = Draft::of_version(&told.version)?;
            let html = html_of(&draft, nofollow).await;
            html.map_err(|why| no_html(&why))?
        }
        ArticleEvent::Unpublished => String::new(),
    };
    let url = article_url(site.as_ref(), &told.version.slug);
    let event = EventView::of(delivery, &told, url, html)?;
    serde_json::to_string(&event).map_err(|error| JobError::Permanent(error.to_string()))
}

/// An article that holds too much stays so. Work that ended early may do better the next time.
fn no_html(why: &NoHtml) -> JobError {
    match why {
        NoHtml::TooLong(_) => JobError::Permanent(why.to_string()),
        NoHtml::Unfinished(_) => JobError::retry(why.to_string()),
    }
}

/// The article of a delivery at the version of its event.
async fn told(txn: &TenantTxn, delivery: &delivery::Model) -> Result<Option<Published>, DbErr> {
    let project = ProjectId::from(delivery.project_id);
    let Some(article) = find_article(txn, project, delivery.article_id).await? else {
        return Ok(None);
    };
    let version = version(txn, article.id, delivery.revision).await?;
    let headline = find_headline(txn, project, article.headline_id).await?;
    let both = version.zip(headline);
    Ok(both.map(|(version, headline)| Published {
        article,
        version,
        headline,
    }))
}

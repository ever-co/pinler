// SPDX-License-Identifier: Apache-2.0
//! The job that opens the addresses of a text: through the guarded client of the host, a few at once, and politely.
//!
//! It follows a redirect by itself, one request at a time, so that every request counts for the host it goes to and an
//! address that nobody should open is not opened at the end of a redirect either.

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, PoisonError, Weak};
use std::time::Duration;

use ever_pinler_core::async_trait;
use ever_pinler_core::name::JobKind;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_jobs::{Job, JobDecl, JobError, JobHandler, NewJob, RetrySchedule};
use ever_pinler_module_api::{ModuleContext, WorkspaceOutbound};
use ever_pinler_plugin_api::outbound::{
    CallOptions, HttpRequest, Method, Outbound as _, Reason, Redirects,
};
use futures_util::StreamExt as _;
use futures_util::stream;
use time::OffsetDateTime;
use tokio::sync::Semaphore;
use url::Url;
use uuid::Uuid;

use super::count::{Limits, count_a_try};
use super::kept::{answered, put_off, waiting};
use super::rules::LinkRules;
use crate::tables::link;
use crate::tables::link::{LinkState, WhyNot};

const TRY: JobKind = JobKind::from_static("try-links");
/// How many addresses one job opens at once, and how many of these jobs run on one server.
const AT_ONCE: usize = 5;
const JOBS_AT_ONCE: usize = 2;
/// How long a server has to answer.
const ANSWER_MS: u64 = 10_000;
const REDIRECTS: u8 = 5;
/// How long one job may run: long enough for all pages of a text at one slow site.
const LONGEST: Duration = Duration::from_secs(300);
/// A job that broke off goes on once more with what is left. It costs nothing.
const PAUSES: [Duration; 1] = [Duration::from_secs(5)];

pub(crate) fn declared() -> JobDecl<ModuleContext> {
    JobDecl::new(TRY, Try)
        .retry(RetrySchedule(Cow::Borrowed(&PAUSES)))
        .limit(LONGEST)
        .parallel(JOBS_AT_ONCE)
}

/// The job of a try.
pub(crate) fn of_try(try_id: Uuid) -> NewJob {
    NewJob::about(TRY, try_id)
}

/// What came of an address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Answer {
    pub(super) state: LinkState,
    pub(super) status: Option<u16>,
    pub(super) why_not: Option<WhyNot>,
    /// The site that could not be opened, when redirects led there.
    pub(super) led_to: Option<String>,
}

impl Answer {
    const fn of(state: LinkState, status: Option<u16>) -> Self {
        Self {
            state,
            status,
            why_not: None,
            led_to: None,
        }
    }

    fn not_reached(why_not: WhyNot, led_to: Option<String>) -> Self {
        Self {
            why_not: Some(why_not),
            led_to,
            ..Self::of(LinkState::NotReached, None)
        }
    }
}

/// What came of one request.
enum Asked {
    /// The status, and where a redirect leads.
    Status(u16, Option<String>),
    Nothing(WhyNot),
    /// A limit is reached. There is room again at that time.
    Later(OffsetDateTime),
}

struct Try;

#[async_trait]
impl JobHandler<ModuleContext> for Try {
    async fn run(&self, cx: &ModuleContext, job: &Job) -> Result<(), JobError> {
        let scope = job.scope()?;
        let try_id = job.record()?;
        let left = links_of(cx, &scope, try_id).await?;
        let now = cx.now();
        let due = left
            .into_iter()
            .filter(|link| link.later_at.is_none_or(|at| at <= now));
        let workspace = cx.workspaces().get(scope.workspace()).await?;
        let rules = LinkRules::built_in()?;
        let one = Requests {
            cx,
            scope: &scope,
            outbound: cx.outbound_for(&scope),
            rules,
            limits: Limits {
                rules,
                of_workspace: rules.of_a_workspace(workspace.map(|workspace| workspace.kind)),
            },
        };
        let tries = stream::iter(due).map(|link| one.try_one(link));
        let mut tries = std::pin::pin!(tries.buffer_unordered(AT_ONCE));
        while let Some(tried) = tries.next().await {
            tried?;
        }

        let left = links_of(cx, &scope, try_id).await?;
        let Some(next) = left.iter().filter_map(|link| link.later_at).min() else {
            return Ok(());
        };
        let wait = Duration::try_from(next - cx.now()).unwrap_or_default();
        let why = "as many links were tried in this hour as may be";
        Err(JobError::not_now(why, wait))
    }
}

/// The addresses of a try without an answer. No connection waits while they are opened.
async fn links_of(
    cx: &ModuleContext,
    scope: &TenantScope,
    try_id: Uuid,
) -> Result<Vec<link::Model>, JobError> {
    let txn = cx.txn(scope).await?;
    let links = waiting(&txn, try_id).await?;
    txn.rollback().await?;
    Ok(links)
}

struct Requests<'a> {
    cx: &'a ModuleContext,
    scope: &'a TenantScope,
    outbound: WorkspaceOutbound,
    rules: &'a LinkRules,
    limits: Limits<'a>,
}

impl Requests<'_> {
    /// Tries one address and keeps what came of it. Each try keeps its own answer: one that waited for a connection here
    /// while the others stand still would wait for those that hold it.
    async fn try_one(&self, link: link::Model) -> Result<(), JobError> {
        let came = self.follow(&link).await?;
        let txn = self.cx.txn(self.scope).await?;
        match came {
            Ok(answer) => answered(&txn, &link, answer, self.cx.now()).await?,
            Err(later) => put_off(&txn, &link, later).await?,
        }
        txn.commit().await?;
        Ok(())
    }

    /// Asks for the head of a page, and of every page it leads on to. `Err`: when there is room for the try again.
    async fn follow(&self, link: &link::Model) -> Result<Result<Answer, OffsetDateTime>, JobError> {
        let unfit = || Ok(Ok(Answer::not_reached(WhyNot::NotOfTheWeb, None)));
        let Ok(mut url) = Url::parse(&link.address) else {
            return unfit();
        };
        for redirects in 0..=REDIRECTS {
            let Some(host) = of_the_web(&url) else {
                return unfit();
            };
            if self.rules.may_be_used_up(&url) {
                return Ok(Ok(Answer::of(LinkState::NotOpened, None)));
            }
            let mut asked = self.ask(link.project_id, Method::Head, &url, host).await?;
            // Only these two say that the server does not know the question. Whatever else it says is its answer, and a
            // second request could do again what the first one did.
            if matches!(asked, Asked::Status(405 | 501, _)) {
                asked = self.ask(link.project_id, Method::Get, &url, host).await?;
            }
            let (status, leads_to) = match asked {
                Asked::Status(status, leads_to) => (status, leads_to),
                Asked::Nothing(why_not) => {
                    let led_to = (redirects > 0).then(|| host.to_owned());
                    return Ok(Ok(Answer::not_reached(why_not, led_to)));
                }
                Asked::Later(at) => return Ok(Err(at)),
            };
            let Some(leads_to) = leads_to else {
                return Ok(Ok(Answer::of(state_of(status), Some(status))));
            };
            let Ok(next) = url.join(&leads_to) else {
                return unfit();
            };
            url = next;
        }
        Ok(Ok(Answer::not_reached(WhyNot::InCircles, None)))
    }

    /// Sends one request, when the workspace, the project and the host have room for it.
    async fn ask(
        &self,
        project: Uuid,
        method: Method,
        url: &Url,
        host: &str,
    ) -> Result<Asked, JobError> {
        let places = places_at(host, self.rules.of_a_host_at_once);
        // Nobody closes it, so this waits until a place is free.
        let _place = places.acquire().await;
        let txn = self.cx.txn(self.scope).await?;
        let later = count_a_try(&txn, project, host, &self.limits, self.cx.now()).await?;
        if let Some(later) = later {
            txn.rollback().await?;
            return Ok(Asked::Later(later));
        }
        txn.commit().await?;
        let answer = self.outbound.open(request(method, url.clone())).await;
        Ok(match answer {
            Ok(answer) => {
                let leads_on = matches!(answer.status, 301 | 302 | 303 | 307 | 308);
                let leads_to = answer.header("location").filter(|_| leads_on);
                Asked::Status(answer.status, leads_to.map(str::to_owned))
            }
            Err(error) => Asked::Nothing(why_not(error.reason)),
        })
    }
}

/// The host of an address of the web. With a dot at its end it is the same host, so that dot goes.
fn of_the_web(url: &Url) -> Option<&str> {
    let is_of_the_web = matches!(url.scheme(), "http" | "https");
    let host = url.host_str().filter(|_| is_of_the_web)?;
    Some(host.strip_suffix('.').unwrap_or(host))
}

/// The places at a host. Every job of this server takes them from here, whoever asked for it.
fn places_at(host: &str, most: usize) -> Arc<Semaphore> {
    static PLACES: LazyLock<Mutex<HashMap<String, Weak<Semaphore>>>> =
        LazyLock::new(Mutex::default);
    let mut hosts = PLACES.lock().unwrap_or_else(PoisonError::into_inner);
    hosts.retain(|_, places| places.strong_count() > 0);
    if let Some(places) = hosts.get(host).and_then(Weak::upgrade) {
        return places;
    }
    let places = Arc::new(Semaphore::new(most));
    hosts.insert(host.to_owned(), Arc::downgrade(&places));
    places
}

fn request(method: Method, url: Url) -> HttpRequest {
    HttpRequest::new(method, url).options(CallOptions {
        timeout_ms: ANSWER_MS,
        redirects: Redirects::Return,
        web_ports_only: true,
        ..CallOptions::default()
    })
}

/// Many sites answer a program with "not allowed" or "too many" and show the page to a person, so those say nothing.
const fn state_of(status: u16) -> LinkState {
    match status {
        200..=399 => LinkState::Works,
        404 | 410 | 500..=599 => LinkState::Gone,
        _ => LinkState::Unclear,
    }
}

const fn why_not(reason: Reason) -> WhyNot {
    match reason {
        Reason::ConnectionTimedOut | Reason::TimedOut | Reason::ConnectionClosed => {
            WhyNot::NoAnswer
        }
        Reason::ConnectionRefused => WhyNot::Refused,
        Reason::NameNotFound => WhyNot::NoSuchName,
        Reason::CertificateExpired => WhyNot::CertificateExpired,
        Reason::CertificateForAnotherName
        | Reason::CertificateNotVerified
        | Reason::CertificateSelfSigned => WhyNot::CertificateUnfit,
        Reason::AddressNotPublic => WhyNot::NotPublic,
        Reason::PortNotAllowed | Reason::SchemeNotAllowed => WhyNot::NotOfTheWeb,
        Reason::TooManyRedirects => WhyNot::InCircles,
        Reason::NameNotResolved
        | Reason::NoPlace
        | Reason::HostNotGranted
        | Reason::TooLarge
        | Reason::RedirectRefused
        | Reason::RequestNotValid
        | Reason::Other => WhyNot::Other,
    }
}

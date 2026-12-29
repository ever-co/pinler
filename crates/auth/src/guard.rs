// SPDX-License-Identifier: Apache-2.0
//! Everything that is checked before a handler runs, in one place and one order.

use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::extract::{DefaultBodyLimit, MatchedPath, Request, State};
use axum::http::request::Parts;
use axum::http::{HeaderMap, HeaderValue, Method, header};
use axum::middleware::{Next, from_fn_with_state};
use axum::response::{IntoResponse, Response};
use ever_pinler_core::access::{AccessRule, CredentialNeed};
use ever_pinler_core::principal::{Caller, Principal};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_http::{
    ApiResult, AppAddress, ClientAddress, FailureLog, FromBrowser, KeyedRequest, ModuleSwitches,
    Operation, Operations, Origins, OtherOrigins, READ_SECONDS, RateClass, RateLimits, RunPass,
    body_too_large, module_off, no_operation, read_request_key, took_too_long,
    unclaimed_request_key,
};
use ever_pinler_identity_api::{MOST_BODY_BYTES, body_too_long, foreign_origin};
use http_body_util::Limited;

use crate::approval::path_values;
use crate::decide::Grants;
use crate::permits::Permits;
use crate::{CredentialProvider, is_at_a_page, refusal};

/// What a [`Guard`] works with.
pub struct GuardParts {
    /// Finds out who calls.
    pub provider: Arc<dyn CredentialProvider>,
    /// What scopes and permissions mean.
    pub grants: Grants,
    /// Which modules are on.
    pub switches: Arc<dyn ModuleSwitches>,
    /// How often somebody may call.
    pub limits: RateLimits,
    /// The other sites whose pages may call an operation that is open to them.
    pub origins: OtherOrigins,
    /// Whether this is the public demo.
    pub demo: bool,
    /// The longest body of an operation that does not say otherwise.
    pub body_bytes: usize,
}

/// Stands before every operation.
#[derive(Clone)]
pub struct Guard(Arc<Standing>);

/// The parts, and the rules that hold for every request, made of them once.
struct Standing {
    parts: GuardParts,
    permits: Permits,
}

#[derive(Clone)]
struct Watched {
    guard: Guard,
    operations: Arc<Operations>,
}

impl Guard {
    /// Of these parts.
    #[must_use]
    pub fn new(parts: GuardParts) -> Self {
        Self::for_app(parts, AppAddress::default())
    }

    /// Of these parts, in front of the web app at this address. A refusal that sends somebody to a page gives its full
    /// address then.
    #[must_use]
    pub fn for_app(parts: GuardParts, app: AppAddress) -> Self {
        let permits = Permits::for_app(parts.grants.clone(), parts.demo, app);
        Self(Arc::new(Standing { parts, permits }))
    }

    /// Counts a request of `caller` against the limit of `class`, as the guard does before an operation. For a door
    /// that stands before the operations, such as the one of the tool server.
    pub fn take(&self, class: RateClass, caller: &Principal, parts: &Parts) -> ApiResult<()> {
        let counted = counted_as(parts, Some(caller));
        self.0
            .parts
            .limits
            .take(class, Some(caller.kind()), &counted)
    }

    /// Counts a try at a credential from the network of `parts` against the limit of guessing, before anybody is known,
    /// in the same windows as the operations whose rate class is `Attempt`. For a door that tries a key itself.
    pub fn take_guess(&self, parts: &Parts) -> ApiResult<()> {
        let limits = &self.0.parts.limits;
        limits.take(RateClass::Attempt, None, &network(parts))
    }

    /// The rules of this guard, for those who ask whether a caller may call an operation before calling it.
    #[must_use]
    pub fn permits(&self) -> Permits {
        self.0.permits.clone()
    }

    /// Puts the guard before every route of a router. A route without an operation in the table is not answered, so one
    /// that was added past the declarations stays shut.
    pub fn around(&self, router: Router, operations: Operations) -> Router {
        let watched = Watched {
            guard: self.clone(),
            operations: Arc::new(operations),
        };
        router
            .layer(DefaultBodyLimit::disable())
            .layer(from_fn_with_state(watched, stand_before))
    }

    async fn admit(&self, operation: &Arc<Operation>, request: Request) -> ApiResult<Request> {
        let guard = &self.0.parts;
        let permits = &self.0.permits;
        let policy = &operation.policy;
        let rule = &policy.access;
        // What a run may use comes before every rule: the rules ask what its person may do, and a run may do less.
        if let Some(pass) = request.extensions().get::<RunPass>() {
            pass.admits(operation, request.uri().path())?;
        }
        let changes = !matches!(*request.method(), Method::GET | Method::HEAD);
        // A connection that is upgraded carries messages both ways, so its page is checked as for a change.
        let upgrades = request.headers().contains_key(header::UPGRADE);
        let of_sign_in = operation.is_of_sign_in();
        if let Some(browser) = request.extensions().get::<FromBrowser>() {
            if of_sign_in && changes && !browser.is_of_own_page() {
                return Err(foreign_origin().into());
            }
            browser.admit(operation, changes || upgrades)?;
        }
        permits.demo_refusal(rule)?;
        let (mut parts, mut body) = request.into_parts();
        parts.extensions.insert(operation.clone());
        let browser = parts.extensions.get::<FromBrowser>().copied();
        match browser {
            Some(browser) => browser.tidy(operation, &mut parts),
            // Another site can make a browser send its cookies here, so they count for nothing.
            None if !of_sign_in => drop(parts.headers.remove(header::COOKIE)),
            None => {}
        }
        if of_sign_in && browser.is_some() {
            let sent = to_bytes(body, MOST_BODY_BYTES).await;
            body = Body::from(sent.map_err(|_| body_too_long())?);
        }
        let guessing = policy.rate == RateClass::Attempt;
        if guessing {
            guard.limits.take(policy.rate, None, &network(&parts))?;
        }
        let caller = self.caller(&parts, rule).await?;
        if let (Some(browser), Some(caller)) = (browser, &caller) {
            browser.same_workspace(&parts.headers, caller)?;
        }
        permits.decide(rule, changes, caller.as_ref())?;
        if rule.page_of_a_person().is_some() {
            let values = path_values(&mut parts).await;
            let at_a_page = is_at_a_page(&parts.extensions);
            permits.yes_refusal(rule, caller.as_ref(), at_a_page, &values)?;
        }
        permits.owners_refusal(rule, changes, caller.as_ref())?;
        self.module_on(operation, caller.as_ref()).await?;
        if !guessing {
            let kind = caller.as_ref().map(Principal::kind);
            let counted = counted_as(&parts, caller.as_ref());
            guard.limits.take(policy.rate, kind, &counted)?;
        }
        let longest = policy.max_body_bytes.unwrap_or(guard.body_bytes);
        if declared_length(&parts.headers).is_some_and(|length| length > longest) {
            return Err(body_too_large());
        }
        operation.check_query(parts.uri.query())?;
        if let Some(caller) = caller {
            parts.extensions.insert(caller);
        }
        parts.extensions.insert(permits.clone());
        let body = Body::new(Limited::new(body, longest));
        let body = read_request_key(policy.request_key, &operation.id, &mut parts, body).await?;
        Ok(Request::from_parts(parts, body))
    }

    async fn caller(&self, parts: &Parts, rule: &AccessRule) -> ApiResult<Option<Principal>> {
        if let Some(pass) = parts.extensions.get::<RunPass>() {
            return Ok(Some(self.0.parts.provider.resolve_run(pass).await?));
        }
        if rule.credential == CredentialNeed::None {
            return Ok(None);
        }
        let caller = self.0.parts.provider.resolve(parts, &rule.credential).await;
        if parts.extensions.get::<FromBrowser>().is_none() {
            return Ok(caller?);
        }
        match (caller, &rule.credential) {
            (Err(problem), CredentialNeed::Optional) if problem.status == 401 => Ok(None),
            (Ok(None), CredentialNeed::Required) => Err(refusal::reconnect().into()),
            (caller, _) => Ok(caller?),
        }
    }

    async fn module_on(&self, operation: &Operation, caller: Option<&Principal>) -> ApiResult<()> {
        let Some(module) = &operation.module else {
            return Ok(());
        };
        let scope = caller.map(TenantScope::of);
        if self.0.parts.switches.is_on(module, scope.as_ref()).await? {
            return Ok(());
        }
        Err(module_off(module))
    }
}

impl std::fmt::Debug for Guard {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Guard")
    }
}

async fn stand_before(
    State(watched): State<Watched>,
    path: Option<MatchedPath>,
    request: Request,
    next: Next,
) -> Response {
    let Some(path) = path else {
        return next.run(request).await;
    };
    let guard = &watched.guard;
    let origins = &guard.0.parts.origins;
    let through_the_app = request.extensions().get::<FromBrowser>().is_some();
    let Some(operation) = watched.operations.find(request.method(), path.as_str()) else {
        let here = watched.operations.at(path.as_str());
        let open = here.iter().any(|one| one.policy.origins == Origins::Any);
        if open && !through_the_app && request.method() == Method::OPTIONS {
            return origins.preflight(request.headers());
        }
        return no_operation(request).await.into_response();
    };
    let asked = request.headers().clone();
    let mut response = match guard.admit(operation, request).await {
        Ok(request) => answered(request, next, seconds_of(operation)).await,
        Err(error) => refused(operation, error.into_response()),
    };
    response.extensions_mut().insert(operation.clone());
    if operation.policy.origins == Origins::Any && !through_the_app {
        return origins.mark(&asked, response);
    }
    response
}

/// A link opens one record for whoever holds it, so nobody keeps a copy of what it answers, a refusal included.
fn refused(operation: &Operation, mut response: Response) -> Response {
    if let CredentialNeed::PublicLink(_) = operation.policy.access.credential {
        let never_kept = HeaderValue::from_static("private, no-store");
        response
            .headers_mut()
            .insert(header::CACHE_CONTROL, never_kept);
    }
    response
}

/// How many seconds an operation has. None: it changes something and says nothing itself.
fn seconds_of(operation: &Operation) -> Option<u32> {
    let reads = matches!(operation.method, Method::GET | Method::HEAD);
    let usual = reads.then_some(READ_SECONDS);
    operation.policy.max_seconds.or(usual)
}

/// Runs the handler for as long as it may take, and writes down when it left the request key it declares unused: a
/// repeated request would write twice.
async fn answered(request: Request, next: Next, seconds: Option<u32>) -> Response {
    let (parts, body) = request.into_parts();
    let keyed = KeyedRequest::of(&parts);
    let answer = next.run(Request::from_parts(parts, body));
    let mut response = match seconds.map(u64::from) {
        None => answer.await,
        Some(seconds) => tokio::time::timeout(Duration::from_secs(seconds), answer)
            .await
            .unwrap_or_else(|_| took_too_long(seconds).into_response()),
    };
    if response.status().is_success()
        && let Some(complaint) = unclaimed_request_key(keyed.as_ref())
    {
        response.extensions_mut().insert(FailureLog(complaint));
    }
    response
}

/// Whose calls are counted together. Behind a link, in the demo and where nobody is signed in, it is the network.
fn counted_as(parts: &Parts, caller: Option<&Principal>) -> String {
    let Some(principal) = caller else {
        return network(parts);
    };
    match &principal.caller {
        Caller::Account(person) | Caller::Visitor { person, .. } => person.id.to_string(),
        Caller::IntegrationKey { id, .. } => id.to_string(),
        Caller::PublicLink { .. } => network(parts),
        // Everybody who looks around in the demo has the same key, and none of them uses up the calls of the others.
        Caller::DemoRole { .. } => format!("demo:{}", network(parts)),
        // Apart from the person, so that a busy run never keeps them out of their own pages. All their runs share it.
        Caller::Assistant { works_for, .. } => {
            let person = works_for.person().map(|person| person.id.to_string());
            let whose = person.unwrap_or_else(|| principal.workspace.id.to_string());
            format!("assistant:{whose}")
        }
        Caller::LocalOwner | Caller::OperatorKey => principal.workspace.id.to_string(),
    }
}

fn network(parts: &Parts) -> String {
    let address = parts.extensions.get::<ClientAddress>();
    address.map_or_else(|| "unknown".to_owned(), |address| address.network())
}

fn declared_length(headers: &HeaderMap) -> Option<usize> {
    headers
        .get(header::CONTENT_LENGTH)?
        .to_str()
        .ok()?
        .parse()
        .ok()
}

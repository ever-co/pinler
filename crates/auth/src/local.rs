// SPDX-License-Identifier: Apache-2.0
//! The one owner of an installation that runs for a single person. There is no account and no password: whoever
//! can read its data folder gets an address from the command `open`, and the browser that opens it is the owner's.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use axum::http::request::Parts;
use axum::http::{HeaderMap, HeaderValue};
use ever_pinler_core::access::CredentialNeed;
use ever_pinler_core::async_trait;
use ever_pinler_core::clock::Clock;
use ever_pinler_core::principal::{Caller, Principal, WorksFor, Workspace};
use ever_pinler_core::problem::Problem;
use ever_pinler_core::secret::Secret;
use ever_pinler_http::{ApiError, ApiResult, FromBrowser, RunFor, RunPass, cookie, random_text};
use sha2::{Digest as _, Sha256};
use time::{Duration, OffsetDateTime};

use crate::CredentialProvider;
use crate::credential::sent_by_header;
use crate::refusal::{no_credential, reconnect};

/// The cookie of a session. The old server gave it this name too, and signing out clears it.
const COOKIE: &str = "pinler_session";
const SESSION: Duration = Duration::days(30);

/// Lets one person in, through addresses that work once. Both the addresses and the sessions end with the program.
pub struct LocalOwner {
    workspace: Workspace,
    clock: Arc<dyn Clock>,
    open: Mutex<Open>,
}

/// What lets somebody in and until when. Only a digest is kept, so nothing here can be used by whoever reads it.
#[derive(Default)]
struct Open {
    launches: Ends,
    sessions: Ends,
}

#[derive(Default)]
struct Ends(HashMap<[u8; 32], OffsetDateTime>);

impl Ends {
    fn add(&mut self, secret: &str, now: OffsetDateTime, lifetime: Duration) {
        self.0.retain(|_, end| *end > now);
        self.0.insert(digest(secret), now + lifetime);
    }

    fn holds(&self, secret: &str, now: OffsetDateTime) -> bool {
        self.0.get(&digest(secret)).is_some_and(|end| *end > now)
    }

    fn take(&mut self, secret: &str, now: OffsetDateTime) -> bool {
        self.0.remove(&digest(secret)).is_some_and(|end| end > now)
    }
}

fn digest(secret: &str) -> [u8; 32] {
    Sha256::digest(secret).into()
}

impl LocalOwner {
    /// The owner of this workspace.
    #[must_use]
    pub fn new(workspace: Workspace, clock: Arc<dyn Clock>) -> Self {
        Self {
            workspace,
            clock,
            open: Mutex::default(),
        }
    }

    /// A text that lets one browser in, once and only for so long.
    pub fn launch(&self, lifetime: Duration) -> ApiResult<Secret> {
        let launch = random_text::<32>()?;
        let now = self.clock.now();
        self.with(|open| open.launches.add(&launch, now, lifetime));
        Ok(Secret::new(launch))
    }

    /// Takes such a text and gives the cookie of a new session. None when it was used, is too old, or was never given
    /// out.
    pub fn let_in(&self, launch: &str) -> ApiResult<Option<HeaderValue>> {
        let now = self.clock.now();
        if !self.with(|open| open.launches.take(launch, now)) {
            return Ok(None);
        }
        let session = random_text::<32>()?;
        self.with(|open| open.sessions.add(&session, now, SESSION));
        // Not `Secure`: the address is one of this computer, without encryption.
        let seconds = SESSION.whole_seconds();
        let cookie =
            format!("{COOKIE}={session}; Path=/; HttpOnly; SameSite=Lax; Max-Age={seconds}");
        HeaderValue::try_from(cookie)
            .map(Some)
            .map_err(ApiError::internal)
    }

    /// Ends the session of a browser.
    pub fn let_out(&self, headers: &HeaderMap) {
        let now = self.clock.now();
        if let Some(session) = cookie(headers, COOKIE) {
            self.with(|open| open.sessions.take(session, now));
        }
    }

    fn with<T>(&self, act: impl FnOnce(&mut Open) -> T) -> T {
        act(&mut self.open.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

impl std::fmt::Debug for LocalOwner {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "LocalOwner({})", self.workspace.name)
    }
}

#[async_trait]
impl CredentialProvider for LocalOwner {
    async fn resolve(
        &self,
        parts: &Parts,
        need: &CredentialNeed,
    ) -> Result<Option<Principal>, Problem> {
        if parts.extensions.get::<FromBrowser>().is_none() {
            let sent = sent_by_header(&parts.headers, need);
            return sent.map_or(Ok(None), |_| Err(no_credential()));
        }
        let Some(session) = cookie(&parts.headers, COOKIE) else {
            return Ok(None);
        };
        let now = self.clock.now();
        // Sessions end with the program, so after a restart the app asks its person to open it again.
        if !self.with(|open| open.sessions.holds(session, now)) {
            return Err(reconnect());
        }
        Ok(Some(Principal {
            workspace: self.workspace.clone(),
            caller: Caller::LocalOwner,
        }))
    }

    async fn resolve_run(&self, pass: &RunPass) -> Result<Principal, Problem> {
        let is_here = pass.workspace() == self.workspace.id;
        if pass.works_for() != RunFor::LocalOwner || !is_here {
            return Err(no_credential());
        }
        Ok(pass.caller(self.workspace.clone(), WorksFor::LocalOwner))
    }
}

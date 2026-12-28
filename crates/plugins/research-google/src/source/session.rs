// SPDX-License-Identifier: Apache-2.0
//! The sign-in of an account while days are read. The access token is asked for once and held in memory, because an
//! import reads many pages one after the other.

use std::sync::{Mutex, MutexGuard, PoisonError};

use ever_pinler_core::contract::CallError;
use ever_pinler_core::secret::Secret;
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::outbound::{HttpRequest, Outbound};
use ever_pinler_site_source_api::Day;
use ever_pinler_supplier_evidence::limits;
use time::{Duration, OffsetDateTime};

use crate::Google;
use crate::account::{SignIn, sign_in};
use crate::token::access_token;
use crate::wire::{Asked, Failed, Refused, Row, Why, ask_within};

/// What a failure calls the part of Google that has the figures.
const SOURCE: &str = "Google reporting";
/// How long a token is used. Google gives it for an hour.
const TOKEN_LASTS: Duration = Duration::minutes(50);

/// Why Google gave nothing.
#[derive(Debug, Clone)]
pub(crate) enum NoAnswer {
    /// The account has no sign-in.
    NotConnected,
    /// The sign-in is no longer good.
    SignInRefused,
    /// No token came, for a reason that is not the sign-in.
    NotRenewed(Failed),
    /// The request itself failed.
    Failed(Failed),
}

struct Held {
    token: Secret,
    until: OffsetDateTime,
}

/// One supplier with the sign-in of one account.
pub(crate) struct Session {
    pub(crate) google: Google,
    host: HostHandle,
    held: Mutex<Option<Held>>,
}

const fn is_refused_sign_in(failed: &Failed) -> bool {
    matches!(
        failed,
        Failed::Refused(Refused {
            why: Why::SignIn,
            ..
        })
    )
}

impl Session {
    pub(crate) const fn new(google: Google, host: HostHandle) -> Self {
        Self {
            google,
            host,
            held: Mutex::new(None),
        }
    }

    pub(crate) fn is_connected(&self) -> bool {
        sign_in(&self.host).is_some()
    }

    pub(crate) fn today(&self) -> Day {
        Day(self.host.now().date())
    }

    fn held(&self) -> MutexGuard<'_, Option<Held>> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn http(&self) -> Result<&dyn Outbound, CallError> {
        self.host.http().map(AsRef::as_ref)
    }

    /// The token for the next request.
    async fn token(&self) -> Result<Secret, NoAnswer> {
        let sign_in = sign_in(&self.host).ok_or(NoAnswer::NotConnected)?;
        if let SignIn::Token(token) = sign_in {
            return Ok(token);
        }
        let now = self.host.now();
        let held = self.held().as_ref().and_then(|held| {
            let is_good = now < held.until;
            is_good.then(|| held.token.clone())
        });
        if let Some(token) = held {
            return Ok(token);
        }
        let http = self
            .http()
            .map_err(|error| NoAnswer::NotRenewed(Failed::Unreadable(error)))?;
        let token = access_token(http, &sign_in).await.map_err(|failed| {
            if is_refused_sign_in(&failed) {
                NoAnswer::SignInRefused
            } else {
                NoAnswer::NotRenewed(failed)
            }
        })?;
        *self.held() = Some(Held {
            token: token.clone(),
            until: now + TOKEN_LASTS,
        });
        Ok(token)
    }

    /// Sends a request with the token and reads the object Google answers, within `timeout_ms`.
    pub(crate) async fn ask(&self, request: HttpRequest, timeout_ms: u64) -> Result<Row, NoAnswer> {
        let token = self.token().await?;
        let bearer = format!("Bearer {}", token.reveal());
        let request = request.header("authorization", bearer);
        let http = self
            .http()
            .map_err(|error| NoAnswer::Failed(Failed::Unreadable(error)))?;
        let options = limits(timeout_ms);
        let answer = ask_within(http, SOURCE, Asked::Figures, request, options).await;
        answer.map_err(|failed| {
            if is_refused_sign_in(&failed) {
                *self.held() = None;
                return NoAnswer::SignInRefused;
            }
            NoAnswer::Failed(failed)
        })
    }
}

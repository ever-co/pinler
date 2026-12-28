// SPDX-License-Identifier: Apache-2.0
//! One site, and one request to it.

use std::time::Duration;

use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::outbound::{
    AllowedHost, Bytes, CallOptions, HttpAnswer, HttpRequest, OutboundError, Reason, Redirects,
};
use ever_pinler_publish_target_api::{
    Cms, PRIVATE_HOSTS, REQUEST_SECONDS, SITE_FIELD, Step, site_address,
};
use serde::Serialize;
use serde_json::Value;
use time::OffsetDateTime;
use url::Url;

use crate::{AGENT, ANSWER_BYTES};

/// What `site_address` says of a text that is no address.
const NO_ADDRESS: &str = "Enter the full address of the site, starting with https://.";

/// The site of an account.
#[derive(Debug, Clone)]
pub struct Site {
    host: HostHandle,
    cms: Cms<'static>,
    base: Url,
    private_hosts: bool,
}

/// What a site answered.
pub struct SiteAnswer {
    /// The status.
    pub status: u16,
    /// The headers, names in lower case.
    pub headers: Vec<(String, String)>,
    /// The body, or `null` when it is no JSON.
    pub body: Value,
}

impl SiteAnswer {
    /// A header that holds a count, such as how many posts fit a question. Nothing when it is missing or no number.
    #[must_use]
    pub fn count(&self, name: &str) -> Option<u64> {
        let mut headers = self.headers.iter();
        let (_, value) = headers.find(|(header, _)| header == name)?;
        value.trim().parse().ok()
    }
}

/// The status alone. A site can say the sign-in back in a header or in the body.
impl std::fmt::Debug for SiteAnswer {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "SiteAnswer({})", self.status)
    }
}

impl Site {
    /// The site in the account of this host. Without an address there, `sign_in` says what to enter.
    pub fn new(host: &HostHandle, cms: Cms<'static>, sign_in: &str) -> Answer<Self> {
        let entered = host.secret(SITE_FIELD);
        let entered = entered.map_err(|_| cms.sign_in_incomplete(sign_in))?;
        let private_hosts = host.env().get(PRIVATE_HOSTS) == Some("true");
        let kept = site_address(entered.reveal(), private_hosts);
        let kept = kept.map_err(|sentence| cms.bad_address(sentence))?;
        let base = Url::parse(&format!("{kept}/"));
        let base = base.map_err(|_| cms.bad_address(NO_ADDRESS))?;
        Ok(Self {
            host: host.clone(),
            cms,
            base,
            private_hosts,
        })
    }

    /// The address of a route. A site installed in a folder keeps it in every route.
    pub fn route(&self, path: &str) -> Answer<Url> {
        let address = self.base.join(path);
        address.map_err(|_| {
            self.cms
                .not_reached(&self.origin(), "a route cannot be written")
        })
    }

    /// The address as it is kept, for a sentence.
    #[must_use]
    pub fn address(&self) -> &str {
        self.base.as_str().trim_end_matches('/')
    }

    fn origin(&self) -> String {
        self.base.origin().ascii_serialization()
    }

    /// Sends a request to the site and reads its answer.
    pub async fn ask(
        &self,
        deadline: OffsetDateTime,
        step: &Step,
        request: HttpRequest,
    ) -> Answer<SiteAnswer> {
        let answer = self.fetch(deadline, ANSWER_BYTES, request).await?;
        let answer = answer.map_err(|error| self.unanswered(step, error))?;
        Ok(SiteAnswer {
            status: answer.status,
            headers: answer.headers,
            body: serde_json::from_slice(&answer.body.0).unwrap_or(Value::Null),
        })
    }

    /// Sends a request that leads anywhere, such as to a picture, with the limits of a request to the site. The caller
    /// words a missing answer. Nothing is sent after the deadline.
    pub async fn fetch(
        &self,
        deadline: OffsetDateTime,
        max_bytes: u64,
        mut request: HttpRequest,
    ) -> Answer<Result<HttpAnswer, OutboundError>> {
        let left = Duration::try_from(deadline - self.host.now()).unwrap_or_default();
        if left.is_zero() {
            return Err(self.cms.too_late(&self.origin()));
        }
        let limit = Duration::from_secs(REQUEST_SECONDS).min(left);
        request.options = CallOptions {
            timeout_ms: u64::try_from(limit.as_millis()).unwrap_or(u64::MAX),
            max_bytes,
            redirects: Redirects::Return,
            allowed_hosts: self.opened_by_operator(&request.url),
            ..CallOptions::default()
        };
        let has_agent = request.headers.iter().any(|(name, _)| name == "user-agent");
        if !has_agent {
            request = request.header("user-agent", AGENT);
        }
        let http = self.host.http()?;
        Ok(async { http.open(request).await?.collect().await }.await)
    }

    /// The host of a request as one the operator opened, when the operator opened the network of the installation.
    fn opened_by_operator(&self, address: &Url) -> Option<Vec<AllowedHost>> {
        if !self.private_hosts {
            return None;
        }
        let name = address.host_str()?.to_ascii_lowercase();
        Some(vec![AllowedHost {
            name,
            below: false,
            by_operator: true,
        }])
    }

    /// Why no answer came. The log names the host and never the sign-in.
    fn unanswered(&self, step: &Step, error: OutboundError) -> CallError {
        let origin = self.origin();
        match error.reason {
            Reason::AddressNotPublic => self.cms.not_public(error.log),
            Reason::HostNotGranted => {
                let sentence = self.cms.not_reached(&origin, "").person;
                CallError::from(error).person(sentence.unwrap_or_default())
            }
            Reason::ConnectionClosed | Reason::TimedOut | Reason::TooLarge | Reason::Other => {
                self.cms.answer_lost(&origin, step, error.log)
            }
            _ => self.cms.not_reached(&origin, error.log),
        }
    }
}

/// A body in JSON with its members in the order of the type. Texts and numbers always become JSON.
#[must_use]
pub fn json(value: &impl Serialize) -> Bytes {
    Bytes(serde_json::to_vec(value).unwrap_or_default())
}

// SPDX-License-Identifier: Apache-2.0
//! Signed webhooks over HTTP, through the guarded client of the host.
//!
//! Each event is one `POST` with the headers of [`signature`], signed by the caller. A site has ten seconds to answer,
//! and an answer that
//! leads elsewhere is given back as it is. The client of the host refuses a private address; an operator who delivers
//! to sites on the installation's own network sets `PINLER_CONTENT_WEBHOOK_PRIVATE_HOSTS=true`, as before, and the host
//! then opens it, because the manifest names that variable.

use std::sync::Arc;
use std::time::Duration;

use ever_pinler_core::async_trait;
use ever_pinler_core::capability::{Capability, HostRule};
use ever_pinler_core::contract::{Answer, Call, CallError};
use ever_pinler_core::env::EnvVar;
use ever_pinler_core::name::PluginId;
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::outbound::{
    Bytes, CallOptions, HttpRequest, LeadsTo, Method, OutboundError, Reason, Redirects,
};
use ever_pinler_plugin_api::plugin::{Plugin, Registrar};
use ever_pinler_webhook_delivery_api::failure::{self, ANSWER_SECONDS, codes};
use ever_pinler_webhook_delivery_api::{
    Answered, Delivery, Look, Looked, WebhookDelivery, signature,
};

/// `true` opens private addresses to webhooks.
pub const PRIVATE_HOSTS: &str = "PINLER_CONTENT_WEBHOOK_PRIVATE_HOSTS";

/// The plugin.
#[derive(Debug, Clone, Copy, Default)]
pub struct WebhooksHttp;

#[async_trait]
impl Plugin for WebhooksHttp {
    fn manifest(&self) -> Manifest {
        Manifest::plugin(
            PluginId::from_static("ever.webhooks.http"),
            "Signed webhooks",
            "Sends events to the sites of customers over HTTP, signed the standard way and the way of the first release.",
            Version::new(0, 1, 0),
        )
        .provides::<dyn WebhookDelivery>()
        .env(EnvVar::optional(
            PRIVATE_HOSTS,
            "true lets webhooks reach sites on the installation's own network, over plain HTTP too.",
        ))
        .capability(Capability::Http(vec![
            HostRule::ProjectSite,
            HostRule::PrivateSiteWhen(PRIVATE_HOSTS.to_owned()),
        ]))
    }

    fn register(&self, registrar: &mut Registrar) {
        registrar.provide::<dyn WebhookDelivery>(|host| Ok(Arc::new(HttpDelivery { host })));
    }
}

struct HttpDelivery {
    host: HostHandle,
}

/// Ten seconds, or less when the caller stops waiting earlier.
fn options(left: Duration) -> CallOptions {
    let limit = Duration::from_secs(ANSWER_SECONDS).min(left);
    CallOptions {
        timeout_ms: u64::try_from(limit.as_millis()).unwrap_or(u64::MAX),
        redirects: Redirects::Return,
        ..CallOptions::default()
    }
}

impl HttpDelivery {
    /// How long the caller still waits.
    fn left(&self, call: &Call) -> Answer<Duration> {
        let left = Duration::try_from(call.deadline - self.host.now()).unwrap_or_default();
        if left.is_zero() {
            let log = "the caller stopped waiting before anything was sent";
            return Err(CallError::retry(codes::DEADLINE_PASSED, log));
        }
        Ok(left)
    }
}

#[async_trait]
impl WebhookDelivery for HttpDelivery {
    async fn deliver(&self, call: &Call, delivery: Delivery) -> Answer<Answered> {
        delivery.check()?;
        let left = self.left(call)?;
        let http = self.host.http()?;
        let mut request = HttpRequest::new(Method::Post, delivery.url.clone());
        request.headers = signature::headers(&delivery);
        request.options = options(left);
        request.body = Bytes(delivery.body.into_bytes());
        let answer = http.open(request).await.map_err(|error| failed(&error))?;
        Ok(Answered {
            status: answer.status,
        })
    }

    async fn look(&self, call: &Call, look: Look) -> Answer<Looked> {
        let options = options(self.left(call)?);
        let looked = self.host.http()?.look_up(&look.url, &options).await;
        let leads_to = looked.map_err(|error| failed(&error))?;
        Ok(Looked {
            inside: leads_to == LeadsTo::OwnNetwork,
        })
    }
}

/// No answer, in the words of the first release. The log names the host and never the secret.
fn failed(error: &OutboundError) -> CallError {
    let log = error.log.clone();
    match error.reason {
        Reason::TimedOut | Reason::ConnectionTimedOut => {
            CallError::retry(codes::NO_ANSWER, log).person(failure::no_answer())
        }
        Reason::AddressNotPublic => {
            CallError::retry(codes::NOT_PUBLIC, log).person(failure::NOT_PUBLIC)
        }
        Reason::HostNotGranted => CallError::from(error.clone()),
        Reason::RequestNotValid => CallError::permanent(codes::BAD_DELIVERY, log),
        Reason::SchemeNotAllowed | Reason::PortNotAllowed => {
            CallError::permanent(codes::NOT_REACHED, log).person(failure::NOT_REACHED)
        }
        _ => CallError::retry(codes::NOT_REACHED, log).person(failure::NOT_REACHED),
    }
}

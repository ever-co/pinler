// SPDX-License-Identifier: Apache-2.0
//! The site of a customer on 127.0.0.1 that takes signed webhooks, and the check such a site makes: written here from
//! what the guide tells customers, not with the code that signs.

use std::sync::{Arc, Mutex, PoisonError};

use axum::Router;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::routing::post;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use hmac::{Hmac, KeyInit as _, Mac as _};
use sha2::Sha256;
use tokio::net::TcpListener;

use crate::until;

/// One webhook as it arrived.
#[derive(Debug, Clone)]
pub(crate) struct Delivered {
    headers: HeaderMap,
    pub(crate) body: String,
}

type Taken = Arc<Mutex<Vec<Delivered>>>;

/// The site. It stops with the test.
pub(crate) struct Site {
    port: u16,
    taken: Taken,
}

impl Site {
    pub(crate) async fn open() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port");
        let port = listener.local_addr().expect("an address").port();
        let taken = Taken::default();
        let routes = Router::new()
            .route("/alerts", post(take))
            .with_state(taken.clone());
        tokio::spawn(async move { axum::serve(listener, routes).await });
        Self { port, taken }
    }

    /// What an operator writes into the settings.
    pub(crate) fn address(&self) -> String {
        format!("http://127.0.0.1:{}/alerts", self.port)
    }

    pub(crate) fn delivered(&self) -> Vec<Delivered> {
        let taken = self.taken.lock();
        taken.unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// The first webhook, once it is there.
    pub(crate) async fn first(&self) -> Delivered {
        until("a webhook arrives", async || !self.delivered().is_empty()).await;
        self.delivered().remove(0)
    }
}

async fn take(State(taken): State<Taken>, headers: HeaderMap, body: String) -> StatusCode {
    let mut taken = taken.lock().unwrap_or_else(PoisonError::into_inner);
    taken.push(Delivered { headers, body });
    StatusCode::NO_CONTENT
}

impl Delivered {
    pub(crate) fn header(&self, name: &str) -> &str {
        let value = self.headers.get(name);
        value.and_then(|value| value.to_str().ok()).expect(name)
    }

    /// Whether the signature is one this secret makes of these very bytes.
    pub(crate) fn is_signed_with(&self, secret: &str) -> bool {
        let key = secret.strip_prefix("whsec_").expect("a secret");
        let key = STANDARD.decode(key).expect("the key of the secret");
        let sent = self.header("webhook-signature");
        let sent = sent.strip_prefix("v1,").expect("the first version");
        let sent = STANDARD.decode(sent).expect("a signature");
        let mut signing = Hmac::<Sha256>::new_from_slice(&key).expect("a key");
        let (id, time) = (self.header("webhook-id"), self.header("webhook-timestamp"));
        signing.update(format!("{id}.{time}.{}", self.body).as_bytes());
        signing.verify_slice(&sent).is_ok()
    }
}

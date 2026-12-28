// SPDX-License-Identifier: Apache-2.0
//! The access token of a run. It is asked for once per run and kept nowhere.

use ever_pinler_core::contract::CallError;
use ever_pinler_core::secret::Secret;
use ever_pinler_plugin_api::outbound::{Bytes, HttpRequest, Method, Outbound};
use ever_pinler_supplier_evidence::values::text;
use url::form_urlencoded::Serializer;

use crate::TOKEN_HOST;
use crate::account::SignIn;
use crate::wire::{Asked, Failed, address, ask};

/// What a failure calls the part of Google that gives tokens.
pub(crate) const SOURCE: &str = "Google authorization";
const NO_TOKEN: &str = "Google did not return an access token.";

/// A token for figures.
pub(crate) async fn access_token(http: &dyn Outbound, sign_in: &SignIn) -> Result<Secret, Failed> {
    let (client, secret, refresh) = match sign_in {
        SignIn::Token(token) => return Ok(token.clone()),
        SignIn::Lasting {
            client,
            secret,
            refresh,
        } => (client, secret, refresh),
    };
    let form = Serializer::new(String::new())
        .append_pair("grant_type", "refresh_token")
        .append_pair("refresh_token", refresh.reveal())
        .append_pair("client_id", client)
        .append_pair("client_secret", secret.reveal())
        .finish();
    let mut request = HttpRequest::new(
        Method::Post,
        address(&format!("https://{TOKEN_HOST}/token")).map_err(Failed::Unreadable)?,
    )
    .header("content-type", "application/x-www-form-urlencoded");
    request.body = Bytes(form.into_bytes());
    let granted = ask(http, SOURCE, Asked::Token, request).await?;
    let token = text(granted.get("access_token"));
    if token.is_empty() {
        let missing = CallError::permanent("unreadable_answer", NO_TOKEN);
        return Err(Failed::Unreadable(missing));
    }
    Ok(Secret::new(token))
}

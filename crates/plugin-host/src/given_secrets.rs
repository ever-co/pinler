// SPDX-License-Identifier: Apache-2.0
//! Finds the secrets a plugin was given in what it sends.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use ever_pinler_core::secret::Secret;
use ever_pinler_plugin_api::outbound::HttpRequest;
use percent_encoding::percent_decode;
use url::form_urlencoded::byte_serialize;

/// A shorter value turns up in ordinary addresses and pages by chance.
const SHORTEST: usize = 8;

/// The secrets of one plugin.
pub(crate) struct GivenSecrets(Vec<Secret>);

impl GivenSecrets {
    pub(crate) fn new(secrets: impl IntoIterator<Item = Secret>) -> Self {
        let secrets = secrets.into_iter();
        Self(
            secrets
                .filter(|secret| secret.reveal().len() >= SHORTEST)
                .collect(),
        )
    }

    /// Whether the address, a header or the body holds one of them, as it is or in a form in which requests carry values.
    pub(crate) fn are_in_request(&self, request: &HttpRequest) -> bool {
        let headers = request.headers.iter();
        let mut places = headers.flat_map(|(name, value)| {
            let login = login_in(value).unwrap_or_default();
            [name.clone().into_bytes(), value.clone().into_bytes(), login]
        });
        self.are_in(request.url.as_str().as_bytes())
            || self.are_in(&request.body.0)
            || places.any(|place| self.are_in(&place))
    }

    /// The same for one piece of what is sent. Capital letters count as small ones, because the name of a host has none.
    pub(crate) fn are_in(&self, sent: &[u8]) -> bool {
        let decoded: Vec<u8> = percent_decode(sent).collect();
        let sent = [sent.to_ascii_lowercase(), decoded.to_ascii_lowercase()];
        let mut forms = self.0.iter().flat_map(forms);
        forms.any(|form| sent.iter().any(|sent| holds(sent, &form)))
    }
}

/// The secret as it is, inside a text in JSON, and in a form of a web page.
fn forms(secret: &Secret) -> [Vec<u8>; 3] {
    let plain = secret.reveal();
    let json = serde_json::Value::from(plain).to_string();
    let in_form: String = byte_serialize(plain.as_bytes()).collect();
    [plain, json.trim_matches('"'), &in_form].map(|form| form.to_ascii_lowercase().into_bytes())
}

/// The name and the password of a header for basic authentication.
fn login_in(value: &str) -> Option<Vec<u8>> {
    let (scheme, login) = value.split_once(' ')?;
    if !scheme.eq_ignore_ascii_case("basic") {
        return None;
    }
    STANDARD.decode(login.trim()).ok()
}

fn holds(sent: &[u8], form: &[u8]) -> bool {
    sent.windows(form.len()).any(|part| part == form)
}

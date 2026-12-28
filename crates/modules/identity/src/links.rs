// SPDX-License-Identifier: Apache-2.0
//! The addresses that mails carry and links lead to.

use ever_pinler_http::ApiResult;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use serde_json::Value;
use url::Url;

use crate::refusals::foreign_destination;
use crate::surface::is_here;

/// What a browser leaves as it is in a part of an address, as `encodeURIComponent` does.
const COMPONENT: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'!')
    .remove(b'~')
    .remove(b'*')
    .remove(b'\'')
    .remove(b'(')
    .remove(b')');

/// An address below `/api/auth` of the app, with these values in its query, in this order.
pub(crate) fn auth_address(public: &Url, path: &str, pairs: &[(&str, &str)]) -> String {
    let origin = public.origin().ascii_serialization();
    let written = pairs.iter().map(|(name, value)| {
        let value = utf8_percent_encode(value, COMPONENT);
        format!("{name}={value}")
    });
    let query: Vec<String> = written.collect();
    format!("{origin}/api/auth{path}?{}", query.join("&"))
}

/// The return address with the code of what went wrong.
pub(crate) fn error_at(return_to: &str, code: &str) -> String {
    let joint = if return_to.contains('?') { '&' } else { '?' };
    format!("{return_to}{joint}error={code}")
}

/// The return address of a link, on this installation, as an absolute one. One that leads elsewhere is refused.
pub(crate) fn here_or_refused(public: &Url, return_to: &str) -> ApiResult<Url> {
    if !is_here(&Value::String(return_to.to_owned()), public) {
        return Err(foreign_destination().into());
    }
    public
        .join(return_to)
        .map_err(|_| foreign_destination().into())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The links of the mails of `identity/password.json` and `identity/mail-link.json`.
    #[test]
    fn a_link_is_written_as_the_old_server_wrote_it() {
        let public = Url::parse("http://localhost:4311").expect("an address");
        let proof = auth_address(
            &public,
            "/verify-email",
            &[("token", "t"), ("callbackURL", "/")],
        );
        assert_eq!(
            proof,
            "http://localhost:4311/api/auth/verify-email?token=t&callbackURL=%2F"
        );
        let pairs = [("token", "t"), ("callbackURL", "/projects?tab=1")];
        let sign_in = auth_address(&public, "/magic-link/verify", &pairs);
        let expected = "http://localhost:4311/api/auth/magic-link/verify?token=t&callbackURL=%2Fprojects%3Ftab%3D1";
        assert_eq!(sign_in, expected);
        let reset = auth_address(&public, "/reset-password/t", &[("callbackURL", "")]);
        assert_eq!(
            reset,
            "http://localhost:4311/api/auth/reset-password/t?callbackURL="
        );
        assert_eq!(error_at("/", "INVALID_TOKEN"), "/?error=INVALID_TOKEN");
    }
}

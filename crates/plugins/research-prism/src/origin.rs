// SPDX-License-Identifier: Apache-2.0
//! Where a gateway stands. Only the operator says it, because a key sent to an address a workspace typed would be the
//! operator's key in somebody else's hands.

use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_plugin_api::host::HostHandle;
use url::{Host, Url};

/// The address in a variable of the installation, when it can be the one of a gateway.
pub(crate) fn origin(host: &HostHandle, variable: &str) -> Answer<Url> {
    let written = host.env().get(variable).unwrap_or_default();
    read(written).ok_or_else(|| {
        let log = "Configure the provisioned HTTPS gateway origin on the server.";
        CallError::halt("missing_origin", log)
    })
}

/// A public name with `https` and nothing else: no login, no port, no path, no query and no number in its place.
fn read(written: &str) -> Option<Url> {
    let url = Url::parse(written).ok()?;
    let Some(Host::Domain(name)) = url.host() else {
        return None;
    };
    // A dot at the end changes nothing about the place a name leads to.
    let name = name.strip_suffix('.').unwrap_or(name);
    let is_public = name
        .rsplit_once('.')
        .is_some_and(|(_, last)| !matches!(last, "localhost" | "local"));
    let is_empty = |part: Option<&str>| part.unwrap_or_default().is_empty();
    let is_bare = url.username().is_empty()
        && is_empty(url.password())
        && url.port().is_none()
        && url.path() == "/"
        && is_empty(url.query())
        && is_empty(url.fragment());
    (url.scheme() == "https" && is_bare && is_public).then_some(url)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_public_name_with_https_is_an_origin() {
        for written in [
            "https://places.supplier.example",
            "https://places.supplier.example/",
            "https://places.supplier.example:443",
            "HTTPS://Places.Supplier.example",
        ] {
            let origin = read(written).map(String::from);
            assert_eq!(origin.as_deref(), Some("https://places.supplier.example/"));
        }
    }

    #[test]
    fn nothing_else_is() {
        for written in [
            "",
            "places.supplier.example",
            "http://places.supplier.example",
            "ftp://places.supplier.example",
            "https://user@places.supplier.example",
            "https://user:word@places.supplier.example",
            "https://:word@places.supplier.example",
            "https://places.supplier.example:8443",
            "https://places.supplier.example/path",
            "https://places.supplier.example/?a=1",
            "https://places.supplier.example/#a",
            "https://127.0.0.1",
            "https://2130706433",
            "https://0x7f.1",
            "https://93.184.215.14",
            "https://[::1]",
            "https://localhost",
            "https://localhost.",
            "https://gateway",
            "https://gateway.localhost",
            "https://gateway.localhost.",
            "https://gateway.local",
            "https://gateway.local.",
        ] {
            assert_eq!(read(written), None, "{written}");
        }
    }
}

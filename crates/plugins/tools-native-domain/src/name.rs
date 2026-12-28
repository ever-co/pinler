// SPDX-License-Identifier: Apache-2.0
//! The domain a tool is asked about, in the form a name server and a registry read.

use ever_pinler_core::contract::CallError;
use ever_pinler_tool_runner_api::INPUT_REFUSED;
use serde_json::{Map, Value};
use url::Url;

const LONGEST_NAME: usize = 253;
const LONGEST_LABEL: usize = 63;

/// The domain of the input field `domain`: lower case, without the dot at its end, a name in another script written
/// as the registries write it.
pub(crate) fn domain_in(input: &Map<String, Value>) -> Result<String, CallError> {
    let given = input
        .get("domain")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let given = given.trim().trim_end_matches('.');
    let refused = || {
        let log = format!("not a domain name: {given:?}");
        CallError::permanent(INPUT_REFUSED, log).person("Give a domain name such as example.com.")
    };
    if given.is_empty() || given.contains(['/', ':', '@', '?', '#', ' ']) {
        return Err(refused());
    }
    let url = Url::parse(&format!("https://{given}/")).map_err(|_| refused())?;
    let name = url.host_str().ok_or_else(refused)?.to_ascii_lowercase();
    if is_domain(&name) {
        Ok(name)
    } else {
        Err(refused())
    }
}

/// A name of two labels or more, each of letters, digits and hyphens.
fn is_domain(name: &str) -> bool {
    let labels: Vec<&str> = name.split('.').collect();
    let fits = |label: &&str| {
        let characters = label
            .chars()
            .all(|one| one.is_ascii_alphanumeric() || one == '-');
        let ends = !label.starts_with('-') && !label.ends_with('-');
        !label.is_empty() && label.len() <= LONGEST_LABEL && characters && ends
    };
    name.len() <= LONGEST_NAME && labels.len() >= 2 && labels.iter().all(fits)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn domain(given: &str) -> Option<String> {
        let input = json!({ "domain": given });
        domain_in(input.as_object()?).ok()
    }

    #[test]
    fn a_domain_is_written_as_registries_write_it() {
        assert_eq!(domain(" Example.COM. ").as_deref(), Some("example.com"));
        assert_eq!(
            domain("bücher.example").as_deref(),
            Some("xn--bcher-kva.example")
        );
        for wrong in [
            "",
            "example",
            "https://example.com/",
            "jane@example.com",
            "-a.example.com",
            "a b.example.com",
        ] {
            assert_eq!(domain(wrong), None, "{wrong}");
        }
    }
}

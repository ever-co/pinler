// SPDX-License-Identifier: Apache-2.0
//! The site of the project a search is made for.

use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_host_rules::project_host;

/// The host of the project. A plugin asks for it in its plan and before it sends a search that looks for the project,
/// because afterwards the search is paid for.
///
/// # Errors
///
/// When the domain names no host.
pub fn project_site(domain: &str) -> Answer<String> {
    project_host(domain).map_err(|error| {
        let log = format!("the domain of the project: {error}");
        CallError::permanent("invalid_project", log)
    })
}

/// The same for a buyer's question, which may be asked for no project. Its domain is empty then, and it has no host.
///
/// # Errors
///
/// When there is a domain and it names no host.
pub fn project_site_if_any(domain: &str) -> Answer<Option<String>> {
    if domain.is_empty() {
        return Ok(None);
    }
    project_site(domain).map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_question_may_be_asked_for_no_project_and_a_search_may_not() {
        assert_eq!(project_site_if_any(""), Ok(None));
        let host = Some("example.com".to_owned());
        assert_eq!(project_site_if_any("example.com"), Ok(host));
        for wrong in ["", "https://", "a b"] {
            let error = project_site(wrong).expect_err("a refusal");
            assert_eq!(error.code, "invalid_project", "{wrong}");
        }
        assert!(project_site_if_any("https://").is_err());
    }
}

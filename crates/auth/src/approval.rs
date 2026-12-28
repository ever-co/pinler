// SPDX-License-Identifier: Apache-2.0
//! Who says yes where an operation records one, and the page where a person does it.

use std::collections::BTreeMap;

use axum::extract::{FromRequestParts as _, RawPathParams};
use axum::http::request::Parts;
use ever_pinler_approvals_api::Approver;
use ever_pinler_core::access::{APPROVE, ApprovalRule};
use ever_pinler_core::principal::{Caller, Principal};
use ever_pinler_http::AppAddress;
use url::Url;

use crate::decide::Grants;

/// The values in the path of a request, by their name.
pub(crate) type PathValues = BTreeMap<String, String>;

pub(crate) async fn path_values(parts: &mut Parts) -> PathValues {
    let Ok(values) = RawPathParams::from_request_parts(parts, &()).await else {
        return PathValues::new();
    };
    let values = values.iter();
    values
        .map(|(name, value)| (name.to_owned(), value.to_owned()))
        .collect()
}

/// Whether a yes of this caller counts: a person, or where the rule lets keys approve, one an owner gave the right.
pub(crate) fn says_yes(
    principal: &Principal,
    rule: &ApprovalRule,
    at_a_page: bool,
    grants: &Grants,
) -> bool {
    if let Caller::IntegrationKey { scopes, .. } = &principal.caller {
        return rule.keys_too && grants.scope_held(scopes, &APPROVE);
    }
    Approver::in_person(&principal.caller, at_a_page).is_some()
}

/// The address of a page with the values of a request in it. It ends before the first value nobody knows, and without
/// an address of the web app it is the path alone.
pub(crate) fn page_address(page: &str, values: &PathValues, app: &AppAddress) -> String {
    let filled = |segment: &str| match value_name(segment) {
        Some(name) => values.get(name).cloned(),
        None => Some(segment.to_owned()),
    };
    let segments = page.split('/').skip(1).map_while(filled);
    let segments: Vec<String> = segments.collect();
    let full = app.0.as_ref().and_then(|origin| below(origin, &segments));
    full.unwrap_or_else(|| format!("/{}", segments.join("/")))
}

fn value_name(segment: &str) -> Option<&str> {
    segment.strip_prefix('{')?.strip_suffix('}')
}

fn below(origin: &Url, segments: &[String]) -> Option<String> {
    let mut address = origin.clone();
    address.set_query(None);
    address.set_fragment(None);
    address.path_segments_mut().ok()?.clear().extend(segments);
    Some(address.into())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use ever_pinler_core::id::{AssistantRunId, KeyId, PersonId, WorkspaceId};
    use ever_pinler_core::name::{LinkKind, ScopeName, WorkspaceName};
    use ever_pinler_core::principal::{Person, Role, WorksFor, Workspace, WorkspaceKind};
    use ever_pinler_http::{FromBrowser, ThroughTool};
    use uuid::Uuid;

    use super::*;
    use crate::is_at_a_page;

    const PAGE: &str = "/projects/{project}/letters/{letter}";

    fn by(caller: Caller) -> Principal {
        Principal {
            workspace: Workspace {
                id: WorkspaceId(Uuid::from_u128(1)),
                name: WorkspaceName::from_static("acme"),
                kind: WorkspaceKind::Team,
            },
            caller,
        }
    }

    fn key(scopes: &[ScopeName]) -> Principal {
        by(Caller::IntegrationKey {
            id: KeyId(Uuid::from_u128(2)),
            scopes: scopes.iter().cloned().collect::<BTreeSet<_>>(),
        })
    }

    fn person() -> Person {
        Person {
            id: PersonId(Uuid::from_u128(3)),
            own_workspace: WorkspaceId(Uuid::from_u128(1)),
            role: Role::Editor,
        }
    }

    /// Whether a yes counts plain, on a page of the app, through a tool, and through a tool on a page.
    fn said_each_way(caller: &Principal, rule: &ApprovalRule) -> [bool; 4] {
        let ways = [(false, false), (true, false), (false, true), (true, true)];
        ways.map(|(from_a_page, through_a_tool)| {
            let mut parts = axum::http::Request::new(()).into_parts().0;
            if from_a_page {
                FromBrowser::mark(&mut parts, &AppAddress::default());
            }
            if through_a_tool {
                parts.extensions.insert(ThroughTool);
            }
            let at_a_page = is_at_a_page(&parts.extensions);
            says_yes(caller, rule, at_a_page, &Grants::default())
        })
    }

    #[test]
    fn everybody_with_a_session_says_yes_in_each_way_and_no_program_does() {
        let rule = ApprovalRule {
            page: PAGE.to_owned(),
            keys_too: false,
        };
        let visitor = Caller::Visitor {
            person: person(),
            expires_at: None,
        };
        let demo = Caller::DemoRole {
            id: "founder".to_owned(),
        };
        let link = Caller::PublicLink {
            kind: LinkKind::from_static("badge"),
            record: Uuid::from_u128(4),
        };
        let assistant = Caller::Assistant {
            assistant: None,
            run: AssistantRunId(Uuid::from_u128(5)),
            works_for: WorksFor::LocalOwner,
        };
        let table = [
            (by(Caller::LocalOwner), [true; 4]),
            (by(Caller::Account(person())), [true; 4]),
            (by(visitor), [true; 4]),
            (by(demo), [true; 4]),
            (by(Caller::OperatorKey), [false, true, false, false]),
            (key(&[APPROVE]), [false; 4]),
            (by(link), [false; 4]),
            (by(assistant), [false; 4]),
        ];
        for (caller, expected) in table {
            assert_eq!(said_each_way(&caller, &rule), expected, "{caller:?}");
        }
    }

    #[test]
    fn a_key_says_yes_with_the_right_and_only_where_keys_may() {
        let read = ScopeName::from_static("read");
        let callers = [
            (by(Caller::Account(person())), [true, true]),
            (key(&[read.clone(), APPROVE]), [false, true]),
            (key(&[read]), [false, false]),
            (by(Caller::OperatorKey), [false, false]),
        ];
        let of_keys_too = |keys_too| ApprovalRule {
            page: PAGE.to_owned(),
            keys_too,
        };
        let rules = [false, true].map(of_keys_too);
        for (caller, expected) in callers {
            let said = |rule| says_yes(&caller, rule, false, &Grants::default());
            assert_eq!(rules.each_ref().map(said), expected, "{caller:?}");
        }
    }

    #[test]
    fn a_page_is_named_as_far_as_the_request_names_it() {
        let app = AppAddress("https://pinler.example.com/?from=mail".parse().ok());
        let project = ("project".to_owned(), "boats & more".to_owned());
        let letter = ("letter".to_owned(), "7".to_owned());
        let all = PathValues::from([project.clone(), letter]);
        let some = PathValues::from([project]);
        let found = [
            page_address(PAGE, &all, &app),
            page_address(PAGE, &some, &app),
            page_address(PAGE, &PathValues::new(), &AppAddress::default()),
        ];
        let expected = [
            "https://pinler.example.com/projects/boats%20&%20more/letters/7",
            "https://pinler.example.com/projects/boats%20&%20more/letters",
            "/projects",
        ];
        assert_eq!(found, expected);
    }
}

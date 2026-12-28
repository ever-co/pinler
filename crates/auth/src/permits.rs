// SPDX-License-Identifier: Apache-2.0
//! Whether a caller may call an operation: the question the guard asks before every request, for every list of what
//! somebody may use. Both ask here, so a list never offers what the guard would refuse.

use std::sync::Arc;

use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use ever_pinler_approvals_api::{needs_owner_in_person, needs_person};
use ever_pinler_core::access::{AccessRule, Audience};
use ever_pinler_core::principal::{Caller, Principal};
use ever_pinler_core::problem::Problem;
use ever_pinler_http::{ApiError, ApiResult, AppAddress};

use crate::approval::{PathValues, page_address, says_yes};
use crate::decide::{Grants, decide};
use crate::refusal;

/// The rules of this installation that hold for every request: what scopes and permissions mean, and whether it is the
/// public demo. The guard hands them to every operation it lets through.
#[derive(Debug, Clone)]
pub struct Permits(Arc<Rules>);

#[derive(Debug)]
struct Rules {
    grants: Grants,
    demo: bool,
    app: AppAddress,
}

impl Permits {
    /// Of these declarations, on the public demo or another installation.
    #[must_use]
    pub fn new(grants: Grants, demo: bool) -> Self {
        Self::for_app(grants, demo, AppAddress::default())
    }

    /// The same for the web app at this address, which a refusal that names a page begins with.
    #[must_use]
    pub fn for_app(grants: Grants, demo: bool, app: AppAddress) -> Self {
        Self(Arc::new(Rules { grants, demo, app }))
    }

    /// Whether `caller` may call an operation with this rule from anywhere, a tool included. `changes` is true for every
    /// method but `GET` and `HEAD`. The refusal is the one the guard answers, with its sentence.
    pub fn may_call(
        &self,
        rule: &AccessRule,
        changes: bool,
        caller: Option<&Principal>,
    ) -> Result<(), Problem> {
        self.demo_refusal(rule)?;
        self.decide(rule, changes, caller)?;
        self.yes_refusal(rule, caller, false, &PathValues::new())?;
        self.owners_refusal(rule, changes, caller)
    }

    /// Whether `caller` sees an operation with this rule in a list of tools. The demo shows every tool, and an operation
    /// it keeps shut answers with its sentence when it is called. So does one that records a yes for a program that may
    /// not say it: the answer names the page where a person does.
    pub fn may_see(
        &self,
        rule: &AccessRule,
        changes: bool,
        caller: Option<&Principal>,
    ) -> Result<(), Problem> {
        self.decide(rule, changes, caller)
    }

    /// The public demo refuses some operations to everybody, before it asks who calls.
    pub(crate) fn demo_refusal(&self, rule: &AccessRule) -> Result<(), Problem> {
        match rule.demo_unavailable.as_ref().filter(|_| self.0.demo) {
            Some(sentence) => Err(refusal::not_in_demo(sentence)),
            None => Ok(()),
        }
    }

    pub(crate) fn decide(
        &self,
        rule: &AccessRule,
        changes: bool,
        caller: Option<&Principal>,
    ) -> Result<(), Problem> {
        decide(rule, changes, caller, &self.0.grants)
    }

    /// Refuses whoever may not say yes to an operation that records one, and an assistant wherever a person decides.
    /// `at_a_page`: the request comes from a page of the app and from no tool. `values` are those of its path, for the
    /// address of the page.
    pub(crate) fn yes_refusal(
        &self,
        rule: &AccessRule,
        caller: Option<&Principal>,
        at_a_page: bool,
        values: &PathValues,
    ) -> Result<(), Problem> {
        let Some(page) = rule.page_of_a_person() else {
            return Ok(());
        };
        let may = match &rule.approves {
            Some(yes) => {
                let caller = caller.ok_or_else(refusal::no_credential)?;
                says_yes(caller, yes, at_a_page, &self.0.grants)
            }
            None => !caller.is_some_and(is_an_assistant),
        };
        if may {
            return Ok(());
        }
        Err(needs_person(&page_address(page, values, &self.0.app)))
    }

    /// Refuses an assistant every change that only owners or operators make, also when it works for one of them. Their
    /// keys, budgets, switches and what they delete for good are theirs. It asks the audience of the rule and no list, so
    /// an operation somebody adds tomorrow is shut as well. One that names a page has been refused with it before.
    pub(crate) fn owners_refusal(
        &self,
        rule: &AccessRule,
        changes: bool,
        caller: Option<&Principal>,
    ) -> Result<(), Problem> {
        let is_theirs = changes && rule.audience != Audience::Members;
        if is_theirs && caller.is_some_and(is_an_assistant) {
            let app = page_address("/", &PathValues::new(), &self.0.app);
            return Err(needs_owner_in_person(&app));
        }
        Ok(())
    }
}

const fn is_an_assistant(principal: &Principal) -> bool {
    matches!(principal.caller, Caller::Assistant { .. })
}

impl<S: Sync> FromRequestParts<S> for Permits {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> ApiResult<Self> {
        let permits = parts.extensions.get::<Self>().cloned();
        permits.ok_or_else(|| ApiError::internal("an operation ran without its guard"))
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use ever_pinler_core::access::ScopeDecl;
    use ever_pinler_core::id::{AssistantRunId, KeyId, WorkspaceId};
    use ever_pinler_core::name::{ScopeName, WorkspaceName};
    use ever_pinler_core::principal::{WorksFor, Workspace, WorkspaceKind};
    use uuid::Uuid;

    use super::*;

    const READ: ScopeName = ScopeName::from_static("read");
    const RESEARCH: ScopeName = ScopeName::from_static("research");

    fn by(caller: Caller) -> Principal {
        Principal {
            workspace: Workspace {
                id: WorkspaceId(Uuid::from_u128(1)),
                name: WorkspaceName::from_static("acme"),
                kind: WorkspaceKind::Operator,
            },
            caller,
        }
    }

    fn operator() -> Principal {
        by(Caller::OperatorKey)
    }

    fn key(scope: ScopeName) -> Principal {
        by(Caller::IntegrationKey {
            id: KeyId(Uuid::from_u128(2)),
            scopes: BTreeSet::from([scope]),
        })
    }

    /// The scopes of keys as the module of keys declares them: research includes read.
    fn scopes() -> Vec<ScopeDecl> {
        let scope = |name, includes| ScopeDecl {
            name,
            title: String::new(),
            includes,
        };
        vec![scope(READ, Vec::new()), scope(RESEARCH, vec![READ])]
    }

    #[test]
    fn a_key_is_offered_the_tools_its_scope_opens_as_by_the_old_tool_server() {
        let read = || AccessRule::signed_in().integration(READ);
        let research = || AccessRule::signed_in().integration(RESEARCH);
        let tools = [
            ("list_projects", false, read()),
            ("get_project", false, read()),
            ("list_estimates", false, read()),
            ("run_research", true, research()),
            ("run_watch", true, research()),
            ("list_agency_reports", false, AccessRule::signed_in()),
        ];
        let permits = Permits::new(Grants::new(scopes(), Vec::new()), false);
        let offered = |caller: &Principal| -> Vec<&str> {
            let tools = tools.iter();
            let open = tools.filter(|(_, changes, rule)| {
                permits.may_call(rule, *changes, Some(caller)).is_ok()
            });
            open.map(|(name, _, _)| *name).collect()
        };
        let reads = ["list_projects", "get_project", "list_estimates"];
        let everything: Vec<&str> = tools.iter().map(|(name, _, _)| *name).collect();
        assert_eq!(offered(&operator()), everything);
        assert_eq!(offered(&key(READ)), reads);
        let runs = [reads.as_slice(), &["run_research", "run_watch"]].concat();
        assert_eq!(offered(&key(RESEARCH)), runs);
    }

    #[test]
    fn a_tool_that_approves_is_shown_to_a_program_and_not_listed_as_its_own() {
        let approval = AccessRule::signed_in().integration(READ);
        let approval = approval.approves("/projects/{project}/letters/{letter}");
        let permits = Permits::new(Grants::new(scopes(), Vec::new()), false);
        let program = key(READ);
        assert_eq!(permits.may_see(&approval, true, Some(&program)), Ok(()));
        let refused = permits.may_call(&approval, true, Some(&program));
        assert_eq!(refused, Err(needs_person("/projects")));
        let nobody = permits.may_call(&approval, true, None);
        assert_eq!(nobody, Err(refusal::no_credential()));
    }

    #[test]
    fn an_assistant_reads_where_a_person_decides_and_nobody_else_notices() {
        let decides = AccessRule::signed_in().integration(READ);
        let decides = decides.a_person_decides_at("/projects/{project}/letters");
        let permits = Permits::new(Grants::new(scopes(), Vec::new()), false);
        let assistant = by(Caller::Assistant {
            assistant: None,
            run: AssistantRunId(Uuid::from_u128(3)),
            works_for: WorksFor::LocalOwner,
        });
        let values = PathValues::from([("project".to_owned(), "p1".to_owned())]);
        let refused = permits.yes_refusal(&decides, Some(&assistant), true, &values);
        assert_eq!(refused, Err(needs_person("/projects/p1/letters")));
        assert!(permits.may_call(&decides, true, Some(&assistant)).is_err());
        for caller in [operator(), key(READ), by(Caller::LocalOwner)] {
            assert_eq!(permits.may_call(&decides, true, Some(&caller)), Ok(()));
        }
    }

    #[test]
    fn an_assistant_changes_nothing_that_only_owners_or_operators_change() {
        let permits = Permits::new(Grants::new(scopes(), Vec::new()), false);
        let assistant = by(Caller::Assistant {
            assistant: None,
            run: AssistantRunId(Uuid::from_u128(3)),
            works_for: WorksFor::LocalOwner,
        });
        let owners = AccessRule::owners();
        assert_eq!(permits.may_call(&owners, false, Some(&assistant)), Ok(()));
        let refused = permits.may_call(&owners, true, Some(&assistant));
        assert_eq!(refused, Err(needs_owner_in_person("/")));
        // One with a page of its own names that page.
        let there = owners.clone().a_person_decides_at("/settings");
        let refused = permits.may_call(&there, true, Some(&assistant));
        assert_eq!(refused, Err(needs_person("/settings")));
        for caller in [operator(), by(Caller::LocalOwner)] {
            assert_eq!(permits.may_call(&owners, true, Some(&caller)), Ok(()));
        }
        // The audience alone says it, also where the caller would pass the rest of the rule.
        let operators = permits.owners_refusal(&AccessRule::operators(), true, Some(&assistant));
        assert_eq!(operators, Err(needs_owner_in_person("/")));
    }

    #[test]
    fn the_demo_refuses_before_it_asks_who_calls() {
        let rule = AccessRule::signed_in().not_in_demo("The demo does not publish anywhere.");
        let demo = Permits::new(Grants::default(), true);
        let refused = demo
            .may_call(&rule, true, None)
            .expect_err("not in the demo");
        assert_eq!(
            (refused.status, refused.code.as_ref()),
            (403, "DEMO_UNAVAILABLE")
        );
        let elsewhere = Permits::new(Grants::default(), false);
        assert_eq!(elsewhere.may_call(&rule, true, Some(&operator())), Ok(()));
        let nobody = elsewhere.may_call(&rule, true, None).expect_err("nobody");
        assert_eq!(nobody.status, 401);
    }
}

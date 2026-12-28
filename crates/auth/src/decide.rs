// SPDX-License-Identifier: Apache-2.0
//! Whether a caller may call an operation. It reads nothing but its arguments, so the same answer holds for a request,
//! for the list of agent tools and for a test.

use std::collections::{BTreeMap, BTreeSet};

use ever_pinler_core::access::{AccessRule, Audience, CredentialNeed, PermissionDecl, ScopeDecl};
use ever_pinler_core::name::{PermissionName, ScopeName};
use ever_pinler_core::principal::{Caller, Principal, Role, WorksFor};
use ever_pinler_core::problem::Problem;

use crate::refusal;

/// What the scopes of keys and the permissions of roles mean, from the declarations of the modules.
#[derive(Debug, Clone, Default)]
pub struct Grants {
    includes: BTreeMap<ScopeName, Vec<ScopeName>>,
    holders: BTreeMap<PermissionName, Vec<Role>>,
}

impl Grants {
    /// Of these declarations.
    #[must_use]
    pub fn new(scopes: Vec<ScopeDecl>, permissions: Vec<PermissionDecl>) -> Self {
        let scopes = scopes.into_iter().map(|one| (one.name, one.includes));
        let permissions = permissions.into_iter().map(|one| (one.name, one.roles));
        Self {
            includes: scopes.collect(),
            holders: permissions.collect(),
        }
    }

    /// Whether a key with these scopes holds `needed`, itself or through a scope that includes it.
    #[must_use]
    pub fn scope_held(&self, held: &BTreeSet<ScopeName>, needed: &ScopeName) -> bool {
        let mut open: Vec<&ScopeName> = held.iter().collect();
        let mut seen = BTreeSet::new();
        while let Some(scope) = open.pop() {
            if scope == needed {
                return true;
            }
            if seen.insert(scope) {
                open.extend(self.includes.get(scope).into_iter().flatten());
            }
        }
        false
    }

    /// Whether a role holds a permission. Nobody holds one that no module declared.
    #[must_use]
    pub fn permission_held(&self, role: Role, needed: &PermissionName) -> bool {
        self.holders
            .get(needed)
            .is_some_and(|roles| roles.contains(&role))
    }
}

/// Whether `caller` may call an operation with this rule. `changes` is true for every method but `GET` and `HEAD`.
///
/// The order is part of the behaviour: it decides which sentence somebody reads who breaks two rules at once.
///
/// An operation that is open to everybody is open to somebody without a credential. One with a credential works in a
/// workspace, so a key needs its scope there too, and a viewer still changes nothing.
pub fn decide(
    rule: &AccessRule,
    changes: bool,
    caller: Option<&Principal>,
    grants: &Grants,
) -> Result<(), Problem> {
    let kind = match &rule.credential {
        CredentialNeed::None => return Ok(()),
        CredentialNeed::PublicLink(kind) => Some(kind),
        CredentialNeed::Optional | CredentialNeed::Required => None,
    };
    let Some(principal) = caller else {
        let is_open = rule.credential == CredentialNeed::Optional;
        return is_open.then_some(()).ok_or_else(refusal::no_credential);
    };
    match (&principal.caller, kind) {
        (Caller::PublicLink { kind, .. }, Some(wanted)) if kind == wanted => Ok(()),
        (Caller::PublicLink { .. }, _) | (_, Some(_)) => Err(refusal::no_credential()),
        (Caller::IntegrationKey { scopes, .. }, None) => by_key(rule, scopes, grants),
        (Caller::DemoRole { .. }, None) if rule.audience == Audience::Operators => {
            Err(refusal::operators_only())
        }
        (Caller::LocalOwner | Caller::OperatorKey | Caller::DemoRole { .. }, None) => Ok(()),
        (Caller::Visitor { person, .. }, None) => by_visitor(rule, changes, person.role, grants),
        // An assistant may do what the person may, and never what only the operator does, also for the local owner. What a
        // person does themselves is refused to it elsewhere, by the mark of the operation.
        (Caller::Assistant { works_for, .. }, None) => match works_for {
            WorksFor::Visitor(person) => by_visitor(rule, changes, person.role, grants),
            WorksFor::Account(_) | WorksFor::LocalOwner => {
                by_person(rule, changes, works_for.role(), grants)
            }
        },
        (Caller::Account(person), None) => by_person(rule, changes, person.role, grants),
    }
}

fn by_key(rule: &AccessRule, held: &BTreeSet<ScopeName>, grants: &Grants) -> Result<(), Problem> {
    let needed = rule.integration_access.as_ref();
    let is_held = needed.is_some_and(|scope| grants.scope_held(held, scope));
    // A scope on an operation for owners opens it, as the old guard did. Nobody but the operator runs the installation.
    if is_held && rule.audience != Audience::Operators {
        return Ok(());
    }
    Err(refusal::key_refused())
}

fn by_visitor(
    asked: &AccessRule,
    changes: bool,
    role: Role,
    grants: &Grants,
) -> Result<(), Problem> {
    match &asked.account_required {
        Some(action) => Err(refusal::account_required(action)),
        None => by_person(asked, changes, role, grants),
    }
}

fn by_person(
    asked: &AccessRule,
    changes: bool,
    role: Role,
    grants: &Grants,
) -> Result<(), Problem> {
    if role == Role::Viewer && changes && !asked.open_to_viewers {
        return Err(refusal::viewers_read());
    }
    if asked.audience == Audience::Owners && role != Role::Owner {
        return Err(refusal::owners_only());
    }
    if asked.audience == Audience::Operators {
        return Err(refusal::operators_only());
    }
    match &asked.permission {
        Some(permission) if !grants.permission_held(role, permission) => {
            Err(refusal::permission_missing())
        }
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::id::{AssistantRunId, KeyId, PersonId, WorkspaceId};
    use ever_pinler_core::name::{LinkKind, WorkspaceName};
    use ever_pinler_core::principal::{Person, Workspace, WorkspaceKind};
    use uuid::Uuid;

    use super::*;

    const READ: ScopeName = ScopeName::from_static("read");
    const RESEARCH: ScopeName = ScopeName::from_static("research");
    const SWITCH: PermissionName = PermissionName::from_static("platform.modules.switch");
    const REPORT: LinkKind = LinkKind::from_static("report");

    fn person(role: Role) -> Person {
        Person {
            id: PersonId(Uuid::from_u128(5)),
            own_workspace: WorkspaceId(Uuid::from_u128(2)),
            role,
        }
    }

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

    fn account(role: Role) -> Principal {
        by(Caller::Account(person(role)))
    }

    fn visitor() -> Principal {
        by(Caller::Visitor {
            person: person(Role::Owner),
            expires_at: None,
        })
    }

    fn assistant_of(works_for: WorksFor) -> Principal {
        by(Caller::Assistant {
            assistant: None,
            run: AssistantRunId(Uuid::from_u128(6)),
            works_for,
        })
    }

    fn integration(scope: ScopeName) -> Principal {
        by(Caller::IntegrationKey {
            id: KeyId(Uuid::from_u128(3)),
            scopes: BTreeSet::from([scope]),
        })
    }

    fn link() -> Principal {
        by(Caller::PublicLink {
            kind: REPORT,
            record: Uuid::from_u128(4),
        })
    }

    fn grants() -> Grants {
        let scope = |name, includes| ScopeDecl {
            name,
            title: String::new(),
            includes,
        };
        let switch = PermissionDecl {
            name: SWITCH,
            title: String::new(),
            roles: vec![Role::Owner],
        };
        let scopes = vec![scope(READ, vec![]), scope(RESEARCH, vec![READ])];
        Grants::new(scopes, vec![switch])
    }

    /// One combination of a caller, the marks of an operation and its method.
    #[derive(Debug)]
    struct Case {
        caller: Option<Principal>,
        rule: AccessRule,
        changes: bool,
    }

    impl Case {
        fn caller(&self) -> Option<&Caller> {
            self.caller.as_ref().map(|principal| &principal.caller)
        }

        fn role(&self) -> Option<Role> {
            self.caller.as_ref().and_then(Principal::role)
        }

        fn is_key(&self) -> bool {
            matches!(self.caller(), Some(Caller::IntegrationKey { .. }))
        }

        fn is_demo(&self) -> bool {
            matches!(self.caller(), Some(Caller::DemoRole { .. }))
        }

        fn link_of_route(&self) -> Option<&LinkKind> {
            match &self.rule.credential {
                CredentialNeed::PublicLink(kind) => Some(kind),
                _ => None,
            }
        }

        fn link_of_caller(&self) -> Option<&LinkKind> {
            self.caller
                .as_ref()
                .and_then(Principal::linked_record)
                .map(|(kind, _)| kind)
        }

        /// Whether the key holds the scope the route asks, itself or through one that includes it.
        fn key_holds(&self) -> bool {
            let held = self.caller.as_ref().and_then(Principal::scopes);
            let asked = self.rule.integration_access.as_ref();
            let research_holds_read = |held: &BTreeSet<ScopeName>, asked: &ScopeName| {
                held.contains(asked) || (*asked == READ && held.contains(&RESEARCH))
            };
            held.zip(asked)
                .is_some_and(|(held, asked)| research_holds_read(held, asked))
        }
    }

    /// A row of the table: when it applies, and the refusal it answers, or none when it lets the caller in.
    struct Row {
        name: &'static str,
        applies: fn(&Case) -> bool,
        answer: fn(&Case) -> Option<Problem>,
    }

    const fn row(
        name: &'static str,
        applies: fn(&Case) -> bool,
        answer: fn(&Case) -> Option<Problem>,
    ) -> Row {
        Row {
            name,
            applies,
            answer,
        }
    }

    const fn allowed(_: &Case) -> Option<Problem> {
        None
    }

    /// The table of the spec, read from the top: the first row that applies decides. A row with a number is that row of
    /// the table of callers; the others come from links, the demo and the rules of modules.
    fn rows() -> [Row; 17] {
        [
            row(
                "open to everybody",
                |case| case.rule.credential == CredentialNeed::None,
                allowed,
            ),
            row(
                "a link of the kind of the route",
                |case| {
                    case.link_of_route()
                        .is_some_and(|kind| case.link_of_caller() == Some(kind))
                },
                allowed,
            ),
            row(
                "a route for links, or a link elsewhere",
                |case| case.link_of_route().is_some() || case.link_of_caller().is_some(),
                |_| Some(refusal::no_credential()),
            ),
            row(
                "nobody, where a credential is optional",
                |case| case.caller.is_none() && case.rule.credential == CredentialNeed::Optional,
                allowed,
            ),
            row(
                "14: nobody",
                |case| case.caller.is_none(),
                |_| Some(refusal::no_credential()),
            ),
            row(
                "2: a key on a route not open to keys",
                |case| {
                    case.is_key()
                        && (case.rule.integration_access.is_none()
                            || case.rule.audience == Audience::Operators)
                },
                |_| Some(refusal::key_refused()),
            ),
            row(
                "3: a key without the scope",
                |case| case.is_key() && !case.key_holds(),
                |_| Some(refusal::key_refused()),
            ),
            row("4: a key", Case::is_key, allowed),
            row(
                "5: whoever runs the installation",
                |case| {
                    matches!(
                        case.caller(),
                        Some(Caller::OperatorKey | Caller::LocalOwner)
                    )
                },
                allowed,
            ),
            row(
                "a demo role on a route for operators",
                |case| case.is_demo() && case.rule.audience == Audience::Operators,
                |_| Some(refusal::operators_only()),
            ),
            row("5: a demo role", Case::is_demo, allowed),
            row(
                "8: a visitor, or the assistant of one, where an account is needed",
                |case| {
                    let works_for = case.caller.as_ref().and_then(Principal::works_for);
                    let is_visitor = matches!(case.caller(), Some(Caller::Visitor { .. }))
                        || matches!(works_for, Some(WorksFor::Visitor(_)));
                    is_visitor && case.rule.account_required.is_some()
                },
                |case| {
                    case.rule
                        .account_required
                        .as_deref()
                        .map(refusal::account_required)
                },
            ),
            row(
                "11: a viewer changes",
                |case| {
                    case.role() == Some(Role::Viewer) && case.changes && !case.rule.open_to_viewers
                },
                |_| Some(refusal::viewers_read()),
            ),
            row(
                "12: not an owner, on a route for owners",
                |case| case.rule.audience == Audience::Owners && case.role() != Some(Role::Owner),
                |_| Some(refusal::owners_only()),
            ),
            row(
                "a person on a route for operators",
                |case| case.rule.audience == Audience::Operators,
                |_| Some(refusal::operators_only()),
            ),
            row(
                "a role without the permission",
                |case| case.rule.permission.is_some() && case.role() != Some(Role::Owner),
                |_| Some(refusal::permission_missing()),
            ),
            row("13: a session", |_| true, allowed),
        ]
    }

    /// Every combination of the marks: four ways in, three audiences, three scopes, with and without an account,
    /// viewers and a permission.
    fn every_rule() -> Vec<AccessRule> {
        let credentials = [
            CredentialNeed::None,
            CredentialNeed::Optional,
            CredentialNeed::Required,
            CredentialNeed::PublicLink(REPORT),
        ];
        let audiences: [fn() -> AccessRule; 3] = [
            AccessRule::signed_in,
            AccessRule::owners,
            AccessRule::operators,
        ];
        let scopes = [None, Some(READ), Some(RESEARCH)];
        let mut rules = Vec::new();
        for number in 0..288 {
            let mut rule = audiences[number % 3]();
            rule.credential = credentials[number / 3 % 4].clone();
            rule.integration_access = scopes[number / 12 % 3].clone();
            rule.account_required = (number / 36 % 2 == 1).then(|| "invite people".to_owned());
            rule.open_to_viewers = number / 72 % 2 == 1;
            rule.permission = (number / 144 % 2 == 1).then_some(SWITCH);
            rules.push(rule);
        }
        rules
    }

    fn every_caller() -> Vec<Option<Principal>> {
        vec![
            None,
            Some(integration(READ)),
            Some(integration(RESEARCH)),
            Some(by(Caller::OperatorKey)),
            Some(by(Caller::LocalOwner)),
            Some(by(Caller::DemoRole {
                id: "founder".to_owned(),
            })),
            Some(account(Role::Owner)),
            Some(account(Role::Editor)),
            Some(account(Role::Viewer)),
            Some(visitor()),
            Some(link()),
            Some(assistant_of(WorksFor::LocalOwner)),
            Some(assistant_of(WorksFor::Account(person(Role::Owner)))),
            Some(assistant_of(WorksFor::Account(person(Role::Editor)))),
            Some(assistant_of(WorksFor::Account(person(Role::Viewer)))),
            Some(assistant_of(WorksFor::Visitor(person(Role::Owner)))),
        ]
    }

    #[test]
    fn an_assistant_never_does_more_than_whom_it_works_for() {
        let roles = [Role::Owner, Role::Editor, Role::Viewer];
        let accounts = roles.map(|role| (account(role), WorksFor::Account(person(role))));
        let others = [
            (by(Caller::LocalOwner), WorksFor::LocalOwner),
            (visitor(), WorksFor::Visitor(person(Role::Owner))),
        ];
        let mut let_in = 0;
        for (themselves, works_for) in accounts.into_iter().chain(others) {
            let assistant = assistant_of(works_for);
            for rule in every_rule() {
                for changes in [false, true] {
                    let may = |who| decide(&rule, changes, Some(who), &grants()).is_ok();
                    if may(&assistant) {
                        assert!(may(&themselves), "{assistant:?} {rule:?} {changes}");
                        let_in += 1;
                    }
                }
            }
        }
        assert!(let_in > 500, "{let_in}");
    }

    #[test]
    fn every_combination_gets_the_answer_of_the_row_that_decides_it() {
        let rows = rows();
        let mut decided_by = BTreeSet::new();
        for caller in every_caller() {
            for rule in every_rule() {
                for changes in [false, true] {
                    let case = Case {
                        caller: caller.clone(),
                        rule: rule.clone(),
                        changes,
                    };
                    let deciding = rows.iter().find(|row| (row.applies)(&case));
                    let Some(deciding) = deciding else {
                        panic!("no row applies to {case:?}");
                    };
                    let expected = (deciding.answer)(&case).map(|one| (one.status, one.message));
                    let decided = decide(&case.rule, changes, case.caller.as_ref(), &grants());
                    let decided = decided.err().map(|one| (one.status, one.message));
                    assert_eq!(
                        decided, expected,
                        "row \"{}\" decides {case:?}",
                        deciding.name
                    );
                    decided_by.insert(deciding.name);
                }
            }
        }
        assert_eq!(
            decided_by.len(),
            rows.len(),
            "every row decides some combination"
        );
    }

    /// The code and the sentence of the refusal, or nothing when the caller may call it.
    fn refused(rule: &AccessRule, changes: bool, caller: &Principal) -> Option<(u16, String)> {
        let decided = decide(rule, changes, Some(caller), &grants());
        decided.err().map(|one| (one.status, one.message))
    }

    fn forbidden(text: &str) -> (u16, String) {
        (403, text.to_owned())
    }

    #[test]
    fn nobody_is_refused_unless_the_operation_is_for_everybody() {
        let asked = |rule: &AccessRule| decide(rule, false, None, &grants());
        let refused = asked(&AccessRule::signed_in()).expect_err("nobody");
        assert_eq!(refused.status, 401);
        assert_eq!(
            refused.message,
            "A valid project tenant credential is required."
        );
        assert_eq!(
            asked(&AccessRule::link(REPORT)).map_err(|one| one.status),
            Err(401)
        );
        assert_eq!(asked(&AccessRule::anyone()), Ok(()));
    }

    #[test]
    fn a_key_calls_what_its_scope_opens() {
        let read = AccessRule::signed_in().integration(READ);
        let research = AccessRule::signed_in().integration(RESEARCH);
        let no = Some(forbidden(
            "This integration key does not have access to this operation.",
        ));
        assert_eq!(refused(&read, true, &integration(READ)), None);
        assert_eq!(refused(&read, false, &integration(RESEARCH)), None);
        assert_eq!(refused(&research, false, &integration(READ)), no);
        assert_eq!(
            refused(&AccessRule::signed_in(), false, &integration(RESEARCH)),
            no
        );
        let for_owners = AccessRule::owners().integration(READ);
        assert_eq!(refused(&for_owners, false, &integration(READ)), None);
        let for_operators = AccessRule::operators().integration(READ);
        assert_eq!(refused(&for_operators, false, &integration(READ)), no);
    }

    #[test]
    fn whoever_runs_the_installation_may_call_everything() {
        let rules = [
            AccessRule::owners().account_to("invite people"),
            AccessRule::operators(),
            AccessRule::signed_in().needs(SWITCH),
        ];
        for rule in &rules {
            assert_eq!(refused(rule, true, &by(Caller::OperatorKey)), None);
            assert_eq!(refused(rule, true, &by(Caller::LocalOwner)), None);
        }
    }

    #[test]
    fn a_demo_role_is_an_owner_and_never_an_operator() {
        let role = by(Caller::DemoRole {
            id: "founder".to_owned(),
        });
        assert_eq!(refused(&AccessRule::owners(), true, &role), None);
        let no = Some(forbidden(
            "Only whoever runs this installation can do this.",
        ));
        assert_eq!(refused(&AccessRule::operators(), false, &role), no);
    }

    #[test]
    fn a_visitor_is_asked_to_sign_up_before_anything_else() {
        let rule = AccessRule::owners().account_to("invite people");
        let decided = decide(&rule, true, Some(&visitor()), &grants());
        let refused = decided.expect_err("no account");
        assert_eq!(refused.code, "ACCOUNT_REQUIRED");
        assert_eq!(refused.message, "Sign up to invite people.");
        assert_eq!(
            decide(&AccessRule::owners(), true, Some(&visitor()), &grants()),
            Ok(())
        );
    }

    #[test]
    fn a_viewer_reads_and_an_editor_changes_what_is_not_for_owners() {
        let viewer = account(Role::Viewer);
        let editor = account(Role::Editor);
        let owner = account(Role::Owner);
        let members = AccessRule::signed_in();
        let owners = AccessRule::owners();
        let reads_only = Some(forbidden(
            "Viewers can read this workspace but not change it.",
        ));
        let not_owner = Some(forbidden(
            "Only an owner of this workspace can change its connections and keys.",
        ));
        assert_eq!(refused(&members, false, &viewer), None);
        assert_eq!(refused(&members, true, &viewer), reads_only);
        assert_eq!(refused(&members.clone().viewers_too(), true, &viewer), None);
        assert_eq!(refused(&members, true, &editor), None);
        assert_eq!(refused(&owners, true, &viewer), reads_only);
        assert_eq!(refused(&owners, false, &viewer), not_owner);
        assert_eq!(refused(&owners, true, &editor), not_owner);
        assert_eq!(refused(&owners, true, &owner), None);
    }

    #[test]
    fn a_permission_is_held_by_the_roles_its_module_names() {
        let rule = AccessRule::signed_in().needs(SWITCH);
        assert_eq!(refused(&rule, true, &account(Role::Owner)), None);
        assert!(refused(&rule, true, &account(Role::Editor)).is_some());
        let unknown = AccessRule::signed_in().needs(PermissionName::from_static("nobody.knows"));
        assert!(refused(&unknown, true, &account(Role::Owner)).is_some());
    }

    #[test]
    fn a_link_opens_its_own_kind_and_nothing_else() {
        let other = LinkKind::from_static("badge");
        assert_eq!(refused(&AccessRule::link(REPORT), false, &link()), None);
        assert!(refused(&AccessRule::link(other), false, &link()).is_some());
        assert!(refused(&AccessRule::signed_in(), false, &link()).is_some());
        let owner = account(Role::Owner);
        assert!(refused(&AccessRule::link(REPORT), false, &owner).is_some());
    }

    #[test]
    fn what_is_open_to_everybody_still_asks_a_credential_for_its_rights() {
        let rule = AccessRule::anyone();
        assert_eq!(decide(&rule, true, None, &grants()), Ok(()));
        for caller in [account(Role::Editor), visitor(), by(Caller::OperatorKey)] {
            assert_eq!(refused(&rule, true, &caller), None);
        }
        assert!(refused(&rule, true, &integration(READ)).is_some());
        assert!(refused(&rule, true, &account(Role::Viewer)).is_some());
        assert_eq!(refused(&rule, false, &account(Role::Viewer)), None);
        let free = AccessRule::anyone().integration(READ).viewers_too();
        assert_eq!(refused(&free, true, &integration(READ)), None);
        assert_eq!(refused(&free, true, &account(Role::Viewer)), None);
        let nobody_asks = AccessRule::anyone().credential(CredentialNeed::None);
        assert_eq!(refused(&nobody_asks, true, &integration(READ)), None);
    }
}

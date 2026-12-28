// SPDX-License-Identifier: Apache-2.0
//! Who may call the operations of research, the accounts of its suppliers, the saved views and the month's use: every
//! kind of caller against each of them, asked as the guard asks before a request. The table is written by hand, from
//! what the old API let people do, so a rule that changes by mistake shows here with the caller it concerns.
//!
//! That nobody reaches the records of another workspace needs a database, so the tests of each module ask it.
#![cfg(all(
    feature = "connections",
    feature = "reports",
    feature = "research",
    feature = "usage"
))]

use std::collections::{BTreeMap, BTreeSet};

use axum::http::Method;
use ever_pinler_api::compose;
use ever_pinler_auth::{Grants, Permits};
use ever_pinler_core::access::{AccessRule, ScopeDecl};
use ever_pinler_core::id::{KeyId, PersonId};
use ever_pinler_core::name::{LinkKind, ScopeName};
use ever_pinler_core::principal::{Caller, Person, Principal, Role};
use ever_pinler_http::Operations;
use ever_pinler_test_utils::{old_operations, operator_of, two_workspaces};
use uuid::Uuid;

/// Everybody who may call: people by their role, a visitor without an account, keys by their scope, the key of the
/// operator, and the roles of the public demo.
const EVERYBODY: [&str; 8] = [
    "owner",
    "editor",
    "viewer",
    "visitor",
    "reading key",
    "research key",
    "operator",
    "demo",
];

/// What only reads, for a key too.
const READS: [&str; 15] = [
    "compareAnswerCohorts",
    "compareRuns",
    "getDashboard",
    "getRun",
    "getSavedView",
    "listActions",
    "listBriefs",
    "listEstimates",
    "listProviders",
    "listResearchPacks",
    "listRuns",
    "listSavedViews",
    "listWatch",
    "prepareKeywordRankWatch",
    "previewResearchPack",
];

/// What only people and the operator read.
const READS_OF_PEOPLE: [&str; 3] = ["getProviderSettings", "listSchedules", "tenantUsage"];

/// What may cost something, or works on what was found.
const RESEARCHES: [&str; 4] = ["createBrief", "estimateCost", "runWatch", "startRun"];

/// What a person keeps or decides.
const DECIDES: [&str; 6] = [
    "applyResearchPack",
    "createSavedView",
    "saveKeywordRankWatch",
    "saveWatch",
    "updateAction",
    "updateSavedView",
];

/// What goes on without the person, so it needs an account.
const SCHEDULES: [&str; 3] = ["createSchedule", "scheduleWatch", "updateSchedule"];

/// What concerns the accounts of the workspace with its suppliers.
const ACCOUNTS: [&str; 3] = [
    "checkProvider",
    "disconnectProvider",
    "patchProviderSettings",
];

/// The sign-in with Google and the properties behind it, which this build does not have yet.
const NOT_BUILT: [&str; 3] = [
    "completeProviderOAuth",
    "listReportingProperties",
    "startProviderOAuth",
];

type Table = BTreeMap<String, BTreeSet<&'static str>>;

/// Who may call each operation.
fn agreed() -> Table {
    let without = |refused: &[&str]| -> BTreeSet<&'static str> {
        let let_in = EVERYBODY.into_iter().filter(|who| !refused.contains(who));
        let_in.collect()
    };
    let keys = ["reading key", "research key"];
    let rows: [(&[&str], BTreeSet<&str>); 7] = [
        (&READS, without(&[])),
        (&READS_OF_PEOPLE, without(&keys)),
        // Asking for a price is a question, but only of somebody who could start the run.
        (&["priceResearch"], without(&["viewer"])),
        (&RESEARCHES, without(&["viewer", "reading key"])),
        (&DECIDES, without(&["viewer", keys[0], keys[1]])),
        (
            &SCHEDULES,
            without(&["viewer", "visitor", keys[0], keys[1]]),
        ),
        (&ACCOUNTS, BTreeSet::from(["owner", "operator"])),
    ];
    let named = rows.into_iter().flat_map(|(operations, let_in)| {
        let rows = operations.iter();
        rows.map(move |operation| ((*operation).to_owned(), let_in.clone()))
    });
    named.collect()
}

fn person(role: Role) -> Person {
    let [acme, _] = two_workspaces();
    Person {
        id: PersonId(Uuid::from_u128(9)),
        own_workspace: acme.id,
        role,
    }
}

fn caller(who: &str) -> Principal {
    let key = |scope: &'static str| Caller::IntegrationKey {
        id: KeyId(Uuid::from_u128(7)),
        scopes: BTreeSet::from([ScopeName::from_static(scope)]),
    };
    let caller = match who {
        "owner" => Caller::Account(person(Role::Owner)),
        "editor" => Caller::Account(person(Role::Editor)),
        "viewer" => Caller::Account(person(Role::Viewer)),
        "visitor" => Caller::Visitor {
            person: person(Role::Owner),
            expires_at: None,
        },
        "reading key" => key("read"),
        "research key" => key("research"),
        "demo" => Caller::DemoRole {
            id: "founder".to_owned(),
        },
        "link" => Caller::PublicLink {
            kind: LinkKind::from_static("report"),
            record: Uuid::from_u128(4),
        },
        _ => Caller::OperatorKey,
    };
    let [acme, _] = two_workspaces();
    Principal {
        caller,
        ..operator_of(&acme)
    }
}

fn permits(demo: bool) -> Permits {
    let scope = |name: &'static str, includes: Vec<ScopeName>| ScopeDecl {
        name: ScopeName::from_static(name),
        title: name.to_owned(),
        includes,
    };
    let read = ScopeName::from_static("read");
    let scopes = vec![scope("read", Vec::new()), scope("research", vec![read])];
    Permits::new(Grants::new(scopes, Vec::new()), demo)
}

fn may_call(who: &str, method: &Method, rule: &AccessRule) -> bool {
    let changes = *method != Method::GET;
    let answer = permits(who == "demo").may_call(rule, changes, Some(&caller(who)));
    answer.is_ok()
}

/// The method and the rule of every operation of this build that the table names.
fn declared() -> BTreeMap<String, (Method, AccessRule)> {
    let registry = compose();
    let named = agreed();
    let mut found = BTreeMap::new();
    for module in registry.modules() {
        let (_, document, _) = module.router().into_parts();
        for one in Operations::of(&document, None).iter() {
            if named.contains_key(&one.id) {
                let rule = one.policy.access.clone();
                found.insert(one.id.clone(), (one.method.clone(), rule));
            }
        }
    }
    found
}

/// Who may call each of these operations, asked of the server.
fn table_of(declared: &BTreeMap<String, (Method, AccessRule)>) -> Table {
    let asked = declared.iter().map(|(id, (method, rule))| {
        let let_in = EVERYBODY.into_iter();
        let let_in = let_in.filter(|who| may_call(who, method, rule));
        (id.clone(), let_in.collect())
    });
    asked.collect()
}

#[test]
fn everybody_may_do_what_the_table_says_and_nothing_else() {
    assert_eq!(table_of(&declared()), agreed());
}

#[test]
fn nobody_comes_in_without_a_credential_or_with_the_link_of_one_record() {
    for (id, (method, rule)) in declared() {
        let changes = method != Method::GET;
        let nobody = permits(false).may_call(&rule, changes, None);
        assert_eq!(nobody.expect_err("a refusal").status, 401, "{id}");
        assert!(!may_call("link", &method, &rule), "{id}");
    }
}

#[test]
fn the_table_leaves_no_old_operation_out() {
    let named: BTreeSet<String> = agreed().into_keys().collect();
    let old = old_operations("024").into_iter().map(|one| one.id);
    let missing: Vec<String> = old.filter(|id| !named.contains(id)).collect();
    let mut expected = NOT_BUILT.map(str::to_owned);
    expected.sort();
    let mut missing = missing;
    missing.sort();
    assert_eq!(missing, expected);
}

/// Each planted mistake is one a person could make, and the table names the operation and the callers.
#[test]
fn a_rule_that_is_wrong_shows() {
    let plant = |id: &str, rule: AccessRule| {
        let mut wrong = declared();
        wrong.get_mut(id).expect("in the table").1 = rule;
        let asked = table_of(&wrong);
        let mut differs = agreed().into_iter();
        let (operation, before) = differs
            .find(|(operation, let_in)| asked.get(operation) != Some(let_in))
            .expect("a difference");
        assert_eq!(operation, id);
        let after = &asked[id];
        let changed: Vec<&str> = before.symmetric_difference(after).copied().collect();
        changed
    };
    let read = ScopeName::from_static("read");
    let signed_in = AccessRule::signed_in;
    assert_eq!(plant("createSchedule", signed_in()), ["visitor"]);
    assert_eq!(
        plant("listSchedules", signed_in().integration(read.clone())),
        ["reading key", "research key"]
    );
    assert_eq!(
        plant("startRun", signed_in().integration(read)),
        ["reading key"]
    );
    assert_eq!(plant("updateAction", signed_in().viewers_too()), ["viewer"]);
    assert_eq!(
        plant("patchProviderSettings", AccessRule::owners()),
        ["demo", "visitor"]
    );
}

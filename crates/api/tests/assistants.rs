// SPDX-License-Identifier: Apache-2.0
//! What the access rules of this build say to an assistant, by whom it works for.
//!
//! No request asks this. The answer comes from the rule of an operation and the role somebody has at this moment, so a
//! run can be asked about every operation before it starts. What only a person does is refused by the mark of the
//! operation, and no name and no note of a tool may say so without that mark.
#![expect(
    clippy::expect_used,
    reason = "a test stops at the first thing that is not as it set it up"
)]

use std::collections::BTreeSet;

use axum::http::Method;
use ever_pinler_api::{compose, document};
use ever_pinler_auth::{Grants, Permits};
use ever_pinler_core::access::{AccessRule, Audience, CredentialNeed};
use ever_pinler_core::id::{AssistantRunId, PersonId, WorkspaceId};
use ever_pinler_core::name::WorkspaceName;
use ever_pinler_core::principal::{Caller, Person, Principal, Role, WorksFor};
use ever_pinler_core::principal::{Workspace, WorkspaceKind};
use ever_pinler_http::{OperationPolicy, each_operation, policy_of};
use ever_pinler_plugin_api::tool::ToolPolicy;
use uuid::Uuid;

/// The table. A line is one rule that operations of the build have, so a rule nobody had before is looked at once.
const TABLE: &str = include_str!("assistants.txt");
const HEAD: &str =
    "operation | who | also | owner | editor | viewer | without an account | local owner";

/// The words in the name of an operation or of its tool that say what comes of it: a decision, something that goes out,
/// somebody who gets in, something gone for good, or spending that goes on.
const WORDS_OF_A_PERSON: [&str; 13] = [
    "approve", "decide", "delete", "enable", "invite", "issue", "publish", "release", "resume",
    "send", "share", "sign", "unblock",
];
/// The changes that have such a word in their name, or no tool, and that an assistant may ask for all the same: each
/// group with its reason.
const NOT_A_PERSONS: [(&str, &[&str]); 11] = [
    (
        "The release is the text. It is a draft until a person approves it, a changed one has to be approved again, and one in the archive comes back as it was.",
        &[
            "archivePressRelease",
            "createPressRelease",
            "restorePressRelease",
            "updatePressRelease",
        ],
    ),
    (
        "It is a conversation the assistant began itself. A step that needs a person waits there for one.",
        &["deleteChat", "sendChatMessage"],
    ),
    (
        "What goes is a copy of a public site, and the next crawl reads it again.",
        &["deleteCrawl"],
    ),
    (
        "It goes on with a crawl of a fixed size, which calls no supplier.",
        &["resumeCrawl"],
    ),
    (
        "A template that was approved or sent stays. What goes is a draft that nobody got.",
        &["deleteTemplate"],
    ),
    (
        "It takes a copy of a letter out of Pinler. The letter itself stays in the mailbox, and nobody is told anything.",
        &["deleteOutreachReply"],
    ),
    (
        "It asks another project for its figures. That project decides what this one may read.",
        &["issueAgencyInvitation"],
    ),
    (
        "It closes a link. Nobody reads more afterwards than before.",
        &["revokeAgencyShare", "revokeSubmissionReportShare"],
    ),
    (
        "It moves rows from one list of the project to another, and nothing leaves it.",
        &["sendSearchOpportunities"],
    ),
    (
        "It asks for a password, a link in a mail or the session of a browser, and a run holds none of them. The rule asks for no credential, so no assistant is anybody here.",
        &[
            "connectBrowserProvider",
            "disconnectBrowserProvider",
            "endBrowserSession",
            "finishBrowserPasswordReset",
            "issueAccountIntegrationKey",
            "registerBrowserAccount",
            "requestBrowserPasswordReset",
            "requestEmailSignIn",
            "revokeAccountIntegrationKey",
            "setAccountIntegrationKeyApproval",
            "signInPassword",
            "startAnonymousWorkspace",
            "startBrowserProvider",
        ],
    ),
    (
        "It changes nothing for anybody: it reads what a link offers, or keeps where a panel stands on a screen.",
        &["keepChatPanel", "previewWorkspaceInvitation"],
    ),
];
/// What the guard let an assistant do once: decisions that only the note of their tool named, and what has no tool or no
/// such word in its name.
const ONCE_FORGOTTEN: [&str; 23] = [
    "acceptWorkspaceInvitation",
    "approveAgencySource",
    "approveCampaignTargets",
    "approvePressRelease",
    "approveSubmission",
    "changeWorkspaceMemberRole",
    "decideCampaignTarget",
    "decideChatStep",
    "deleteVisibility",
    "enableListingBadge",
    "inviteToWorkspace",
    "issueAgencyShare",
    "recordPitchSent",
    "recordSubmissionResult",
    "removeWorkspaceMember",
    "resumeVisibility",
    "revokeWorkspaceInvitation",
    "saveModelChoices",
    "saveVisibilityEngines",
    "saveVisibilitySettings",
    "sendSubmission",
    "setToolBudget",
    "shareSubmissionReport",
];

fn person(role: Role) -> Person {
    Person {
        id: PersonId(Uuid::from_u128(1)),
        own_workspace: WorkspaceId(Uuid::from_u128(2)),
        role,
    }
}

/// Everybody an assistant can work for, in the order of the table.
fn everybody() -> [WorksFor; 5] {
    [
        WorksFor::Account(person(Role::Owner)),
        WorksFor::Account(person(Role::Editor)),
        WorksFor::Account(person(Role::Viewer)),
        WorksFor::Visitor(person(Role::Owner)),
        WorksFor::LocalOwner,
    ]
}

fn assistant_of(works_for: WorksFor) -> Principal {
    Principal {
        workspace: Workspace {
            id: WorkspaceId(Uuid::from_u128(3)),
            name: WorkspaceName::from_static("acme"),
            kind: WorkspaceKind::Team,
        },
        caller: Caller::Assistant {
            assistant: None,
            run: AssistantRunId(Uuid::from_u128(4)),
            works_for,
        },
    }
}

/// Who may call it, and what else the rule asks.
fn in_words(rule: &AccessRule) -> (String, String) {
    let who = match (&rule.credential, rule.audience) {
        (CredentialNeed::None, _) => "everybody".to_owned(),
        (CredentialNeed::PublicLink(kind), _) => format!("a link: {kind}"),
        (CredentialNeed::Optional, _) => "everybody, or a member".to_owned(),
        (CredentialNeed::Required, Audience::Members) => "members".to_owned(),
        (CredentialNeed::Required, Audience::Owners) => "owners".to_owned(),
        (CredentialNeed::Required, Audience::Operators) => "operators".to_owned(),
    };
    let permission = rule.permission.as_ref().map(ToString::to_string);
    let also = [
        rule.open_to_viewers.then(|| "open to viewers".to_owned()),
        rule.account_required
            .as_ref()
            .map(|_| "needs an account".to_owned()),
        permission.map(|name| format!("needs {name}")),
        rule.approves.as_ref().map(|_| "records a yes".to_owned()),
        rule.decided_at
            .as_ref()
            .map(|_| "a person decides".to_owned()),
    ];
    let also: Vec<String> = also.into_iter().flatten().collect();
    (who, also.join(", "))
}

/// The rules of the build, and each operation by its id: whether it changes something, and its policy.
fn this_build() -> (Permits, Vec<(String, bool, OperationPolicy)>) {
    let registry = compose();
    let modules = || registry.modules().iter();
    let grants = Grants::new(
        modules().flat_map(|module| module.scopes()).collect(),
        modules().flat_map(|module| module.permissions()).collect(),
    );
    let build = document(modules().map(AsRef::as_ref)).expect("a document");
    let operations = each_operation(&build).map(|(method, _, operation)| {
        let id = operation.operation_id.clone().expect("an id");
        let changes = ![Method::GET, Method::HEAD].contains(&method);
        (id, changes, policy_of(operation).expect("a policy"))
    });
    (Permits::new(grants, false), operations.collect())
}

/// Whether the name of an operation (`approvePitch`) or of a tool (`approve_pitch`) has one of these words.
fn sounds_like_a_persons(name: &str) -> bool {
    let mut words = vec![String::new()];
    for letter in name.chars() {
        if letter == '_' || letter.is_ascii_uppercase() {
            words.push(String::new());
        }
        if let Some(word) = words.last_mut().filter(|_| letter != '_') {
            word.push(letter.to_ascii_lowercase());
        }
    }
    words
        .iter()
        .any(|word| WORDS_OF_A_PERSON.contains(&word.as_str()))
}

#[test]
fn no_assistant_does_what_a_name_a_note_or_the_missing_tool_gives_to_a_person() {
    let (permits, operations) = this_build();
    let owner = assistant_of(WorksFor::Account(person(Role::Owner)));
    let mut refused = BTreeSet::new();
    let mut open = BTreeSet::new();
    for (id, _, policy) in operations.iter().filter(|(_, changes, _)| *changes) {
        let answer = permits.may_call(&policy.access, true, Some(&owner));
        let code = answer.map_or_else(|problem| problem.code.to_string(), |()| "yes".to_owned());
        if code == "needs_person" {
            refused.insert(id.as_str());
            continue;
        }
        let note = match &policy.tool {
            ToolPolicy::Tool(note) => Some(note),
            ToolPolicy::Exempt { .. } => None,
        };
        let names = [Some(id.as_str()), note.map(|note| note.name.as_str())];
        let says_so = note.is_some_and(|note| note.decision.is_some());
        if !says_so && note.is_some() && !names.into_iter().flatten().any(sounds_like_a_persons) {
            continue;
        }
        let is_known = NOT_A_PERSONS
            .iter()
            .any(|(_, ids)| ids.contains(&id.as_str()));
        assert!(
            !says_so && is_known,
            "{id} is a person's by its name, its note or because it has no tool, and the guard answers {code}. Name the \
             page where they do it with `a_person_decides_at`, or say in NOT_A_PERSONS why an assistant may"
        );
        open.insert(id.as_str());
    }
    let known = NOT_A_PERSONS.iter().flat_map(|(reason, ids)| {
        assert!(reason.len() > 40, "{ids:?} need a reason");
        ids.iter().copied()
    });
    assert_eq!(
        open,
        known.collect::<BTreeSet<_>>(),
        "a reason nobody needs any more"
    );
    for id in ONCE_FORGOTTEN {
        assert!(refused.contains(id), "{id} is refused");
    }
}

/// The rule asks the audience and no list, so this holds for the operation somebody adds tomorrow as well.
#[test]
fn what_only_owners_change_is_refused_to_an_assistant_of_an_owner() {
    let (permits, operations) = this_build();
    let mut looked_at = 0;
    for (id, _, policy) in operations.iter().filter(|(_, changes, _)| *changes) {
        if policy.access.audience == Audience::Members {
            continue;
        }
        looked_at += 1;
        for works_for in [WorksFor::Account(person(Role::Owner)), WorksFor::LocalOwner] {
            let answer = permits.may_call(&policy.access, true, Some(&assistant_of(works_for)));
            let code = answer.map_err(|problem| problem.code.to_string());
            assert_eq!(code, Err("needs_person".to_owned()), "{id}");
        }
        let an_owner = Principal {
            caller: Caller::Account(person(Role::Owner)),
            ..assistant_of(WorksFor::LocalOwner)
        };
        let answer = permits.may_call(&policy.access, true, Some(&an_owner));
        assert_eq!(answer, Ok(()), "{id}: the owner does it themselves");
    }
    assert!(looked_at > 20, "{looked_at}");
}

#[test]
fn every_rule_of_this_build_is_decided_for_an_assistant_by_whom_it_works_for() {
    let (permits, operations) = this_build();
    let mut lines = BTreeSet::new();
    for (_, changes, policy) in operations {
        let rule = policy.access;
        let (who, also) = in_words(&rule);
        let decided = everybody().map(|works_for| {
            let assistant = assistant_of(works_for);
            let answer = permits.may_call(&rule, changes, Some(&assistant));
            answer.map_or_else(|problem| problem.code.to_string(), |()| "yes".to_owned())
        });
        let kind = if changes { "changes" } else { "reads" };
        lines.insert(format!("{kind} | {who} | {also} | {}", decided.join(" | ")));
    }
    let mut table = format!("{HEAD}\n");
    for line in &lines {
        table.push_str(line);
        table.push('\n');
    }
    assert!(
        table == TABLE.replace("\r\n", "\n"),
        "the rules of the build changed. Read each new line, and store this in crates/api/tests/assistants.txt:\n{table}"
    );
}

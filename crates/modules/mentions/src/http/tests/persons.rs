// SPDX-License-Identifier: Apache-2.0
//! Only a person gives the word of a person: they approve a text, and take a site off the list of sites never to approach.

use std::collections::BTreeSet;

use axum::http::{HeaderValue, Method, Request, header};
use ever_pinler_auth::Grants;
use ever_pinler_core::access::APPROVE;
use ever_pinler_core::id::{AssistantRunId, KeyId, PersonId};
use ever_pinler_core::name::LinkKind;
use ever_pinler_core::principal::{Caller, Person, Principal, Role, WorksFor};
use ever_pinler_http::{AppAddress, FromBrowser, ThroughTool};
use ever_pinler_test_utils::CountedIds;
use serde_json::{Value, json};

use super::pitches::{BODY, LISTED, id_of, prepare, sender, sites, write};
use super::world::World;
use super::{read, request};
use crate::MentionsModule;
use crate::tables::kinds::ProspectState;

const BLOCKED: &str = "outreach/blocked-domains";
const UNBLOCK: &str = "outreach/blocked-domains/unblock";

/// How a request arrives.
#[derive(Debug, Clone, Copy, Default)]
struct Way {
    from_a_page: bool,
    through_a_tool: bool,
}

const PLAIN: Way = Way {
    from_a_page: false,
    through_a_tool: false,
};
const PAGE: Way = Way {
    from_a_page: true,
    ..PLAIN
};
const TOOL: Way = Way {
    through_a_tool: true,
    ..PLAIN
};
const TOOL_ON_A_PAGE: Way = Way {
    from_a_page: true,
    through_a_tool: true,
};

fn person() -> Person {
    Person {
        id: PersonId(CountedIds::nth(0x7E)),
        own_workspace: World::owner().workspace.id,
        role: Role::Owner,
    }
}

/// Everybody who has a session of their own. Their yes in the chat arrives through a tool, with their session.
fn persons() -> [Caller; 4] {
    [
        Caller::LocalOwner,
        Caller::Account(person()),
        Caller::Visitor {
            person: person(),
            expires_at: None,
        },
        Caller::DemoRole {
            id: "founder".to_owned(),
        },
    ]
}

/// Every caller and way that is the word of a person.
fn of_a_person() -> Vec<(Caller, Way)> {
    let mut allowed = vec![(Caller::OperatorKey, PAGE)];
    for caller in persons() {
        allowed.extend([PLAIN, PAGE, TOOL].map(|way| (caller.clone(), way)));
    }
    allowed
}

/// Every caller that is no person, each way it can take, and what it is refused with. A key reaches nothing of mentions,
/// also when an owner gave it the right to approve.
fn programs() -> Vec<(Caller, Way, (u16, &'static str))> {
    let key = Caller::IntegrationKey {
        id: KeyId(CountedIds::nth(0x4E)),
        scopes: BTreeSet::from([APPROVE]),
    };
    let link = Caller::PublicLink {
        kind: LinkKind::from_static("badge"),
        record: CountedIds::nth(0x5E),
    };
    let assistant = Caller::Assistant {
        assistant: None,
        run: AssistantRunId(CountedIds::nth(0x6E)),
        works_for: WorksFor::LocalOwner,
    };
    let mut programs: Vec<_> = [PLAIN, TOOL, TOOL_ON_A_PAGE]
        .map(|way| (Caller::OperatorKey, way, (403, "needs_person")))
        .into();
    let others = [
        (key, (403, "key_not_allowed")),
        (link, (401, "credential_required")),
        (assistant, (403, "needs_person")),
    ];
    for (caller, refusal) in others {
        let ways = [PLAIN, PAGE, TOOL, TOOL_ON_A_PAGE];
        programs.extend(ways.map(|way| (caller.clone(), way, refusal)));
    }
    programs
}

async fn asks(world: &World, caller: &Caller, way: Way, asked: &(String, Value)) -> (u16, Value) {
    let (path, body) = asked;
    let path = format!("/v1/projects/{}/{path}", World::project().uuid());
    let request = request(Method::POST, &path, Some(body.to_string()));
    let (mut parts, body) = request.into_parts();
    if way.from_a_page {
        // The page and the server have one address, so a change is not one another site asks for.
        let own = [
            (header::HOST, "app.example.com"),
            (header::ORIGIN, "https://app.example.com"),
        ];
        let own = own.map(|(name, value)| (name, HeaderValue::from_static(value)));
        parts.headers.extend(own);
        FromBrowser::mark(&mut parts, &AppAddress::default());
    }
    if way.through_a_tool {
        parts.extensions.insert(ThroughTool);
    }
    let caller = Principal {
        workspace: World::owner().workspace,
        caller: caller.clone(),
    };
    let request = Request::from_parts(parts, body);
    let host = world.host();
    let answer = host.send_guarded(&MentionsModule, Grants::default(), Some(&caller), request);
    let (status, answer) = read(answer.await).await;
    (status.as_u16(), answer)
}

/// Every program is refused, whatever way it takes, and one that lacks only a person reads where that person does it.
async fn refuses_programs(world: &World, asked: &(String, Value)) {
    let page = format!("/projects/{}/mentions", World::project().uuid());
    let needs_person = (&json!("A person approves this."), &json!(page));
    for (caller, way, (status, code)) in programs() {
        let (refused, answer) = asks(world, &caller, way, asked).await;
        let told = (refused, &answer["code"]);
        assert_eq!(
            told,
            (status, &json!(code)),
            "{}: {caller:?}, {way:?}",
            asked.0
        );
        if code == "needs_person" {
            assert_eq!((&answer["message"], &answer["approveAt"]), needs_person);
        }
    }
}

/// The pitch as a draft again, with the text it had. A change takes the approval away.
async fn drafted_again(world: &World, path: &str) -> Value {
    let now = world.get(path).await;
    let changed = write(world, &now, "Another text.").await;
    write(world, &changed, BODY).await
}

#[tokio::test]
async fn only_a_person_approves_a_pitch() {
    let mut world = sites().await;
    sender(&world).await;
    let page = world.page(LISTED, ProspectState::Shortlisted).await;
    let pitch = prepare(&world, &page).await;
    let pitch = write(&world, &pitch, BODY).await;
    let id = id_of(&pitch).to_owned();
    let hash = pitch["contentHash"].clone();
    let one = (
        format!("pitches/{id}/approve"),
        json!({ "contentHash": hash }),
    );
    let entry = json!({ "pitchId": id, "contentHash": hash });
    let several = ("pitches/approve".to_owned(), json!({ "pitches": [entry] }));
    for asked in [&one, &several] {
        refuses_programs(&world, asked).await;
    }
    let path = format!("pitches/{id}");
    let still = world.get(&path).await;
    assert_eq!(
        (&still["state"], &still["approvedAt"]),
        (&json!("draft"), &Value::Null)
    );

    for asked in [&one, &several] {
        for (caller, way) in of_a_person() {
            let draft = drafted_again(&world, &path).await;
            assert_eq!(
                (&draft["state"], &draft["contentHash"]),
                (&json!("draft"), &hash)
            );
            let (status, answer) = asks(&world, &caller, way, asked).await;
            assert_eq!(status, 200, "{caller:?}, {way:?}: {answer}");
            let approved = world.get(&path).await;
            assert_eq!(approved["state"], "approved", "{caller:?}, {way:?}");
        }
    }
}

#[tokio::test]
async fn only_a_person_unblocks_a_site_and_any_program_blocks_one() {
    let world = World::new().await;
    let site = json!({ "domains": ["example.org"] });
    let block = (BLOCKED.to_owned(), site.clone());
    let unblock = (UNBLOCK.to_owned(), site.clone());
    let (status, answer) = asks(&world, &Caller::OperatorKey, TOOL, &block).await;
    assert_eq!(status, 200, "{answer}");
    refuses_programs(&world, &unblock).await;
    assert_eq!(world.get(BLOCKED).await, site);

    for (caller, way) in of_a_person() {
        world.post(BLOCKED, site.clone()).await;
        let (status, answer) = asks(&world, &caller, way, &unblock).await;
        let expected = (200, json!({ "domains": [] }));
        assert_eq!((status, answer), expected, "{caller:?}, {way:?}");
    }
}

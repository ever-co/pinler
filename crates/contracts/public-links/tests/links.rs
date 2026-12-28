// SPDX-License-Identifier: Apache-2.0
//! The fake opens what it handed out, and nothing else.

use ever_pinler_core::contract::{Call, Nothing};
use ever_pinler_core::id::{CallId, WorkspaceId};
use ever_pinler_core::name::{LinkKind, WorkspaceName};
use ever_pinler_core::principal::{Workspace, WorkspaceKind};
use ever_pinler_public_links_api::testing::FakeLinks;
use ever_pinler_public_links_api::{LinkAsked, LinkValue, Linked, PublicLinks};
use time::OffsetDateTime;
use uuid::Uuid;

const REPORT: LinkKind = LinkKind::from_static("project-report");
const SENTENCE: &str = "Shared report not found.";

fn call() -> Call {
    Call::new(CallId(Uuid::nil()), OffsetDateTime::UNIX_EPOCH)
}

fn asked(kind: LinkKind, value: &str) -> LinkAsked {
    LinkAsked {
        kind,
        value: LinkValue::new(value),
    }
}

#[tokio::test]
async fn a_link_opens_its_one_record_until_it_ends() {
    let links = FakeLinks::new(REPORT, SENTENCE);
    let linked = Linked {
        workspace: Workspace {
            id: WorkspaceId(Uuid::from_u128(1)),
            name: WorkspaceName::from_static("acme"),
            kind: WorkspaceKind::Team,
        },
        record: Uuid::from_u128(2),
    };
    links.hand_out("made-up-link-of-the-tests", linked.clone());
    let kinds = links.kinds(&call(), Nothing {}).await;
    assert_eq!(kinds.expect("an answer"), vec![REPORT]);
    let opened = links
        .open(&call(), asked(REPORT, "made-up-link-of-the-tests"))
        .await;
    assert_eq!(opened.expect("an answer"), Ok(linked));
    let other = LinkKind::from_static("listing-badge");
    for wrong in [
        asked(REPORT, "another"),
        asked(other, "made-up-link-of-the-tests"),
    ] {
        let refused = links.open(&call(), wrong).await.expect("an answer");
        let refused = refused.expect_err("nothing opened");
        assert_eq!((refused.status, refused.message.as_str()), (404, SENTENCE));
    }
    links.end("made-up-link-of-the-tests");
    let ended = links
        .open(&call(), asked(REPORT, "made-up-link-of-the-tests"))
        .await;
    assert!(ended.expect("an answer").is_err());
}

#[test]
fn the_value_of_a_link_is_never_printed() {
    let value = LinkValue::new("made-up-link-of-the-tests");
    assert_eq!(format!("{value:?}"), "LinkValue(..)");
    assert!(!format!("{:?}", asked(REPORT, "made-up-link-of-the-tests")).contains("made-up"));
}

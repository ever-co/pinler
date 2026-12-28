// SPDX-License-Identifier: Apache-2.0
//! Two people beside each other, one person of two, and two again.

use ever_pinler_core::actor::Actor;
use ever_pinler_core::id::AssistantRunId;
use ever_pinler_core::principal::WorksFor;
use ever_pinler_delivery_api::testing::FakeDelivery;
use ever_pinler_delivery_api::{AddEntry, DeliverySuppression, EntryFor, EntryReason, Level};
use ever_pinler_test_utils::{Transactions as _, call_in, two_workspaces};

use super::*;
use crate::same::preview::{EARLIER_ONE, NOT_UNDONE};

const NOW: &str = "2026-03-02T09:00:00.000Z";

impl Server {
    async fn preview(&self, stays: &Value, goes: &Value) -> (StatusCode, Value) {
        let two = json!({ "stays": id_of(stays), "goes": id_of(goes) });
        self.post(&of(BOATS, "/merge/preview"), two).await
    }

    async fn merge(&self, stays: &Value, goes: &Value, takes: &[&str]) -> (StatusCode, Value) {
        let two = json!({ "stays": id_of(stays), "goes": id_of(goes), "takes": takes });
        self.post(&of(BOATS, "/merge"), two).await
    }

    async fn undo(&self, merge: &str) -> (StatusCode, Value) {
        let path = of(BOATS, &format!("/merges/{merge}/undo"));
        self.ask(&editor(), Method::POST, &path, None).await
    }

    async fn two(&self) -> [Value; 2] {
        let mut ada = a_customer("ada@example.com");
        ada["firstName"] = json!("Ada");
        ada["country"] = json!("PT");
        let ada = self.add(BOATS, ada).await;
        self.later(Duration::HOUR);
        let mut augusta = a_customer("augusta@example.org");
        augusta["firstName"] = json!("Augusta");
        augusta["country"] = json!("PT");
        augusta["phone"] = json!("555 0100");
        [ada, self.add(BOATS, augusta).await]
    }
}

/// Each line without its values: what it is, whether the other value would stand, and why.
fn lines(preview: &Value) -> Vec<(&str, bool, &str)> {
    let lines = preview["lines"].as_array().expect("lines").iter();
    let lines = lines.map(|line| {
        (
            line["what"].as_str().expect("a name"),
            line["takes"].as_bool().expect("a choice"),
            line["why"].as_str().expect("a reason"),
        )
    });
    lines.collect()
}

#[tokio::test]
async fn two_are_shown_beside_each_other_and_made_one_and_two_again() {
    let server = server().await;
    let [ada, augusta] = server.two().await;
    let (status, preview) = server.preview(&ada, &augusta).await;
    assert_eq!(status, StatusCode::OK, "{preview}");
    assert_eq!(
        (&preview["stays"], &preview["goes"]),
        (&ada["person"], &augusta["person"])
    );
    let mut shown = lines(&preview);
    assert_eq!(
        shown[0],
        ("address", true, "newer"),
        "the address comes first"
    );
    shown.sort_unstable();
    assert_eq!(
        shown,
        [
            ("address", true, "newer"),
            ("people.country", false, "same"),
            ("people.first-name", true, "newer"),
            ("people.phone", true, "only-one"),
        ]
    );
    let first_name = preview["lines"].as_array().expect("lines").iter();
    let mut first_name = first_name.filter(|line| line["what"] == "people.first-name");
    let first_name = first_name.next().expect("a line");
    assert_eq!(
        first_name["stays"],
        json!({ "value": "Ada", "seenAt": NOW })
    );
    assert_eq!(first_name["goes"]["value"], "Augusta");
    assert_eq!(
        (&preview["staysBlocked"], &preview["goesBlocked"]),
        (&Value::Null, &Value::Null)
    );
    // What is not shown any more is named before anybody presses, and so is what no undo brings back.
    let lost = preview["lost"].as_array().expect("a list").iter();
    let mut lost: Vec<_> = lost
        .map(|one| (one["what"].as_str(), one["value"].as_str()))
        .collect();
    lost.sort_unstable();
    let expected = [("address", "ada@example.com"), ("people.first-name", "Ada")];
    assert_eq!(
        lost,
        expected.map(|(what, value)| (Some(what), Some(value)))
    );
    assert_eq!(preview["notUndone"], json!(NOT_UNDONE));
    // Looking changes nothing.
    assert_eq!(server.get(&of(BOATS, "/merges")).await, json!([]));

    let (status, merged) = server.merge(&ada, &augusta, &["address"]).await;
    assert_eq!(status, StatusCode::OK, "{merged}");
    let person = &merged["person"];
    assert_eq!(
        (
            &person["id"],
            &person["address"],
            &person["firstName"],
            &person["phone"]
        ),
        (
            &ada["person"]["id"],
            &json!("augusta@example.org"),
            &json!("Ada"),
            &json!("555 0100")
        )
    );
    let after = server.get(&of(BOATS, "/merges")).await;
    assert_eq!(after, json!([merged["merge"]]));
    let merge = &after[0];
    assert_eq!(merge["at"], "2026-03-02T10:00:00.000Z");
    assert_eq!(merge["canUndoUntil"], "2026-04-01T10:00:00.000Z");
    assert_eq!(
        (&merge["undoneAt"], &merge["undoneBy"]),
        (&Value::Null, &Value::Null)
    );
    assert_eq!(merge["goes"]["id"], augusta["person"]["id"]);
    let mia = server.add(BOATS, a_customer("mia@example.com")).await;
    let (_, next) = server.preview(&mia, &ada).await;
    let sentences = next["notUndone"].as_array().expect("a list");
    assert_eq!(sentences.last(), Some(&json!(EARLIER_ONE)));
    // Whoever opens the one who went sees the one who stayed.
    let path = of(BOATS, &format!("/{}", id_of(&augusta)));
    assert_eq!(server.get(&path).await["person"]["id"], ada["person"]["id"]);

    let id = merge["id"].as_str().expect("an id");
    for _ in 0..2 {
        let (status, undone) = server.undo(id).await;
        assert_eq!(status, StatusCode::OK, "{undone}");
        assert_eq!(undone["undoneAt"], "2026-03-02T10:00:00.000Z");
        assert_eq!(undone["undoneBy"], undone["by"]);
        assert_eq!(undone["canUndoUntil"], Value::Null);
    }
    for person in [&ada, &augusta] {
        let path = of(BOATS, &format!("/{}", id_of(person)));
        let mut again = server.get(&path).await["person"].take();
        // It was changed: the night compares them once more.
        assert_eq!(again["changedAt"], "2026-03-02T10:00:00.000Z");
        again["changedAt"] = person["person"]["changedAt"].clone();
        assert_eq!(again, person["person"]);
    }
}

/// Whoever says yes to a choice of their own reads what is lost by it, and not what would be lost without it.
#[tokio::test]
async fn a_choice_is_shown_as_it_would_come_out() {
    let server = server().await;
    let [ada, augusta] = server.two().await;
    let input = json!({
        "stays": id_of(&ada),
        "goes": id_of(&augusta),
        "takes": ["people.first-name", "people.country"],
    });
    let (status, preview) = server
        .post(&of(BOATS, "/merge/preview"), input.clone())
        .await;
    assert_eq!(status, StatusCode::OK, "{preview}");
    let mut shown = lines(&preview);
    shown.sort_unstable();
    assert_eq!(
        shown,
        [
            ("address", false, "chosen"),
            ("people.country", true, "same"),
            ("people.first-name", true, "newer"),
            ("people.phone", true, "only-one"),
        ]
    );
    let expected = [
        ("Stays", vec!["Ada"]),
        ("Address of the one who stays", vec!["ada@example.com"]),
        ("Goes", vec!["Augusta"]),
        ("Address of the one who goes", vec!["augusta@example.org"]),
        ("Not shown any more", vec!["augusta@example.org", "Ada"]),
    ];
    let both = named::both("One person.");
    assert_eq!(seen_by(&both, &input, &preview), shows(&expected));

    let (status, merged) = server.post(&of(BOATS, "/merge"), input).await;
    assert_eq!(status, StatusCode::OK, "{merged}");
    let person = &merged["person"];
    assert_eq!(
        (&person["address"], &person["firstName"], &person["phone"]),
        (
            &json!("ada@example.com"),
            &json!("Augusta"),
            &json!("555 0100")
        )
    );
    let mia = server.add(BOATS, a_customer("mia@example.com")).await;
    let unknown = json!({ "stays": id_of(&ada), "goes": id_of(&mia), "takes": ["shoes"] });
    let (status, refused) = server.post(&of(BOATS, "/merge/preview"), unknown).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let sentence = "Check what the person who stays takes over.";
    assert_eq!(refused["message"], sentence);
}

/// Many people have no name. Whoever has to say yes sees the address or the login of both.
#[tokio::test]
async fn two_without_a_name_are_shown_before_a_yes() {
    const PAGE: &str = "https://code.example.com/birch";
    let server = server().await;
    let ada = server.add(BOATS, a_customer("ada@example.com")).await;
    let birch = server.add(BOATS, a_login("code.example.com", PAGE)).await;
    let (_, preview) = server.preview(&ada, &birch).await;
    let input = json!({ "stays": id_of(&ada), "goes": id_of(&birch) });
    let expected = [
        ("Address of the one who stays", vec!["ada@example.com"]),
        ("Login of the one who goes", vec![PAGE]),
    ];
    let both = named::both("One person.");
    assert_eq!(seen_by(&both, &input, &preview), shows(&expected));

    let (_, merged) = server.merge(&ada, &birch, &[]).await;
    let id = merged["mergeId"].as_str().expect("an id");
    let list = server
        .get(&of(BOATS, &format!("/merges?mergeId={id}")))
        .await;
    assert_eq!(list, json!([merged["merge"]]));
    let nobody = Uuid::from_u128(0x5AA1);
    let other = of(BOATS, &format!("/merges?mergeId={nobody}"));
    assert_eq!(server.get(&other).await, json!([]));
    let expected = [
        ("Address of the one who stayed", vec!["ada@example.com"]),
        ("Login of the one who went", vec![PAGE]),
    ];
    let merge = named::merge("Two again.");
    assert_eq!(
        seen_by(&merge, &json!({ "mergeId": id }), &list),
        shows(&expected)
    );
}

#[tokio::test]
async fn the_address_that_may_be_written_to_stands() {
    let mut server = server().await;
    let delivery = FakeDelivery::default();
    server.host = server
        .host
        .offer::<dyn DeliverySuppression>(Arc::new(delivery.clone()));
    let [ada, augusta] = server.two().await;
    let (_, preview) = server.preview(&ada, &augusta).await;
    assert_eq!(lines(&preview)[0], ("address", true, "newer"));

    // The newer one asked never to get mail again.
    let entry = AddEntry {
        project: ProjectId::from(BOATS),
        who: EntryFor::Address("augusta@example.org".into()),
        level: Level::Workspace,
        reason: EntryReason::UnsubscribeAll,
        at: TEST_NOW,
        because: None,
        note: None,
        actor: Actor::LocalOwner,
    };
    server.block(&delivery, entry).await;
    let (_, preview) = server.preview(&ada, &augusta).await;
    assert_eq!(lines(&preview)[0], ("address", false, "may-be-written-to"));
    let sentence = json!("Asked never to get mail from you again.");
    assert_eq!(
        (&preview["staysBlocked"], &preview["goesBlocked"]),
        (&Value::Null, &sentence)
    );
    let (_, preview) = server.preview(&augusta, &ada).await;
    assert_eq!(lines(&preview)[0], ("address", true, "may-be-written-to"));
    assert_eq!(
        (&preview["staysBlocked"], &preview["goesBlocked"]),
        (&sentence, &Value::Null)
    );
}

/// What an assistant works as: for an editor, while nobody sits there.
fn an_assistant() -> Principal {
    let Caller::Account(person) = editor().caller else {
        unreachable!("an editor has an account");
    };
    Principal {
        caller: Caller::Assistant {
            assistant: None,
            run: AssistantRunId(Uuid::from_u128(0xA5)),
            works_for: WorksFor::Account(person),
        },
        ..editor()
    }
}

/// One function decides for both. So whoever merges without a choice, such as an assistant, gets exactly what it was shown.
#[tokio::test]
async fn a_merge_without_a_choice_does_what_the_preview_shows() {
    for ada_stays in [true, false] {
        let mut server = server().await;
        let delivery = FakeDelivery::default();
        server.host = server
            .host
            .offer::<dyn DeliverySuppression>(Arc::new(delivery.clone()));
        let [ada, augusta] = server.two().await;
        let (stays, goes) = if ada_stays {
            (&ada, &augusta)
        } else {
            (&augusta, &ada)
        };
        // Both have a language, and each has one thing alone. Ada emptied her time zone after Augusta said hers.
        for (one, changes) in [
            (
                &ada,
                json!({ "language": "pt", "timeZone": "Europe/Lisbon", "note": "Met in Porto" }),
            ),
            (
                &augusta,
                json!({ "language": "en", "timeZone": "Europe/Madrid", "company": "Example Boats" }),
            ),
            (&ada, json!({ "timeZone": null })),
        ] {
            server.later(Duration::HOUR);
            let path = of(BOATS, &format!("/{}", id_of(one)));
            let (status, changed) = server
                .ask(&editor(), Method::PATCH, &path, Some(changes))
                .await;
            assert_eq!(status, StatusCode::OK, "{changed}");
        }
        let entry = AddEntry {
            project: ProjectId::from(BOATS),
            who: EntryFor::Address("augusta@example.org".into()),
            level: Level::Workspace,
            reason: EntryReason::UnsubscribeAll,
            at: TEST_NOW,
            because: None,
            note: None,
            actor: Actor::LocalOwner,
        };
        server.block(&delivery, entry).await;
        let mia = server.add(BOATS, a_customer("mia@example.com")).await;

        let two = json!({ "stays": id_of(stays), "goes": id_of(goes) });
        let look = of(BOATS, "/merge/preview");
        let assistant = an_assistant();
        let shown = server.ask(&assistant, Method::POST, &look, Some(two.clone()));
        let (status, shown) = shown.await;
        assert_eq!(status, StatusCode::OK, "{shown}");
        let merge = of(BOATS, "/merge");
        let merged = server.ask(&assistant, Method::POST, &merge, Some(two));
        let (status, merged) = merged.await;
        assert_eq!(status, StatusCode::OK, "{merged}");
        assert_eq!(merged["mergeId"], merged["merge"]["id"]);

        // Beside somebody of whom nothing but an address is known, every line shows what the one person has now.
        let (_, now) = server.preview(stays, &mia).await;
        let has = |lines: &Value, what: &str, side: &str| {
            let mut lines = lines["lines"].as_array().expect("lines").iter();
            let line = lines.find(|line| line["what"] == what);
            line.map_or(Value::Null, |line| line[side]["value"].clone())
        };
        let decided = lines(&shown);
        assert!(decided.len() > 6, "{decided:?}");
        let ways: BTreeSet<bool> = decided.iter().map(|(_, takes, _)| *takes).collect();
        assert_eq!(ways.len(), 2, "some of both: {decided:?}");
        for (what, takes, why) in decided {
            let side = if takes { "goes" } else { "stays" };
            let expected = has(&shown, what, side);
            assert_eq!(has(&now, what, "stays"), expected, "{what}, {why}");
        }
    }
}

#[tokio::test]
async fn what_makes_no_sense_is_refused_and_changes_nothing() {
    let server = server().await;
    let [ada, augusta] = server.two().await;
    let elsewhere = server.add(TOOLS, a_customer("mia@example.com")).await;
    for (stays, goes) in [(&ada, &elsewhere), (&elsewhere, &ada)] {
        let not_there = (StatusCode::NOT_FOUND, "Person was not found.");
        let (status, refused) = server.preview(stays, goes).await;
        assert_eq!(
            (status, refused["message"].as_str().expect("why")),
            not_there
        );
        let (status, refused) = server.merge(stays, goes, &[]).await;
        assert_eq!(
            (status, refused["message"].as_str().expect("why")),
            not_there
        );
    }
    let (status, refused) = server.preview(&ada, &ada).await;
    assert_eq!(
        (status, &refused["code"]),
        (StatusCode::CONFLICT, &json!("same_person"))
    );
    let (status, refused) = server.merge(&ada, &ada, &[]).await;
    assert_eq!(
        (status, &refused["code"]),
        (StatusCode::CONFLICT, &json!("same_person"))
    );
    let takes = ["people.country", "tags", "people.nothing"];
    let (status, refused) = server.merge(&ada, &augusta, &takes).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let sentence = "must be a line of the preview";
    assert_eq!(
        wrong(&refused),
        [("takes.1", sentence), ("takes.2", sentence)]
    );
    let too_many = vec!["address"; 101];
    let (status, refused) = server.merge(&ada, &augusta, &too_many).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let sentence = "takes must contain no more than 100 elements";
    assert_eq!(wrong(&refused), [("takes", sentence)]);
    let nobody = Uuid::from_u128(0x5AA1).to_string();
    let (status, refused) = server.undo(&nobody).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(refused["message"], "Merge was not found.");
    assert_eq!(server.get(&of(BOATS, "/merges")).await, json!([]));

    let (_, merged) = server.merge(&ada, &augusta, &[]).await;
    let merge = merged["merge"]["id"].as_str().expect("an id");
    let there = of(TOOLS, &format!("/merges/{merge}/undo"));
    let (status, _) = server.ask(&editor(), Method::POST, &there, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "it is none of this project");
    server.later(Duration::days(31));
    let (status, refused) = server.undo(merge).await;
    assert_eq!(
        (status, &refused["code"]),
        (StatusCode::CONFLICT, &json!("cannot_undo"))
    );
    assert_eq!(refused["message"], "This was more than 30 days ago.");
}

impl Server {
    async fn block(&self, delivery: &FakeDelivery, entry: AddEntry) {
        let [acme, _] = two_workspaces();
        let cx = self.host.context(&PeopleModule);
        let txn = cx.db().begin(acme.id).await;
        let added = delivery.add(&call_in(&acme), &txn, entry).await;
        added.expect("an answer").expect("an entry");
        cx.db().keep(txn).await;
    }
}

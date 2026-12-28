// SPDX-License-Identifier: Apache-2.0
//! The yes: to exactly what was read, by a person who may, once, and taken back.

use std::collections::BTreeSet;

use ever_pinler_core::id::KeyId;
use ever_pinler_core::name::LinkKind;
use ever_pinler_module_api::OpenPage;
use ever_pinler_turns_api::{HowClosed, OpenTurn};
use ever_pinler_workspaces_api::KeyScope;
use futures_util::future::join;
use sea_orm::IntoActiveModel as _;

use super::texts::{path_of, save, words};
use super::*;
use crate::items;
use crate::tables::approval;
use crate::tables::tests::a_draft;
use crate::turn;

const CHANGED: &str = "This changed since you read it. Read it again and approve what you read.";

/// A template in German with a saved version of this text.
async fn saved(bench: &Bench, subject: &str) -> Value {
    let template = bench.template(subject).await;
    write_and_save(bench, &template, 1, subject).await;
    template
}

async fn write_and_save(bench: &Bench, template: &Value, revision: i32, subject: &str) {
    let path = path_of(template, "de");
    bench
        .done(Method::PUT, &path, save(revision, &words(subject)))
        .await;
    let path = format!("/{}/versions", id_of(template));
    bench.done(Method::POST, &path, None).await;
}

pub(super) async fn read(bench: &Bench, template: &Value) -> Value {
    let path = format!("/{}/approval", id_of(template));
    bench.done(Method::GET, &path, None).await
}

/// What the button sends for what was read.
pub(super) fn yes_to(read: &Value) -> Value {
    let versions = read["versions"].as_array().expect("versions");
    let versions: Vec<&Value> = versions.iter().map(|one| &one["version"]["id"]).collect();
    json!({ "versions": versions, "fingerprint": read["fingerprint"] })
}

pub(super) fn approve_at(template: &Value) -> String {
    format!("/{}/approve", id_of(template))
}

async fn approvals(bench: &Bench) -> Vec<approval::Model> {
    let txn = first_workspace(&bench.database).await;
    let rows = approval::Entity::find().order_by_asc(approval::Column::Id);
    rows.all(txn.conn()).await.expect("the approvals")
}

#[tokio::test]
async fn what_was_read_is_approved_and_in_use() {
    let bench = Bench::new().await;
    let template = saved(&bench, "Spring").await;
    let first = read(&bench, &template).await;
    let version = &first["versions"][0];
    assert_eq!(version["version"]["number"], 1);
    assert_eq!(version["words"], words("Spring"));
    assert_eq!(version["hasNewerDraft"], false);
    assert_eq!(
        version["changes"]["before"],
        Value::Null,
        "everything is new"
    );
    assert_eq!(first["mayApprove"], true);

    let path = approve_at(&template);
    let approved = bench.done(Method::POST, &path, Some(yes_to(&first))).await;
    let approved = &approved["versions"][0];
    assert_eq!(
        (&approved["state"], &approved["inUse"]),
        (&json!("approved"), &json!(true))
    );
    let approval = json!({ "by": { "kind": "person", "name": "Maria" }, "at": NOW });
    assert_eq!(approved["approval"], approval);
    let after = read(&bench, &template).await;
    assert_eq!(
        (&after["versions"], &after["fingerprint"]),
        (&json!([]), &Value::Null)
    );
    let shown = bench
        .done(Method::GET, &format!("/{}", id_of(&template)), None)
        .await;
    assert_eq!(shown["languages"][0]["state"], "approved");

    let [kept] = &approvals(&bench).await[..] else {
        unreachable!("one approval");
    };
    assert_eq!(Value::from(kept.fingerprint.clone()), first["fingerprint"]);
    let events: Vec<_> = bench.host.events();
    let [event] = &events[..] else {
        unreachable!("one event: {events:?}");
    };
    assert_eq!(event.event_type.as_str(), "templates.version.approved.v1");
    let data = json!({
        "templateId": template["id"],
        "projectId": bench.project.uuid(),
        "versionId": approved["id"],
        "number": 1,
    });
    assert_eq!(event.data, data, "no word of the text");

    write_and_save(&bench, &template, 2, "Summer").await;
    let next = read(&bench, &template).await;
    let changes = &next["versions"][0]["changes"];
    assert_eq!(changes["before"]["number"], 1);
    let subject = json!([
        { "change": "removed", "text": "Spring" },
        { "change": "added", "text": "Summer" },
    ]);
    assert_eq!(changes["subject"], subject);
}

#[tokio::test]
async fn a_yes_to_something_else_than_what_is_there_now_does_not_hold() {
    let bench = Bench::new().await;
    let template = saved(&bench, "Spring").await;
    let other = saved(&bench, "Autumn").await;
    let old = yes_to(&read(&bench, &template).await);
    let mut other_mark = old.clone();
    other_mark["fingerprint"] = json!("0".repeat(64));
    let of_another = yes_to(&read(&bench, &other).await);
    let path = approve_at(&template);
    for body in [other_mark, of_another] {
        let refusal = bench.refusal(Method::POST, &path, Some(body)).await;
        assert_eq!(
            refusal,
            (409, "changed_since_read".to_owned(), CHANGED.to_owned())
        );
    }
    write_and_save(&bench, &template, 2, "Spring!").await;
    let refusal = bench.refusal(Method::POST, &path, Some(old)).await;
    assert_eq!(
        refusal,
        (409, "changed_since_read".to_owned(), CHANGED.to_owned())
    );
    assert_eq!(approvals(&bench).await, Vec::<approval::Model>::new());
    assert_eq!(bench.host.events().len(), 0);
}

#[tokio::test]
async fn two_people_at_once_leave_one_yes() {
    let bench = Bench::new().await;
    let template = saved(&bench, "Spring").await;
    let yes = yes_to(&read(&bench, &template).await);
    let path = approve_at(&template);
    let other = works_as(&jo(), Role::Owner);
    let press = |who| bench.call(who, Method::POST, &path, Some(yes.clone()));
    let (one, two) = join(press(&bench.writer), press(&other)).await;
    let mut answers = [one, two].map(|(status, _)| status.as_u16());
    answers.sort_unstable();
    assert_eq!(answers, [200, 409]);
    assert_eq!(approvals(&bench).await.len(), 1);
}

/// Somebody approves a text while somebody else deletes it. Whichever comes second is told, and no approved text is lost.
#[tokio::test]
async fn a_text_that_is_being_approved_is_not_deleted() {
    let bench = Bench::new().await;
    let slow = bench.template("Slow").await;
    let txn = first_workspace(&bench.database).await;
    let held = items::hold_each(&txn, &[id_of(&slow)]).await;
    assert_eq!(held.expect("an answer").len(), 1);
    approve_in(&txn, &slow).await;
    let path = format!("/{}", id_of(&slow));
    let goes_on = async {
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        txn.commit().await.expect("the approval");
    };
    let (refusal, ()) = join(bench.refusal(Method::DELETE, &path, None), goes_on).await;
    assert_eq!((refusal.0, refusal.1.as_str()), (409, "has_history"));

    for number in 0..10 {
        let template = saved(&bench, &format!("Number {number}")).await;
        let yes = yes_to(&read(&bench, &template).await);
        let (at, path) = (approve_at(&template), format!("/{}", id_of(&template)));
        let approve = bench.call(&bench.writer, Method::POST, &at, Some(yes));
        let delete = bench.call(&bench.writer, Method::DELETE, &path, None);
        let ((approved, _), (deleted, _)) = join(approve, delete).await;
        let (still_there, _) = bench.call(&bench.writer, Method::GET, &path, None).await;
        let answers = [approved, deleted, still_there].map(|status| status.as_u16());
        assert!(
            answers == [200, 409, 200] || answers == [404, 204, 404],
            "{answers:?}"
        );
    }
}

#[tokio::test]
async fn nobody_but_a_person_approves() {
    let bench = Bench::new().await;
    let template = saved(&bench, "Spring").await;
    let reading = read(&bench, &template).await;
    let [acme, _] = two_workspaces();
    let Caller::Account(person) = bench.writer.caller.clone() else {
        unreachable!("the writer has an account");
    };
    let callers = [
        Caller::IntegrationKey {
            id: KeyId(Uuid::from_u128(7)),
            scopes: BTreeSet::from([KeyScope::Research.name()]),
        },
        Caller::OperatorKey,
        Caller::Visitor {
            person,
            expires_at: None,
        },
        Caller::DemoRole {
            id: "founder".to_owned(),
        },
        Caller::PublicLink {
            kind: LinkKind::from_static("report"),
            record: Uuid::from_u128(8),
        },
    ];
    let page = format!(
        "https://pinler.example.com/projects/{}/campaigns/templates/{}/approve",
        bench.project.uuid(),
        id_of(&template)
    );
    let path = approve_at(&template);
    for caller in callers {
        let caller = Principal {
            workspace: acme.clone(),
            caller,
        };
        let body = Some(yes_to(&reading));
        let (status, answer) = bench.call(&caller, Method::POST, &path, body).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{caller:?}");
        assert_eq!(answer["code"], "needs_person");
        assert_eq!(answer["approveAt"], page.as_str());
    }
    let viewer = works_as(&jo(), Role::Viewer);
    let body = Some(yes_to(&reading));
    let (status, answer) = bench.call(&viewer, Method::POST, &path, body).await;
    assert_eq!(
        (status.as_u16(), &answer["code"]),
        (403, &json!("permission_required"))
    );
    let path = format!("/{}/approval", id_of(&template));
    let (_, shown) = bench.call(&viewer, Method::GET, &path, None).await;
    assert_eq!(shown["mayApprove"], false);
    assert_eq!(approvals(&bench).await, Vec::<approval::Model>::new());
}

#[tokio::test]
async fn the_text_of_an_audience_needs_an_owner() {
    let bench = Bench::new().await;
    let item = bench.text_of_an_audience().await;
    let txn = first_workspace(&bench.database).await;
    let line = json!([{ "words": { "text": "Please confirm" } }]);
    let blocks = json!({ "v": "1", "blocks": [{ "content": { "text": { "line": line } } }] });
    let version = version::ActiveModel {
        subject: Set(line.clone()),
        blocks: Set(blocks.clone()),
        ..a_version(&txn, item, 1)
    };
    let draft = text::ActiveModel {
        subject: Set(line),
        blocks: Set(blocks),
        asked_version_id: Set(Some(*version.id.as_ref())),
        ..a_draft(&txn, item)
    };
    draft.insert(txn.conn()).await.expect("a draft");
    version.insert(txn.conn()).await.expect("a version");
    txn.commit().await.expect("kept");

    let template = json!({ "id": item });
    let reading = read(&bench, &template).await;
    assert_eq!(reading["mayApprove"], false, "an editor");
    let path = approve_at(&template);
    let refusal = bench
        .refusal(Method::POST, &path, Some(yes_to(&reading)))
        .await;
    let sentence = "Only an owner approves the texts of an audience.";
    assert_eq!(refusal, (403, "forbidden".to_owned(), sentence.to_owned()));
    let owner = works_as(&jo(), Role::Owner);
    let approved = bench.call(&owner, Method::POST, &path, Some(yes_to(&reading)));
    assert_eq!(approved.await.0, StatusCode::OK);
}

#[tokio::test]
async fn a_text_with_gaps_is_never_approved() {
    let bench = Bench::new().await;
    let template = bench.template("Spring").await;
    let path = path_of(&template, "de");
    bench
        .done(Method::PUT, &path, save(1, &words("Whole")))
        .await;
    let txn = first_workspace(&bench.database).await;
    let mut draft = draft_of(&txn, id_of(&template)).await.into_active_model();
    let half = version::ActiveModel {
        language: Set("de".to_owned()),
        blocks: Set(json!({ "v": "1", "blocks": [] })),
        ..a_version(&txn, id_of(&template), 1)
    };
    draft.asked_version_id = Set(Some(*half.id.as_ref()));
    half.insert(txn.conn()).await.expect("a version");
    draft.update(txn.conn()).await.expect("a draft");
    txn.commit().await.expect("kept");
    let reading = read(&bench, &template).await;
    assert_eq!(reading["versions"][0]["hasNewerDraft"], true);
    let path = approve_at(&template);
    let refusal = bench
        .refusal(Method::POST, &path, Some(yes_to(&reading)))
        .await;
    assert_eq!((refusal.0, refusal.1.as_str()), (409, "version_incomplete"));
}

#[tokio::test]
async fn a_yes_that_is_taken_back_stops_the_version() {
    let bench = Bench::new().await;
    let template = saved(&bench, "Spring").await;
    let yes = yes_to(&read(&bench, &template).await);
    let version = yes["versions"][0].as_str().expect("an id").to_owned();
    let path = format!("/{}/versions/{version}/withdraw", id_of(&template));
    let early = bench.refusal(Method::POST, &path, None).await;
    let sentence = "This version is not approved.";
    assert_eq!(early, (409, "not_approved".to_owned(), sentence.to_owned()));

    bench
        .done(Method::POST, &approve_at(&template), Some(yes))
        .await;
    let withdrawn = bench.done(Method::POST, &path, None).await;
    let stopped = &withdrawn["version"];
    assert_eq!(
        (&stopped["state"], &stopped["inUse"]),
        (&json!("withdrawn"), &json!(false))
    );
    let next = "Nobody is asked for a new approval until somebody saves the text as a version again. The same words will do.";
    assert_eq!(withdrawn["next"], next);
    let one = format!("/{}", id_of(&template));
    let state = async || bench.done(Method::GET, &one, None).await["languages"][0].clone();
    assert_eq!(state().await["state"], "not-in-use");
    let again = bench.refusal(Method::POST, &path, None).await;
    assert_eq!(again.1, "not_approved");
    let next = read(&bench, &template).await;
    assert_eq!(next["versions"], json!([]), "nobody asks for another yes");
    let taken_back = json!([{
        "language": "de",
        "versionId": version,
        "number": 1,
        "by": { "kind": "person", "name": "Maria" },
        "at": NOW,
    }]);
    assert_eq!(next["takenBack"], taken_back);

    let versions = format!("/{}/versions", id_of(&template));
    bench.done(Method::POST, &versions, None).await;
    let next = read(&bench, &template).await;
    assert_eq!(next["versions"][0]["version"]["id"], version.as_str());
    bench
        .done(Method::POST, &approve_at(&template), Some(yes_to(&next)))
        .await;
    assert_eq!(state().await["state"], "approved");
    assert_eq!(read(&bench, &template).await["takenBack"], json!([]));
    assert_eq!(
        approvals(&bench).await.len(),
        3,
        "each step stays in the history"
    );
}

#[tokio::test]
async fn a_text_that_waits_is_a_row_in_your_turn() {
    let bench = Bench::new().await;
    let [acme, _] = two_workspaces();
    let rows = || bench.turns.rows(acme.id);
    let template = bench.template("Launch").await;
    bench
        .done(
            Method::PUT,
            &path_of(&template, "de"),
            save(1, &words("One")),
        )
        .await;
    assert!(rows().is_empty(), "a draft waits for nobody");
    let one = format!("/{}", id_of(&template));
    bench
        .done(Method::POST, &format!("{one}/versions"), None)
        .await;
    let [row] = &rows()[..] else {
        unreachable!("one row");
    };
    assert_eq!(row.sentence, "Read version 1 of Launch");
    let page = format!("/campaigns/templates/{}/approve", id_of(&template));
    assert_eq!((&row.address, &row.closed), (&page, &None));

    let renamed = json!({ "revision": 1, "name": "Launch, first mail" });
    bench.done(Method::PATCH, &one, Some(renamed)).await;
    assert_eq!(rows()[0].sentence, "Read version 1 of Launch, first mail");
    let yes = yes_to(&read(&bench, &template).await);
    bench
        .done(Method::POST, &approve_at(&template), Some(yes))
        .await;
    let how = || rows()[0].closed.as_ref().map(|closed| closed.how);
    assert_eq!(how(), Some(HowClosed::Done));
    let renamed = json!({ "revision": 2, "name": "Launch, first mail" });
    bench.done(Method::PATCH, &one, Some(renamed)).await;
    assert_eq!(how(), Some(HowClosed::Done), "a name decides nothing");

    write_and_save(&bench, &template, 2, "Two").await;
    assert_eq!(rows()[0].sentence, "Read version 2 of Launch, first mail");
    assert_eq!(how(), None, "it waits again");
    let chosen = json!({ "templates": [template["id"]] });
    bench
        .done(Method::POST, "/archive", Some(chosen.clone()))
        .await;
    assert_eq!(how(), Some(HowClosed::Gone));
    bench.done(Method::POST, "/restore", Some(chosen)).await;
    assert_eq!(how(), None);
}

/// Which version of a template waits, by its number, the same on the page of the approval, in the list and in Your turn.
async fn number_waiting(bench: &Bench, template: &Value) -> Option<i64> {
    let reading = read(bench, template).await;
    let number = reading["versions"][0]["version"]["number"].as_i64();
    let listed = bench.names("?view=waiting").await;
    assert_eq!(listed.len(), usize::from(number.is_some()), "{reading}");
    let [acme, _] = two_workspaces();
    let rows = bench.turns.rows(acme.id);
    let open = rows.iter().find(|row| row.closed.is_none());
    let sentence = number.map(|number| format!("Read version {number} of Launch"));
    assert_eq!(open.map(|row| row.sentence.clone()), sentence);
    number
}

#[tokio::test]
async fn a_text_somebody_put_away_waits_for_no_yes() {
    let bench = Bench::new().await;
    let template = bench.template("Launch").await;
    let german = path_of(&template, "de");
    let keep_mine = |revision: i32, subject: &str| {
        let words = words(subject);
        Some(json!({ "revision": revision, "words": words, "keepOther": true }))
    };
    bench
        .done(Method::PUT, &german, save(1, &words("Hers")))
        .await;
    bench.done(Method::PUT, &german, keep_mine(2, "Mine")).await;
    assert_eq!(number_waiting(&bench, &template).await, None, "not hers");
    write_and_save(&bench, &template, 3, "Mine, finished").await;
    assert_eq!(number_waiting(&bench, &template).await, Some(2));

    bench
        .done(Method::PUT, &german, save(4, &words("Hers again")))
        .await;
    bench
        .done(Method::PUT, &german, keep_mine(5, "Mine!"))
        .await;
    let waits = number_waiting(&bench, &template).await;
    assert_eq!(waits, Some(2), "another text was put away");
    let yes = yes_to(&read(&bench, &template).await);
    bench
        .done(Method::POST, &approve_at(&template), Some(yes.clone()))
        .await;
    assert_eq!(number_waiting(&bench, &template).await, None);

    write_and_save(&bench, &template, 6, "The next one").await;
    assert_eq!(number_waiting(&bench, &template).await, Some(4));
    let in_use = yes["versions"][0].as_str().expect("an id");
    let reuse = format!("/{}/versions/{in_use}/reuse", id_of(&template));
    let revision = Some(json!({ "revision": 7 }));
    bench.done(Method::POST, &reuse, revision).await;
    assert_eq!(number_waiting(&bench, &template).await, None, "taken back");

    write_and_save(&bench, &template, 8, "The next one").await;
    assert_eq!(
        number_waiting(&bench, &template).await,
        Some(4),
        "asked for again"
    );
    let discard = format!("{german}?revision=9");
    bench
        .call(&bench.writer, Method::DELETE, &discard, None)
        .await;
    assert_eq!(number_waiting(&bench, &template).await, None, "discarded");
}

#[tokio::test]
async fn what_is_in_use_already_waits_for_no_yes() {
    let bench = Bench::new().await;
    let template = bench.template("Launch").await;
    write_and_save(&bench, &template, 1, "One").await;
    let yes = yes_to(&read(&bench, &template).await);
    bench
        .done(Method::POST, &approve_at(&template), Some(yes))
        .await;
    write_and_save(&bench, &template, 2, "Two").await;
    assert_eq!(number_waiting(&bench, &template).await, Some(2));
    write_and_save(&bench, &template, 3, "One").await;
    assert_eq!(number_waiting(&bench, &template).await, None);
}

/// The list is filled from the records once, for what waited before there was a list.
#[tokio::test]
async fn what_waits_is_found_again_page_by_page() {
    let bench = Bench::new().await;
    for name in ["One", "Two", "Three"] {
        saved(&bench, name).await;
        bench.template(&format!("{name}, not saved")).await;
    }
    let host = TestHost::new(bench.database.app().await).beside(TemplatesModule);
    let cx = host.context(&TemplatesModule);
    let txn = first_workspace(&bench.database).await;
    let kind = turn::declared().remove(0).form.kind;
    let mut found = Vec::new();
    loop {
        let page = OpenPage {
            project: bench.project,
            after: found.last().map(|row: &OpenTurn| row.record.id),
            limit: 2,
        };
        let rows = cx.waiting().page(&txn, &kind, &page).await.expect("a page");
        if rows.is_empty() {
            break;
        }
        found.extend(rows);
    }
    let mut names: Vec<&str> = found
        .iter()
        .map(|row| row.values["name"].as_str())
        .collect();
    names.sort_unstable();
    assert_eq!(names, ["One", "Three", "Two"]);
}

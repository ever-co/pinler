// SPDX-License-Identifier: Apache-2.0
//! The limit on what a workspace keeps, which versions make room, and that nothing else ever goes.

use std::collections::HashMap;

use ever_pinler_core::env::Env;
use ever_pinler_core::principal::WorkspaceKind;

use super::texts::{path_of, save, words};
use super::*;

/// A request to the templates of the whole workspace.
pub(super) fn request(method: Method, path: &str, body: Option<Value>) -> Request<Body> {
    let request = Request::builder().method(method);
    let request = request.uri(format!("/v1/templates/{path}"));
    let request = request.header(header::CONTENT_TYPE, "application/json");
    let body = body.map_or_else(Body::empty, |body| Body::from(body.to_string()));
    request.body(body).expect("a request")
}

/// A server whose operator gives each workspace so many megabytes.
async fn with_room(megabytes: &str) -> Bench {
    let bench = Bench::new().await;
    let set = [("PINLER_TEMPLATES_ROOM_MB".to_owned(), megabytes.to_owned())];
    let env = Env::from_source(HashMap::from(set));
    let env = env.declared(&TemplatesModule.manifest().env);
    Bench {
        host: bench.host.env(env.expect("the variables")),
        ..bench
    }
}

impl Bench {
    /// The status and the answer about the whole workspace.
    async fn of_all(
        &self,
        caller: &Principal,
        method: Method,
        path: &str,
        body: Option<Value>,
    ) -> (u16, Value) {
        let request = request(method, path, body);
        let answer = self.host.send(&TemplatesModule, Some(caller), request);
        let (status, answer) = answer_of(answer.await).await;
        (status.as_u16(), answer)
    }

    async fn room(&self) -> Value {
        let (status, room) = self.of_all(&self.writer, Method::GET, "room", None).await;
        assert_eq!(status, 200, "{room}");
        room
    }

    /// What all texts and their versions take, in bytes.
    async fn taken(&self) -> i32 {
        let taken = self.room().await["taken"].as_i64();
        let taken = taken.and_then(|taken| i32::try_from(taken).ok());
        taken.expect("a number of bytes")
    }

    async fn remove_old(&self, versions: i64) -> (u16, Value) {
        let body = Some(json!({ "versions": versions }));
        let path = "remove-old-versions";
        self.of_all(&self.writer, Method::POST, path, body).await
    }

    /// The versions of the workspace that are left, in the order of their ids.
    async fn left(&self) -> Vec<Uuid> {
        let txn = first_workspace(&self.database).await;
        let left = version::Entity::find().order_by_asc(version::Column::Id);
        let left = left.all(txn.conn()).await.expect("rows");
        left.into_iter().map(|one| one.id).collect()
    }
}

/// A version that takes so many bytes.
async fn add(txn: &TenantTxn, item: Uuid, number: i32, language: &str, size: i32) -> Uuid {
    let row = version::ActiveModel {
        language: Set(language.to_owned()),
        size: Set(size),
        ..a_version(txn, item, number)
    };
    let id = *row.id.as_ref();
    row.insert(txn.conn()).await.expect("a version");
    id
}

#[tokio::test]
async fn a_full_workspace_says_what_can_go_and_goes_on_when_it_went() {
    let bench = with_room("1").await;
    let template = bench.template("Spring").await;
    let path = path_of(&template, "de");
    let hello = save(1, &words("Hello"));
    bench.done(Method::PUT, &path, hello).await;
    let draft = bench.taken().await;
    let txn = first_workspace(&bench.database).await;
    let old = add(&txn, id_of(&template), 1, "de", 600_000).await;
    let newest = add(&txn, id_of(&template), 2, "de", 399_900 - draft).await;
    txn.commit().await.expect("kept");

    let versions = format!("/{}/versions", id_of(&template));
    let writer = &bench.writer;
    let (status, refusal) = bench.call(writer, Method::POST, &versions, None).await;
    let sentence = "This workspace keeps at most 1 MB of texts and their saved versions, and there is no room for more. One old version that nobody approved takes 1 MB. Remove it, and try again.";
    assert_eq!(status, StatusCode::CONFLICT, "{refusal}");
    assert_eq!(refusal["code"], "no_room");
    assert_eq!(refusal["message"], sentence);
    assert_eq!(refusal["old"], json!({ "versions": 1, "bytes": 600_000 }));
    let expected = json!({
        "most": 1_000_000,
        "taken": 999_900,
        "old": { "versions": 1, "bytes": 600_000 },
    });
    assert_eq!(bench.room().await, expected);

    let (status, refusal) = bench.remove_old(2).await;
    let sentence = "There is one old version by now. Look at it again before it goes.";
    assert_eq!((status, &refusal["message"]), (409, &json!(sentence)));
    assert_eq!(bench.left().await.len(), 2, "nothing went");
    let (status, room) = bench.remove_old(1).await;
    assert_eq!((status, &room["old"]["versions"]), (200, &json!(0)));
    assert_eq!(room["taken"], 399_900);
    let left = bench.left().await;
    assert!(left == [newest] && old != newest);
    let saved = bench.done(Method::POST, &versions, None).await;
    let number = &saved["versions"][0]["number"];
    assert_eq!(number, 3, "no number comes twice");
    let (status, answer) = bench.remove_old(1).await;
    assert_eq!(status, 200, "the version before the new one: {answer}");
    let (status, refusal) = bench.remove_old(1).await;
    let sentence = "There are no old versions to remove any more.";
    assert_eq!((status, &refusal["message"]), (409, &json!(sentence)));
}

/// Whoever makes a text shorter in a full workspace makes room.
#[tokio::test]
async fn a_full_workspace_takes_a_shorter_draft_and_no_longer_one() {
    let bench = with_room("1").await;
    let template = bench.template("Spring").await;
    let path = path_of(&template, "de");
    let first = save(1, &words("Hello from Slotwise"));
    bench.done(Method::PUT, &path, first).await;
    let txn = first_workspace(&bench.database).await;
    let left = 999_995 - bench.taken().await;
    add(&txn, id_of(&template), 1, "de", left).await;
    txn.commit().await.expect("kept");

    let sentence = "This workspace keeps at most 1 MB of texts and their saved versions, and there is no room for more. Delete templates that nobody needs, and try again.";
    let longer = save(2, &words("Hello from all of Slotwise"));
    let copy = format!("/{}/copy", id_of(&template));
    let translated = save(0, &words("Hello"));
    for (method, path, body) in [
        (Method::PUT, path.clone(), longer),
        (Method::PUT, path_of(&template, "en"), translated),
        (Method::POST, copy, None),
    ] {
        let (status, code, said) = bench.refusal(method, &path, body).await;
        assert_eq!((status, code.as_str()), (409, "no_room"), "{path}");
        assert_eq!(said, sentence);
    }
    assert_eq!(bench.taken().await, 999_995, "nothing of it was kept");
    let shorter = save(2, &words("Hello"));
    let kept = bench.done(Method::PUT, &path, shorter).await;
    assert_eq!(kept["draft"]["revision"], 3);
    assert!(bench.taken().await < 999_995);
}

#[tokio::test]
async fn only_old_versions_that_nobody_needs_go() {
    let bench = Bench::new().await;
    let item = id_of(&bench.template("Spring").await);
    let other = id_of(&bench.template("Autumn").await);
    let of_an_audience = bench.text_of_an_audience().await;
    let txn = first_workspace(&bench.database).await;
    let old = add(&txn, item, 1, "de", 500).await;
    let approved = add(&txn, item, 2, "de", 500).await;
    let yes = a_yes(&txn, approved);
    yes.insert(txn.conn()).await.expect("a yes");
    let asked = add(&txn, item, 3, "de", 500).await;
    let mut draft: text::ActiveModel = draft_of(&txn, item).await.into();
    draft.asked_version_id = Set(Some(asked));
    draft.update(txn.conn()).await.expect("a draft");
    let mut stay = vec![approved, asked];
    // The newest of each language, of each template.
    stay.push(add(&txn, item, 4, "de", 500).await);
    stay.push(add(&txn, item, 1, "en", 500).await);
    let too = add(&txn, other, 1, "de", 500).await;
    stay.push(add(&txn, other, 2, "de", 500).await);
    // Another part of Pinler may count on its versions.
    stay.push(add(&txn, of_an_audience, 1, "de", 500).await);
    stay.push(add(&txn, of_an_audience, 2, "de", 500).await);
    txn.commit().await.expect("kept");

    let room = bench.room().await;
    assert_eq!(room["old"], json!({ "versions": 2, "bytes": 1_000 }));
    let (status, _) = bench.remove_old(2).await;
    assert_eq!(status, 200);
    stay.sort_unstable();
    let left = bench.left().await;
    assert_eq!(left, stay);
    assert!(!left.contains(&old) && !left.contains(&too));
}

/// Nobody keeps room for texts that are gone.
#[tokio::test]
async fn a_deleted_template_takes_its_versions_along() {
    let bench = Bench::new().await;
    let item = id_of(&bench.template("Spring").await);
    let other = id_of(&bench.template("Autumn").await);
    let txn = first_workspace(&bench.database).await;
    for number in 1..=3 {
        add(&txn, item, number, "de", 500).await;
    }
    let of_the_other = add(&txn, other, 1, "de", 500).await;
    txn.commit().await.expect("kept");
    let path = format!("/{item}");
    bench.done(Method::DELETE, &path, None).await;
    assert_eq!(bench.left().await, [of_the_other]);
}

#[tokio::test]
async fn a_visitor_keeps_little_and_others_what_the_operator_says() {
    let bench = with_room("300").await;
    for (kind, most) in [
        (WorkspaceKind::Visitor, 20_000_000),
        (WorkspaceKind::Team, 300_000_000),
    ] {
        let mut caller = bench.writer.clone();
        caller.workspace.kind = kind;
        let (_, room) = bench.of_all(&caller, Method::GET, "room", None).await;
        assert_eq!(room["most"], most, "{kind:?}");
    }
}

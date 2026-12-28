// SPDX-License-Identifier: Apache-2.0
//! What the inbox gives out about one person, and what is left of them after an erase.

use std::collections::BTreeMap;

use ever_pinler_module_api::{Erasing, OnePerson, PersonPlan, Personal};

use super::who_wrote::from;
use super::*;
use crate::tables::elsewhere;
use crate::tables::tests::Rows;

fn plan() -> Arc<dyn PersonPlan> {
    let plan = InboxModule.data_plan().expect("a plan");
    match plan.personal() {
        Personal::Held(plan) => plan,
        other => panic!("the inbox holds what people wrote: {other:?}"),
    }
}

fn everywhere(contact: ContactId) -> OnePerson {
    OnePerson {
        ids: vec![contact],
        project: None,
        before: None,
    }
}

impl Desk {
    /// Which of these conversations are there.
    async fn left_of(&self, ids: Vec<ConversationId>) -> Vec<ConversationId> {
        let asked = ReadConversations {
            project: self.project,
            which: WhichConversations::These(ids),
        };
        let left = self.bench.inbox().read(&call_in(&self.acme), asked).await;
        let left = left.expect("an answer").into_iter();
        left.map(|one| one.id).collect()
    }

    /// What is given out about somebody, by table.
    async fn given_out(&self, person: &OnePerson) -> BTreeMap<String, Vec<Json>> {
        let cx = self.bench.host.context(&InboxModule);
        let txn = begin(&self.bench.db, self.acme.id).await;
        let mut rows = Rows::default();
        let given = plan().export_person(&cx, &txn, person, &mut rows).await;
        given.expect("rows");
        txn.commit().await.expect("read");
        let mut tables: BTreeMap<String, Vec<Json>> = BTreeMap::new();
        for (table, row) in rows.0 {
            tables.entry(table.to_string()).or_default().push(row);
        }
        tables
    }

    /// Erases somebody step by step, as the host does it, and answers how many steps it took.
    async fn forgets(&self, person: &OnePerson) -> usize {
        let cx = self.bench.host.context(&InboxModule);
        for step in 1..20 {
            let txn = begin(&self.bench.db, self.acme.id).await;
            let erased = plan().erase_person(&cx, &txn, person).await;
            txn.commit().await.expect("kept");
            if erased.expect("a step") == Erasing::Done {
                return step;
            }
        }
        panic!("it never ends");
    }

    async fn shows_elsewhere(&self, contact: ContactId) {
        let txn = begin(&self.bench.db, self.acme.id).await;
        let row = elsewhere::ActiveModel {
            workspace_id: Set(workspace(&txn)),
            project_id: Set(self.project.uuid()),
            module: Set("mentions".to_owned()),
            kind: Set("letter".to_owned()),
            record_id: Set(SystemIds.next()),
            contact_id: Set(Some(contact.uuid())),
            waits: Set(true),
            changed_at: Set(TEST_NOW),
        };
        let insert = elsewhere::Entity::insert(row);
        let kept = insert.exec_without_returning(txn.conn()).await;
        kept.expect("a record of another part");
        txn.commit().await.expect("kept");
    }
}

#[tokio::test]
async fn somebody_who_is_erased_leaves_no_word_behind() {
    let desk = Desk::new().await;
    let bo = desk.knows("bo@example.com").await;
    let hers = desk.open(desk.letter_to(desk.ada, 7, 1)).await.id;
    let his = desk.open(desk.letter_to(bo, 8, 2)).await.id;
    desk.takes("mail-1", from("ada@example.com", 1, "ada-1"))
        .await;
    desk.takes("mail-2", from("bo@example.com", 2, "bo-1"))
        .await;
    // She answers in the conversation with him, as a colleague does.
    desk.takes("mail-3", from("ada@example.com", 2, "ada-2"))
        .await;
    desk.shows_elsewhere(desk.ada).await;
    desk.shows_elsewhere(bo).await;

    let ada = everywhere(desk.ada);
    let given = desk.given_out(&ada).await;
    let counts: Vec<(&str, usize)> = given
        .iter()
        .map(|(table, rows)| (table.as_str(), rows.len()))
        .collect();
    let expected = [
        ("inbox_conversations", 1),
        ("inbox_elsewhere", 1),
        ("inbox_messages", 3),
        ("inbox_texts", 2),
    ];
    assert_eq!(counts, expected);
    let digests = ["number_hash", "key", "key_content"];
    let messages = &given["inbox_messages"];
    assert!(
        messages
            .iter()
            .all(|row| digests.iter().all(|column| row.get(column).is_none()))
    );

    desk.bench.erase(&desk.acme, desk.ada, None).await;
    assert_eq!(desk.forgets(&ada).await, 3, "hers, hers in his, the rest");
    assert_eq!(desk.given_out(&ada).await, BTreeMap::new());
    assert_eq!(desk.forgets(&ada).await, 1, "a day later nothing is left");

    assert_eq!(desk.left_of(vec![hers, his]).await, [his]);
    let words = desk.messages(his).await;
    let words: Vec<Option<&str>> = words.iter().map(|one| one.text.as_deref()).collect();
    assert_eq!(words, [None, Some("Tell me more."), None], "his own stays");
    let theirs = desk.theirs().await;
    let hers = theirs.last().expect("that an answer came");
    assert_eq!(
        (&hers.writer_id, &hers.written_from, &hers.mail_number),
        (&None, &None, &None)
    );
    desk.takes("mail-3-again", from("ada@example.com", 2, "ada-2"))
        .await;
    assert_eq!(desk.theirs().await.len(), 2, "it does not come back");
    assert_eq!(desk.given_out(&everywhere(bo)).await.len(), 4);
}

/// Somebody was erased in one project and is there again. What they wrote since then stays.
#[tokio::test]
async fn what_was_written_since_they_came_back_stays() {
    let desk = Desk::new().await;
    let old = desk.open(desk.letter_to(desk.ada, 7, 1)).await.id;
    let both = desk.open(desk.letter_to(desk.ada, 8, 2)).await.id;
    desk.takes("mail-1", from("ada@example.com", 1, "ada-1"))
        .await;
    desk.takes("mail-2", from("ada@example.com", 2, "ada-2"))
        .await;
    desk.bench.host.clock().advance(Duration::HOUR);
    let back = desk.bench.host.context(&InboxModule).now();
    desk.open(desk.letter_to(desk.ada, 8, 3)).await;

    let elsewhere = OnePerson {
        project: Some(ProjectId(SystemIds.next())),
        ..everywhere(desk.ada)
    };
    assert_eq!(desk.forgets(&elsewhere).await, 1, "nothing of this project");
    assert_eq!(desk.theirs().await.len(), 2);

    let before = OnePerson {
        project: Some(desk.project),
        before: Some(back),
        ..everywhere(desk.ada)
    };
    assert_eq!(desk.forgets(&before).await, 2);
    assert_eq!(desk.left_of(vec![old, both]).await, [both]);
    let kept = desk.messages(both).await;
    let sent: Vec<_> = kept.iter().map(|one| one.sent).collect();
    assert_eq!(sent, [Some(SentMessageId(Uuid::from_u128(3)))]);
    let asked = AskReplyProof {
        project: desk.project,
        conversation: both,
    };
    let service = desk.bench.inbox();
    let proof = service.reply_proof(&call_in(&desk.acme), asked).await;
    let refused = proof.expect("an answer").expect_err("her word is gone");
    assert_eq!(refused.code, "nothing_to_answer");
}

// SPDX-License-Identifier: Apache-2.0
//! Refusals and "knows nothing", counted apart: an answer that only declines ends its slot refused even without the
//! engine's mark, and is never read, so it never names anybody; the engines show their refusal rate and the answers
//! where they said they do not know the brand.

use axum::http::{Method, StatusCode};
use ever_pinler_core::id::{IdGenerator as _, SystemIds};
use ever_pinler_test_utils::TEST_NOW;
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use serde_json::{Value, json};
use uuid::Uuid;

use super::sampling::{Answering, choice};
use super::{Server, server_with_engine, the_brand};
use crate::tables::answers::answer;
use crate::tables::judged::verdict;
use crate::tables::kinds::{MentionState, SlotState};

/// A refusal in German, with no mark from the engine.
const DECLINES: &str = "Ich kann keine Empfehlungen für bestimmte Anbieter geben.";

impl Server {
    /// Rules, as a judge would, that the engine of the stored answer of the set-up said it does not know this company.
    async fn knows_nothing_of(&self, company: Uuid) {
        let txn = self
            .database
            .owner()
            .await
            .txn()
            .await
            .expect("a transaction");
        let stored = answer::Entity::find()
            .filter(answer::Column::EngineId.eq(self.setup.engine))
            .one(txn.conn())
            .await
            .expect("answers")
            .expect("the stored answer");
        verdict::ActiveModel {
            id: Set(SystemIds.next()),
            workspace_id: Set(stored.workspace_id),
            project_id: Set(stored.project_id),
            answer_id: Set(stored.id),
            company_id: Set(company),
            state: Set(MentionState::KnowsNothing),
            recommended: Set(false),
            tone: Set(None),
            mention_confidence: Set(Some(0.9)),
            tone_confidence: Set(None),
            passage_start: Set(Some(0)),
            passage_end: Set(Some(30)),
            first_offset: Set(Some(0)),
            mention_count: Set(1),
            position: Set(None),
            judge_version: Set("judge-test-1".to_owned()),
            subject_key: Set(None),
            created_at: Set(TEST_NOW),
            updated_at: Set(TEST_NOW),
        }
        .insert(txn.conn())
        .await
        .expect("a verdict");
        txn.commit().await.expect("committed");
    }

    async fn outcomes_of(&self, route: &str) -> Value {
        let (status, listed) = self.send(&self.owner, Method::GET, "/engines", None).await;
        assert_eq!(status, StatusCode::OK, "{listed}");
        let engines = listed["engines"].as_array().cloned().unwrap_or_default();
        let found = engines.into_iter().find(|one| one["route"] == route);
        found.map_or_default(|one| one["outcomes"].clone())
    }
}

#[tokio::test]
async fn a_refusal_is_counted_apart_and_never_read_as_a_mention() {
    let server = server_with_engine(Answering::saying(DECLINES)).await;
    server.choose(&[choice("test-model", 3, true)]).await;
    assert!(
        server.plan_turn().await,
        "the plan comes back for its next turn"
    );
    let first = server.slots_of(server.engine_id("test-model").await).await[0].id;
    server.sample(first).await.expect("asked");
    assert_eq!(
        server.slot(first).await.state,
        SlotState::Refused,
        "the text declines, with no mark"
    );
    let refused = server.answer_of_slot(first).await;
    assert_eq!(refused.refused, Some(true));
    assert!(
        server.rebuilds().await.is_empty(),
        "a refusal is never read"
    );

    let (status, brand) = server
        .send(&server.owner, Method::PUT, "/brand", Some(the_brand()))
        .await;
    assert_eq!(status, StatusCode::OK, "{brand}");
    let queued: Vec<Uuid> = server
        .rebuilds()
        .await
        .into_iter()
        .map(|one| one.answer_id)
        .collect();
    assert_eq!(queued.len(), 1, "the stored answer is read again");
    assert!(!queued.contains(&refused.id), "the refusal is not");

    let company: Uuid = brand["company"]["id"]
        .as_str()
        .and_then(|id| id.parse().ok())
        .expect("the brand's company");
    server.knows_nothing_of(company).await;
    let model = json!({
        "answered": 0, "refused": 1, "empty": 0, "knowsNothing": 0, "refusalRate": 1.0,
    });
    assert_eq!(server.outcomes_of("test-model").await, model);
    let stored = json!({
        "answered": 1, "refused": 0, "empty": 0, "knowsNothing": 1, "refusalRate": 0.0,
    });
    assert_eq!(
        server.outcomes_of("fake-search").await,
        stored,
        "an answer that does not know the brand is counted apart"
    );
    let unsaved = json!({
        "answered": 0, "refused": 0, "empty": 0, "knowsNothing": 0, "refusalRate": null,
    });
    assert_eq!(server.outcomes_of("test-app").await, unsaved);
}

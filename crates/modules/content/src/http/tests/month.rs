// SPDX-License-Identifier: Apache-2.0
//! An attempt of a writing model is one metered run of the month, under the limit research keeps too.

use ever_pinler_jobs::JobError;
use ever_pinler_model_api::ModelError;
use ever_pinler_usage_api::LIMIT_REACHED;

use super::writing::{Desk, RecordedWriter, WRITER, article, connected, desk_of};
use super::*;

async fn desk(model: RecordedWriter, limit: Option<u64>) -> Desk {
    let server = connected(server_counting(None, limit).await, &model);
    desk_of(server, model).await
}

impl Desk {
    async fn month_before_a_start(&self) -> Value {
        let path = format!("{}/writing/price?writerId={WRITER}", self.headline);
        self.plan.done(Method::GET, &path, None).await["month"].clone()
    }

    /// What the month was asked, without the workspace.
    fn counted(&self) -> usize {
        let asked = self.plan.server.usage.asked();
        asked
            .iter()
            .filter(|one| one.starts_with("reserve"))
            .count()
    }

    async fn write_a_tool(&self, article: &str) -> (StatusCode, Value) {
        let asked = json!({ "writerId": WRITER, "description": "A tip calculator" });
        let path = format!("articles/{article}/tool/write");
        self.plan.call(Method::POST, &path, Some(asked)).await
    }
}

fn month(reserved: u64, limit: u64) -> Value {
    json!({
        "month": "2026-03", "units": 1, "reservedUnits": reserved, "limit": limit,
        "remaining": limit - reserved,
    })
}

fn refusal((status, answer): &(StatusCode, Value)) -> (u16, Value, Value) {
    (
        status.as_u16(),
        answer["code"].clone(),
        answer["message"].clone(),
    )
}

#[tokio::test]
async fn an_attempt_counts_when_it_is_queued_and_stays_counted_however_it_ends() {
    let desk = desk(RecordedWriter::default(), Some(2)).await;
    assert_eq!(desk.month_before_a_start().await, month(0, 2));
    assert_eq!(desk.counted(), 0, "a price counts nothing");

    let (_, first) = desk.write(Some("one-click")).await;
    assert_eq!(desk.month_before_a_start().await, month(1, 2));
    let (_, again) = desk.write(Some("one-click")).await;
    assert_eq!(again["id"], first["id"]);
    let (_, at_work) = desk.write(None).await;
    assert_eq!(at_work["id"], first["id"]);
    assert_eq!(desk.counted(), 1, "one attempt is one run");

    // Nobody knows whether the model wrote, so the run stays counted.
    let lost = ModelError::Unavailable.error("the connection was closed");
    desk.model.push(Err(lost));
    let failed = desk.work(&first).await;
    assert!(matches!(failed, Err(JobError::Permanent(_))), "{failed:?}");
    assert_eq!(desk.month_before_a_start().await, month(1, 2));

    let (status, second) = desk.write(None).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{second}");
    desk.model.push(Err(ModelError::Unavailable.error("busy")));
    let _ = desk.work(&second).await;
    let jobs = desk.plan.server.host.jobs().len();
    let refused = desk.write(None).await;
    let expected = (409, json!("month_limit_reached"), json!(LIMIT_REACHED));
    assert_eq!(refusal(&refused), expected);
    assert_eq!(desk.state().await, "scheduled");
    assert_eq!(desk.writing().await["id"], second["id"]);
    assert_eq!(desk.plan.server.host.jobs().len(), jobs);
    assert_eq!(desk.model.asked().len(), 2);
    assert_eq!(desk.month_before_a_start().await, month(2, 2));
}

#[tokio::test]
async fn a_mini_tool_counts_in_the_same_month() {
    let desk = desk(RecordedWriter::default(), Some(2)).await;
    let (_, attempt) = desk.write(None).await;
    desk.model.answers(article());
    desk.work(&attempt).await.expect("written");
    let id = desk.writing().await["articleId"].clone();
    let id = id.as_str().expect("the article");

    let price =
        format!("articles/{id}/tool/price?writerId={WRITER}&description=A%20tip%20calculator");
    let price = desk.plan.done(Method::GET, &price, None).await;
    assert_eq!(price["month"], month(1, 2));
    let (status, tool) = desk.write_a_tool(id).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{tool}");
    let busy = desk.write_a_tool(id).await;
    assert_eq!(busy.1["code"], "tool_being_written");
    assert_eq!(desk.counted(), 2, "a refused request counts nothing");

    let cx = desk.plan.server.host.context(&ContentModule);
    let jobs = desk.plan.server.host.jobs();
    let job = jobs.last().expect("the job of the tool");
    let ended = ContentModule.jobs()[1].handler.run(&cx, job).await;
    ended.expect_err("the model gave no answer");
    let refused = desk.write_a_tool(id).await;
    let expected = (409, json!("month_limit_reached"), json!(LIMIT_REACHED));
    assert_eq!(refusal(&refused), expected);
    let read = desk
        .plan
        .done(Method::GET, &format!("articles/{id}"), None)
        .await;
    assert_eq!(read["toolWriting"]["id"], tool["id"], "nothing was queued");
}

#[tokio::test]
async fn a_model_on_this_computer_counts_nothing() {
    let desk = desk(RecordedWriter::on_this_computer(), Some(0)).await;
    assert_eq!(desk.month_before_a_start().await, Value::Null);
    let (status, attempt) = desk.write(None).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{attempt}");
    assert_eq!(desk.plan.server.usage.asked(), Vec::<String>::new());
}

#[tokio::test]
async fn a_month_that_cannot_be_read_starts_nothing() {
    let mut desk = desk(RecordedWriter::default(), None).await;
    desk.plan.server.host = desk.plan.server.host.switched_off::<dyn Usage>();
    let sentence =
        "The metered runs of this month could not be read, so no model was asked. Try again later.";
    let expected = (503, json!("month_unread"), json!(sentence));
    let path = format!("{}/writing/price?writerId={WRITER}", desk.headline);
    let price = desk.plan.call(Method::GET, &path, None).await;
    assert_eq!(refusal(&price), expected);
    assert_eq!(refusal(&desk.write(None).await), expected);
    assert_eq!(desk.state().await, "scheduled");
    assert_eq!(desk.model.asked().len(), 0);
}

// SPDX-License-Identifier: Apache-2.0
//! `content.plan@1`: other modules put headlines into the plan, through the same gate as a person.

use ever_pinler_content_api::{
    AddedHeadline, ContentPlan, HeadlinesAdded, HeadlinesAsked, NewHeadline, SkippedHeadline,
};
use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError};
use ever_pinler_core::problem::Problem;
use ever_pinler_core::transaction::Transaction;
use ever_pinler_db::{TenantTxn, unanswered};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_projects_api::Projects;
use serde_json::{Map, Value};

use crate::adding::add;

pub(crate) struct ContentService(pub(crate) ModuleContext);

#[async_trait]
impl ContentPlan for ContentService {
    async fn add_headlines(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        asked: HeadlinesAsked,
    ) -> Answer<Result<HeadlinesAdded, Problem>> {
        asked.check()?;
        let projects = self.0.service::<dyn Projects>(&call.scope()?).await;
        let projects = projects.map_err(|why| CallError::retry("projects", why.to_string()))?;
        if let Err(refused) = projects.find(call, asked.project).await? {
            return Ok(Err(refused));
        }
        let txn = TenantTxn::of_caller(transaction).map_err(unanswered)?;
        let items: Vec<Map<String, Value>> = asked.headlines.iter().map(as_sent).collect();
        let (ids, now) = (self.0.ids(), self.0.now());
        let outcomes = add(txn, asked.project, &items, ids, now).await;
        let outcomes = outcomes.map_err(unanswered)?;
        let mut done = HeadlinesAdded::default();
        for ((index, outcome), one) in (0..).zip(outcomes).zip(asked.headlines) {
            match outcome {
                Ok(row) => done.added.push(AddedHeadline {
                    index,
                    id: row.id,
                    headline: row.headline,
                }),
                Err(why) => done.skipped.push(SkippedHeadline {
                    index,
                    text: one.headline,
                    code: why.refusal.rule.code().to_owned(),
                    reason: why.refusal.reason,
                }),
            }
        }
        Ok(Ok(done))
    }
}

/// The headline as a person would send it.
fn as_sent(new: &NewHeadline) -> Map<String, Value> {
    let text = |text: &Option<String>| text.clone().map_or(Value::Null, Value::String);
    Map::from_iter([
        ("headline".to_owned(), Value::String(new.headline.clone())),
        ("brief".to_owned(), text(&new.brief)),
        ("keyword".to_owned(), text(&new.query)),
    ])
}

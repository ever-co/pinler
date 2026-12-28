// SPDX-License-Identifier: Apache-2.0
//! The fake passes the suite of every operation, in memory and in the JSON form, and the suite names a field that an
//! answer lacks.

use std::sync::Arc;

use async_trait::async_trait;
use ever_pinler_core::contract::{Answer, Contract, Endpoint, Envelope, PieceSink};
use ever_pinler_research_data_api::testing::conformance::{self, Bench, PROJECT};
use ever_pinler_research_data_api::testing::{FakeResearchData, Sample};
use ever_pinler_research_data_api::{ProjectId, ResearchData};
use ever_pinler_test_utils::{call_in, two_workspaces};
use serde_json::Value;

/// The fake as it is.
struct InMemory(FakeResearchData);

#[async_trait]
impl Bench for InMemory {
    fn data(&self) -> Arc<dyn ResearchData> {
        Arc::new(self.0.clone())
    }

    async fn seed(&self) {}
}

/// The fake behind its JSON form, as a service of an operator would be reached.
struct OverJson(FakeResearchData);

#[async_trait]
impl Bench for OverJson {
    fn data(&self) -> Arc<dyn ResearchData> {
        let served: Arc<dyn ResearchData> = Arc::new(self.0.clone());
        <dyn ResearchData as Contract>::remote(<dyn ResearchData as Contract>::endpoint(served))
    }

    async fn seed(&self) {}
}

macro_rules! both_forms {
    ($($operation:ident),+ $(,)?) => {
        $(
            #[tokio::test]
            async fn $operation() {
                conformance::$operation(&InMemory(FakeResearchData::sample())).await;
                conformance::$operation(&OverJson(FakeResearchData::sample())).await;
            }
        )+
    };
}

both_forms!(
    cited_sites,
    site_readings,
    classified_answers,
    bucket_counts,
    cited_pages,
    cited_page,
    completed_runs,
    run,
    audit_headers,
    audit_page,
    audit_evidence,
    answers_after,
    rank_spans,
);

#[tokio::test]
async fn the_fake_keeps_what_it_was_asked() {
    let fake = FakeResearchData::sample();
    let [acme, _] = two_workspaces();
    let sites = fake.cited_sites(&call_in(&acme), PROJECT).await;
    sites.expect("an answer").expect("the sites");
    let asked = fake.asked();
    assert_eq!(asked, [format!("cited-sites \"{PROJECT}\"")]);
}

#[test]
fn the_file_holds_what_a_module_stores() {
    let sample = Sample::built_in();
    assert_eq!(sample.projects.len(), 2);
    assert_eq!(sample.runs.len(), 11);
    let unknown = sample.runs.iter().find(|run| {
        let projects: Vec<ProjectId> = sample.projects.iter().map(|one| one.id).collect();
        !projects.contains(&run.project)
    });
    assert_eq!(unknown, None, "every run belongs to a project of the file");
    assert!(FakeResearchData::from_file("{}").is_err());
}

/// Takes one member out of every object of every answer: an implementation that forgot a field.
struct Forgetful {
    inner: Arc<dyn Endpoint>,
    member: &'static str,
}

fn forget(value: &mut Value, member: &str) {
    match value {
        Value::Object(object) => {
            object.remove(member);
            object.values_mut().for_each(|inner| forget(inner, member));
        }
        Value::Array(items) => items.iter_mut().for_each(|inner| forget(inner, member)),
        _ => {}
    }
}

#[async_trait]
impl Endpoint for Forgetful {
    async fn call(&self, envelope: Envelope, pieces: &mut dyn PieceSink) -> Answer<Value> {
        let mut answer = self.inner.call(envelope, pieces).await?;
        forget(&mut answer, self.member);
        Ok(answer)
    }
}

struct ForgetfulBench(&'static str);

#[async_trait]
impl Bench for ForgetfulBench {
    fn data(&self) -> Arc<dyn ResearchData> {
        let served: Arc<dyn ResearchData> = Arc::new(FakeResearchData::sample());
        let inner = <dyn ResearchData as Contract>::endpoint(served);
        let forgetful = Arc::new(Forgetful {
            inner,
            member: self.0,
        });
        <dyn ResearchData as Contract>::remote(forgetful)
    }

    async fn seed(&self) {}
}

#[tokio::test]
async fn a_missing_field_fails_by_its_name() {
    let run = tokio::spawn(async { conformance::cited_sites(&ForgetfulBench("citations")).await });
    let failed = run.await.expect_err("the suite fails");
    let panic = failed.into_panic();
    let message = panic.downcast_ref::<String>().cloned().unwrap_or_default();
    assert!(message.contains("missing field `citations`"), "{message}");

    let run =
        tokio::spawn(async { conformance::answers_after(&ForgetfulBench("captured_by")).await });
    let failed = run.await.expect_err("the suite fails");
    let message = failed.into_panic().downcast_ref::<String>().cloned();
    let message = message.unwrap_or_default();
    assert!(message.contains("missing field `captured_by`"), "{message}");
}

// SPDX-License-Identifier: Apache-2.0
//! What every judge holds to.
//!
//! ```ignore
//! #[tokio::test]
//! async fn it_keeps_the_rules_of_a_judge() {
//!     conformance::judge(&RecordedBench::new()).await;
//! }
//! ```

use std::sync::Arc;

use ever_pinler_core::contract::{Call, Nothing};
use ever_pinler_plugin_api::testing::forms::{Form, both_forms};
use ever_pinler_test_utils::{call_in, two_workspaces};

use crate::{Candidate, JudgeRequest, JudgedCompany, Verdict, VisibilityJudge, verdict_problems};

/// One answer a judge must rule on.
#[derive(Debug, Clone, PartialEq)]
pub struct Case {
    /// What it shows, for the message of a failure.
    pub name: String,
    /// The request.
    pub request: JudgeRequest,
    /// The verdicts it must give, where the bench knows them.
    pub verdicts: Option<Vec<Verdict>>,
}

/// What the suite needs of the judge it tests.
pub trait Bench: Send + Sync {
    /// The judge under test, its model played by the bench.
    fn judge(&self) -> Arc<dyn VisibilityJudge>;

    /// The answers it rules on.
    fn cases(&self) -> Vec<Case>;
}

fn call() -> Call {
    let [workspace, _] = two_workspaces();
    call_in(&workspace)
}

/// A company with one candidate per passage, numbered from `first`.
#[must_use]
pub fn company(id: &str, name: &str, passages: &[&str], first: u32) -> JudgedCompany {
    let candidates = (first..)
        .zip(passages)
        .map(|(number, passage)| Candidate {
            number,
            start: 0,
            end: u32::try_from(passage.chars().count()).expect("a short passage"),
            text: (*passage).to_owned(),
        })
        .collect();
    JudgedCompany {
        id: id.to_owned(),
        names: vec![name.to_owned()],
        domains: vec![format!("{}.test", id.to_ascii_lowercase())],
        description: format!("{name}, a made-up company."),
        candidates,
    }
}

/// Runs the whole suite against one judge, in both forms.
pub async fn judge(bench: &dyn Bench) {
    for (form, judge) in both_forms::<dyn VisibilityJudge>(bench.judge()) {
        let version = its_version_holds(&*judge, form).await;
        for case in bench.cases() {
            it_rules_on_the_case(&*judge, &case, &version, form).await;
        }
        a_company_without_candidates_needs_no_verdict(&*judge, form).await;
    }
}

async fn its_version_holds(judge: &dyn VisibilityJudge, form: Form) -> crate::JudgeVersion {
    let version = judge.version(&call(), Nothing {}).await.expect("a version");
    assert!(
        !version.version.trim().is_empty(),
        "{form:?}: an empty version"
    );
    let again = judge.version(&call(), Nothing {}).await.expect("a version");
    assert_eq!(
        version, again,
        "{form:?}: the version is the same each time"
    );
    version
}

async fn it_rules_on_the_case(
    judge: &dyn VisibilityJudge,
    case: &Case,
    version: &crate::JudgeVersion,
    form: Form,
) {
    let name = &case.name;
    let judged = judge.judge(&call(), case.request.clone()).await;
    let judged = judged.unwrap_or_else(|error| panic!("{form:?} {name}: {error:?}"));
    let problems = verdict_problems(&case.request, &judged);
    assert_eq!(problems, Vec::<String>::new(), "{form:?} {name}");
    assert_eq!(
        judged.version, version.version,
        "{form:?} {name}: the version it says"
    );
    assert_eq!(judged.by_name_only, version.by_name_only, "{form:?} {name}");
    if let Some(verdicts) = &case.verdicts {
        assert_eq!(&judged.verdicts, verdicts, "{form:?} {name}");
    }
}

async fn a_company_without_candidates_needs_no_verdict(judge: &dyn VisibilityJudge, form: Form) {
    let request = JudgeRequest {
        answer: "Nothing about anybody.".to_owned(),
        language: Some("en".to_owned()),
        companies: vec![company("acme", "Acme", &[], 1)],
    };
    let judged = judge
        .judge(&call(), request.clone())
        .await
        .expect("verdicts");
    assert_eq!(
        verdict_problems(&request, &judged),
        Vec::<String>::new(),
        "{form:?}"
    );
    assert!(
        judged.verdicts.is_empty(),
        "{form:?}: a verdict without a candidate"
    );
}

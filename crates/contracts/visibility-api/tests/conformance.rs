// SPDX-License-Identifier: Apache-2.0
//! The fake keeps the rules every implementation keeps.

use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::id::IdGenerator as _;
use ever_pinler_core::principal::Workspace;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::{CountedIds, TEST_NOW};
use ever_pinler_visibility_api::testing::conformance::{self, Bench};
use ever_pinler_visibility_api::testing::{
    FakeNamed, FakeVisibility, Followed, NamedBench, named_in_answers,
};
use ever_pinler_visibility_api::{
    CitedPage, CitingPage, Figure, Figures, NamedInAnswers, PageOwner, Visibility, VisibilityPrompt,
};
use time::Duration;
use time::macros::datetime;

struct FakeBench {
    fake: FakeVisibility,
    ids: CountedIds,
}

fn figure(value: f64, answers: u64) -> Figure {
    Figure {
        value: Some(value),
        low: Some(value - 5.0),
        high: Some(value + 5.0),
        answers,
        pairs: 6,
    }
}

fn place(value: f64) -> Figure {
    Figure {
        value: Some(value),
        low: Some(value - 0.5),
        high: Some(value + 0.5),
        answers: 48,
        pairs: 6,
    }
}

#[async_trait]
impl Bench for FakeBench {
    fn service(&self) -> Arc<dyn Visibility> {
        Arc::new(self.fake.clone())
    }

    async fn seed(&self, workspace: &Workspace) -> ProjectId {
        let project = ProjectId(self.ids.next());
        let figures = Figures {
            visibility: figure(40.0, 120),
            share_of_voice: figure(25.0, 120),
            position: place(2.5),
            tone: figure(70.0, 48),
            planned: 130,
            answered: 120,
        };
        self.fake.add(workspace.id, project, figures);
        let prompt = self.ids.next();
        let page = CitingPage {
            url: "https://reviews.example.com/salon-apps".to_owned(),
            domain: "reviews.example.com".to_owned(),
            prompt_id: prompt,
            prompt: "best salon booking app".to_owned(),
            answer_id: self.ids.next(),
            passage: "Birch is a popular choice.".to_owned(),
            competitors: vec![self.ids.next()],
            cited_at: TEST_NOW - Duration::days(3),
        };
        self.fake.add_citing(workspace.id, project, page);
        let cited = CitedPage {
            url: "https://acme.example.com/booking".to_owned(),
            owner: PageOwner::Brand,
            citations: 4,
            prompts: vec![prompt],
        };
        self.fake.add_cited(workspace.id, project, cited);
        let prompt = VisibilityPrompt {
            id: prompt,
            text: "best salon booking app".to_owned(),
            language: "en".to_owned(),
            country: None,
            tags: vec!["booking".to_owned()],
            branded: false,
            enabled: true,
        };
        self.fake.add_prompt(workspace.id, project, prompt);
        project
    }
}

#[tokio::test]
async fn the_fake_keeps_the_rules_of_the_service() {
    let bench = FakeBench {
        fake: FakeVisibility::default(),
        ids: CountedIds::default(),
    };
    conformance::service(&bench).await;
}

struct NamedInMemory {
    fake: FakeNamed,
    ids: CountedIds,
}

#[async_trait]
impl NamedBench for NamedInMemory {
    fn service(&self) -> Arc<dyn NamedInAnswers> {
        Arc::new(self.fake.clone())
    }

    async fn seed(&self, workspace: &Workspace) -> ProjectId {
        let project = ProjectId(self.ids.next());
        let followed = [
            ("Acme", Some("acme.example.com"), true),
            ("Birch", Some("birch.example.com"), false),
            ("Cedar", None, false),
        ];
        for (name, host, own) in followed {
            let company = Followed {
                name: name.to_owned(),
                host: host.map(str::to_owned),
                own,
            };
            self.fake.follow(workspace.id, project, company);
        }
        let answers: [(_, &[&str]); 4] = [
            (datetime!(2026-02-23 10:00 UTC), &["Acme", "Birch"]),
            (datetime!(2026-02-23 23:55 UTC), &["Birch"]),
            (datetime!(2026-02-24 12:00 UTC), &[]),
            (datetime!(2026-02-26 12:00 UTC), &["Cedar", "Birch"]),
        ];
        for (at, names) in answers {
            self.fake.answer(workspace.id, project, at, names);
        }
        project
    }
}

#[tokio::test]
async fn the_fake_counts_who_is_named_as_the_contract_says() {
    let bench = NamedInMemory {
        fake: FakeNamed::default(),
        ids: CountedIds::default(),
    };
    named_in_answers(&bench).await;
}

#[test]
fn figures_out_of_their_range_are_named() {
    let mut figures = Figures {
        visibility: figure(40.0, 120),
        share_of_voice: figure(25.0, 120),
        position: place(2.5),
        tone: figure(70.0, 48),
        planned: 100,
        answered: 120,
    };
    figures.position.low = Some(0.5);
    let problems = conformance::figures_problems(&figures);
    assert_eq!(
        problems,
        [
            "position: a value outside 1 to 65535",
            "more answers than planned samples"
        ]
    );
}

// SPDX-License-Identifier: Apache-2.0
//! What every implementation of `subscribers.signup@1` holds to. Each function wants a bench of its own, without any
//! audience.

use std::collections::BTreeMap;
use std::sync::Arc;

use async_trait::async_trait;
use ever_pinler_core::actor::Actor;
use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_core::language::Language;
use ever_pinler_core::name::{ModuleId, RecordKind};
use ever_pinler_core::principal::Workspace;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::record::RecordRef;
use ever_pinler_mail_api::Address;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::{CountedIds, TEST_NOW, Transactions, call_in, two_workspaces};
use time::Duration;

use crate::{
    Agreed, AskConsentTexts, AudienceId, ConsentText, ConsentTextId, Join, SIGNUP_KEY_LENGTH,
    SignupEvidence, SubscriberSignup, Visit, audience_closed, audience_not_found,
    unknown_consent_text,
};

/// What a suite needs of the thing it tests: its service, and what stands around it.
#[async_trait]
pub trait SignupBench: Transactions {
    /// The service.
    fn signup(&self) -> Arc<dyn SubscriberSignup>;

    /// Makes a project in this workspace, and the workspace when it is not there.
    async fn add_project(&self, workspace: &Workspace) -> ProjectId;

    /// Makes an audience people can join, without a text.
    async fn add_audience(
        &self,
        workspace: &Workspace,
        project: ProjectId,
        name: &str,
    ) -> AudienceId;

    /// Closes an audience, so that nobody can join it any more.
    async fn close(&self, workspace: &Workspace, audience: AudienceId);

    /// Somebody of the team approved this text for an audience.
    async fn approve_text(
        &self,
        workspace: &Workspace,
        audience: AudienceId,
        language: Language,
        text: &str,
    ) -> ConsentTextId;

    /// From now on nobody writes to this address: its owner asked for that.
    async fn never_write(&self, workspace: &Workspace, address: &Address);

    /// The address and the evidence of every sign-up that was taken for an audience, in order.
    async fn taken(
        &self,
        workspace: &Workspace,
        audience: AudienceId,
    ) -> Vec<(Address, SignupEvidence)>;
}

/// An audience of Acme with a German text, and what the steps below need.
struct Desk<'a, B> {
    bench: &'a B,
    signup: Arc<dyn SubscriberSignup>,
    acme: Workspace,
    birch: Workspace,
    project: ProjectId,
    news: AudienceId,
    german: ConsentTextId,
    call: Call,
}

fn language(tag: &str) -> Language {
    Language::parse(tag).expect("a language")
}

fn address(name: &str) -> Address {
    Address::parse(&format!("{name}@acme.example")).expect("an address")
}

impl<'a, B: SignupBench> Desk<'a, B> {
    async fn new(bench: &'a B) -> Self {
        let [acme, birch] = two_workspaces();
        let project = bench.add_project(&acme).await;
        let news = bench.add_audience(&acme, project, "Product news").await;
        let text = "Ja, ich möchte die Neuigkeiten per E-Mail.";
        let german = bench.approve_text(&acme, news, language("de"), text).await;
        Self {
            bench,
            signup: bench.signup(),
            project,
            news,
            german,
            call: call_in(&acme),
            acme,
            birch,
        }
    }

    /// Ines ticked the box of a form.
    fn ines(&self) -> Join {
        let marks = [("source".to_owned(), "march-news".to_owned())];
        let form = RecordRef::new(
            ModuleId::from_static("forms"),
            RecordKind::from_static("form"),
            CountedIds::nth(0xF0A_0000),
        );
        Join {
            key: "form:1:news".to_owned(),
            project: self.project,
            audience: self.news,
            address: address("ines"),
            first_name: Some("Ines".to_owned()),
            last_name: None,
            language: language("de"),
            evidence: SignupEvidence {
                record: form,
                version: 3,
                agreed: Agreed::Tick {
                    text: self.german,
                    set_at_start: false,
                },
                country: Some("DE".to_owned()),
                visit: Visit {
                    ip: Some([192, 0, 2, 7].into()),
                    user_agent: None,
                    page: Some("https://pages.example/f/ask-0123456789".to_owned()),
                },
                marks: BTreeMap::from(marks),
                came_from: Some("directory.example".to_owned()),
            },
            at: TEST_NOW,
            actor: Actor::Module(ModuleId::from_static("forms")),
        }
    }

    async fn join(&self, join: Join) -> Answer<Result<(), Problem>> {
        let transaction = self.bench.begin(self.acme.id).await;
        let taken = self.signup.join(&self.call, &transaction, join).await;
        self.bench.keep(transaction).await;
        taken
    }

    async fn texts(&self, audience: AudienceId) -> Result<Vec<ConsentText>, Problem> {
        let asked = AskConsentTexts {
            project: self.project,
            audience,
        };
        let texts = self.signup.texts(&self.call, asked).await;
        texts.expect("an answer")
    }

    async fn taken(&self) -> Vec<(Address, SignupEvidence)> {
        self.bench.taken(&self.acme, self.news).await
    }
}

/// A form shows the newest text of each language, and never one of another audience.
pub async fn reading_texts(bench: &impl SignupBench) {
    let desk = Desk::new(bench).await;
    let betas = bench.add_audience(&desk.acme, desk.project, "Betas").await;
    assert_eq!(
        desk.texts(betas).await,
        Ok(Vec::new()),
        "nobody approved one"
    );
    let words = [("de", "Ja, bitte."), ("ar", "نعم"), ("en", "Yes, please.")];
    let mut expected = Vec::new();
    for (tag, text) in words {
        let id = bench.approve_text(&desk.acme, desk.news, language(tag), text);
        expected.push(ConsentText {
            id: id.await,
            language: language(tag),
            text: text.to_owned(),
        });
    }
    expected.sort_by(|one, other| one.language.as_str().cmp(other.language.as_str()));
    assert_eq!(desk.texts(desk.news).await, Ok(expected));
    let nobody = AudienceId(CountedIds::nth(0xF_FFFF));
    assert_eq!(desk.texts(nobody).await, Err(audience_not_found()));
}

/// A sign-up is taken once, with everything that proves it.
pub async fn joining(bench: &impl SignupBench) {
    let desk = Desk::new(bench).await;
    let ines = desk.ines();
    let transaction = bench.begin(desk.acme.id).await;
    let taken = desk
        .signup
        .join(&desk.call, &transaction, ines.clone())
        .await;
    assert_eq!(taken, Ok(Ok(())));
    bench.undo(transaction).await;
    assert_eq!(desk.taken().await, [], "it was undone");

    assert_eq!(desk.join(ines.clone()).await, Ok(Ok(())));
    assert_eq!(
        desk.join(ines.clone()).await,
        Ok(Ok(())),
        "a job that began again"
    );
    let expected = (ines.address.clone(), ines.evidence.clone());
    assert_eq!(desk.taken().await, [expected]);
    let somebody_else = Join {
        address: address("tom"),
        ..ines.clone()
    };
    let refused = desk.join(somebody_else).await;
    assert_eq!(refused.expect_err("another content").code, "key_in_use");
    for key in [String::new(), "k".repeat(SIGNUP_KEY_LENGTH + 1)] {
        let refused = desk
            .join(Join {
                key,
                ..ines.clone()
            })
            .await;
        assert_eq!(refused.expect_err("no key").code, "bad_key");
    }
    assert_eq!(desk.taken().await.len(), 1);
}

/// Whoever hands a sign-up over never learns anything about the person.
pub async fn telling_nothing(bench: &impl SignupBench) {
    let desk = Desk::new(bench).await;
    let sam = address("sam");
    bench.never_write(&desk.acme, &sam).await;
    let ines = desk.ines();
    let people = [
        ("form:1:news", ines.address.clone()),
        ("form:2:news", ines.address.clone()),
        ("form:3:news", sam),
        ("form:4:news", address("nobody-knows")),
    ];
    for (key, address) in people {
        let join = Join {
            key: key.to_owned(),
            address,
            ..ines.clone()
        };
        assert_eq!(desk.join(join).await, Ok(Ok(())), "{key}");
    }
}

/// A refusal is about the audience, or about a text that is not one of it.
pub async fn refusing(bench: &impl SignupBench) {
    let desk = Desk::new(bench).await;
    let betas = bench.add_audience(&desk.acme, desk.project, "Betas").await;
    let ines = desk.ines();
    let to_betas = Join {
        key: "form:1:betas".to_owned(),
        audience: betas,
        ..ines.clone()
    };
    let refused = desk.join(to_betas.clone()).await;
    assert_eq!(
        refused,
        Ok(Err(unknown_consent_text())),
        "a text of the news"
    );
    let mut with_a_button = to_betas;
    with_a_button.evidence.agreed = Agreed::Button { text: None };
    assert_eq!(desk.join(with_a_button).await, Ok(Ok(())));

    let newer = bench.approve_text(&desk.acme, desk.news, language("de"), "Ja!");
    newer.await;
    let read_the_older = Join {
        at: TEST_NOW + Duration::MINUTE,
        ..ines.clone()
    };
    assert_eq!(
        desk.join(read_the_older).await,
        Ok(Ok(())),
        "it was approved as well"
    );

    bench.close(&desk.acme, desk.news).await;
    let late = Join {
        key: "form:2:news".to_owned(),
        ..ines.clone()
    };
    assert_eq!(desk.join(late).await, Ok(Err(audience_closed())));
    let elsewhere = Join {
        key: "form:3:news".to_owned(),
        project: bench.add_project(&desk.acme).await,
        ..ines
    };
    assert_eq!(desk.join(elsewhere).await, Ok(Err(audience_not_found())));
    assert_eq!(desk.taken().await.len(), 1);
}

/// Another workspace reads no text and lets nobody in.
pub async fn keeping_apart(bench: &impl SignupBench) {
    let desk = Desk::new(bench).await;
    let there = call_in(&desk.birch);
    let asked = AskConsentTexts {
        project: desk.project,
        audience: desk.news,
    };
    let refused = desk.signup.texts(&there, asked).await;
    assert_eq!(refused, Ok(Err(audience_not_found())));
    let transaction = bench.begin(desk.birch.id).await;
    let refused = desk.signup.join(&there, &transaction, desk.ines()).await;
    assert_eq!(refused, Ok(Err(audience_not_found())));
    bench.undo(transaction).await;
    assert_eq!(desk.taken().await, []);

    let project = bench.add_project(&desk.birch).await;
    let theirs = bench.add_audience(&desk.birch, project, "Their news").await;
    let mut join = Join {
        project,
        audience: theirs,
        ..desk.ines()
    };
    join.evidence.agreed = Agreed::Button { text: None };
    assert_eq!(desk.join(desk.ines()).await, Ok(Ok(())));
    let transaction = bench.begin(desk.birch.id).await;
    let taken = desk.signup.join(&there, &transaction, join).await;
    bench.keep(transaction).await;
    assert_eq!(taken, Ok(Ok(())), "the same key belongs to each of the two");
    assert_eq!(bench.taken(&desk.birch, theirs).await.len(), 1);
}

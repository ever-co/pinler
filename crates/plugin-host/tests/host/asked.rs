// SPDX-License-Identifier: Apache-2.0
//! What modules declare for a feature that works with all of them: the feature asks, each module answers in its own
//! context, and one that fails keeps nobody from the answers of the others.

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{ContractRef, Nothing};
use ever_pinler_core::declaration::Declaration;
use ever_pinler_core::name::{DeclName, ModuleId};
use ever_pinler_core::principal::WorkspaceKind;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::TenantTxn;
use ever_pinler_db::testing::TestDatabase;
use ever_pinler_http::ApiResult;
use ever_pinler_module_api::{Answers, Module, ModuleContext, ServiceRegistrar, Unavailable};
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_host::Registry;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::support::{VERSION, module, start};

const RANG: DeclName = DeclName::from_static("bells.rang");
const STILL: DeclName = DeclName::from_static("bells.still");
const TICKED: DeclName = DeclName::from_static("clock.ticked");

/// A start of something: what a module noticed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
struct Start {
    name: DeclName,
    words: String,
}

/// How often it happened in the last days.
#[derive(Debug, Serialize, Deserialize, JsonSchema)]
struct InDays {
    days: u64,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
struct Times {
    times: u64,
    by: String,
}

impl Declaration for Start {
    const DECLARATION: ContractRef = ContractRef::from_static("example.start", 1);
    type Asked = InDays;
    type Answer = Times;

    fn name(&self) -> &DeclName {
        &self.name
    }
}

/// A fact, which says everything with its name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
struct Fact {
    name: DeclName,
}

impl Declaration for Fact {
    const DECLARATION: ContractRef = ContractRef::from_static("example.fact", 1);
    type Asked = Nothing;
    type Answer = Nothing;

    fn name(&self) -> &DeclName {
        &self.name
    }
}

/// So many times a day.
struct ADay(u64);

#[async_trait]
impl Answers<Start> for ADay {
    async fn answer(
        &self,
        cx: &ModuleContext,
        _: &TenantScope,
        asked: &InDays,
    ) -> ApiResult<Times> {
        Ok(Times {
            times: self.0 * asked.days,
            by: cx.module().to_string(),
        })
    }

    async fn answer_within(
        &self,
        cx: &ModuleContext,
        txn: &TenantTxn,
        asked: &InDays,
    ) -> ApiResult<Times> {
        let mut times = self.answer(cx, txn.scope(), asked).await?;
        times.by += ", within";
        Ok(times)
    }
}

/// Answers never, or not with what it was asked.
enum Trouble {
    Silent,
    Refuses,
}

#[async_trait]
impl Answers<Start> for Trouble {
    async fn answer(&self, _: &ModuleContext, _: &TenantScope, _: &InDays) -> ApiResult<Times> {
        match self {
            Self::Silent => std::future::pending().await,
            Self::Refuses => Err(Problem::conflict("stopped", "The clock stands still.").into()),
        }
    }
}

struct Bells;

impl Module for Bells {
    fn id(&self) -> ModuleId {
        ModuleId::from_static("bells")
    }

    fn manifest(&self) -> Manifest {
        let manifest = Manifest::module(self.id(), "Bells", "Rings.", VERSION);
        manifest.declares::<Start>().declares::<Fact>()
    }

    fn services(&self, registrar: &mut ServiceRegistrar) {
        registrar.declares(began(RANG, "A bell rings"), ADay(3));
        registrar.declares(began(STILL, "A bell is still"), Trouble::Silent);
        let fact = DeclName::from_static("bells.loud");
        registrar.says(Fact { name: fact });
    }
}

struct Clock;

impl Module for Clock {
    fn id(&self) -> ModuleId {
        ModuleId::from_static("clock")
    }

    fn manifest(&self) -> Manifest {
        Manifest::module(self.id(), "Clock", "Ticks.", VERSION).declares::<Start>()
    }

    fn services(&self, registrar: &mut ServiceRegistrar) {
        registrar.declares(began(TICKED, "The clock ticks"), Trouble::Refuses);
    }
}

fn began(name: DeclName, words: &str) -> Start {
    Start {
        name,
        words: words.to_owned(),
    }
}

fn registry() -> Registry {
    let registry = Registry::default().module(Bells).module(Clock);
    registry.module(module("search"))
}

fn rang(times: u64) -> Times {
    Times {
        times,
        by: "bells".to_owned(),
    }
}

#[tokio::test(start_paused = true)]
async fn every_module_is_asked_and_one_that_fails_stops_no_other() {
    let registry = registry();
    assert_eq!(registry.problems(&VERSION), Vec::<String>::new());
    let running = start(&registry, &[]).expect("a host");
    let scope = running.records.add(WorkspaceKind::Team);
    let search = running.context("search");
    let starts = search.declared::<Start>(&scope);

    let told = starts.ask(&InDays { days: 7 }).await.expect("the answers");
    let told: Vec<_> = told
        .iter()
        .map(|one| (&one.what.name, &one.answer))
        .collect();
    let silent = Unavailable::failed("no answer in 2 seconds");
    let refused = Unavailable::failed("The clock stands still.");
    let expected = [
        (&RANG, &Ok(rang(21))),
        (&STILL, &Err(silent)),
        (&TICKED, &Err(refused)),
    ];
    assert_eq!(told, expected);

    let only_the_bell = |start: &Start| (start.name == RANG).then_some(InDays { days: 1 });
    let told = starts.ask_each(only_the_bell).await.expect("the answers");
    let [one] = told.as_slice() else {
        panic!("one is asked, not {}", told.len());
    };
    assert_eq!((one.module.as_str(), &one.answer), ("bells", &Ok(rang(3))));

    let switch = |part: &mut ever_pinler_plugin_host::SavedPart| part.on = Some(false);
    running.records.change(&scope, "bells", switch);
    let told = starts.ask_each(only_the_bell).await.expect("the answers");
    assert_eq!(told[0].answer, Err(Unavailable::SwitchedOff));
}

#[tokio::test]
async fn what_is_said_is_read_without_asking() {
    let running = start(&registry(), &[]).expect("a host");
    let scope = running.records.add(WorkspaceKind::Team);
    let switch = |part: &mut ever_pinler_plugin_host::SavedPart| part.on = Some(false);
    running.records.change(&scope, "clock", switch);
    let search = running.context("search");
    let starts = search.declared::<Start>(&scope).all().await;
    let starts = starts.expect("the starts");
    let said: Vec<_> = starts
        .iter()
        .map(|one| (one.module.as_str(), one.on, one.what.words.as_str()))
        .collect();
    let expected = [
        ("bells", true, "A bell rings"),
        ("bells", true, "A bell is still"),
        ("clock", false, "The clock ticks"),
    ];
    assert_eq!(said, expected);
    let facts = search.declared::<Fact>(&scope);
    assert_eq!(facts.all().await.expect("the facts").len(), 1);
    let told = facts.ask(&Nothing {}).await.expect("the answers");
    assert!(told[0].answer.is_ok(), "nothing more to say");
}

#[tokio::test]
async fn one_is_asked_by_its_name_also_inside_a_transaction() {
    let database = TestDatabase::migrated([]).await;
    let db = database.app().await;
    let running = start(&registry(), &[]).expect("a host");
    let scope = running.records.add(WorkspaceKind::Team);
    let txn = db.tenant_txn(&scope).await.expect("a transaction");
    let search = running.context("search");
    let starts = search.declared::<Start>(&scope);
    let day = InDays { days: 1 };

    let told = starts.ask_one(&RANG, &day).await.expect("an answer");
    assert_eq!(told, rang(3));
    let within = starts.ask_one_within(&txn, &RANG, &day).await;
    assert_eq!(within.expect("an answer").by, "bells, within");

    let refused = starts.ask_one(&TICKED, &day).await;
    assert_eq!(refused.expect_err("a refusal").problem.code, "stopped");
    let refused = starts.ask_one_within(&txn, &TICKED, &day).await;
    let log = refused.expect_err("not in this way").log;
    let expected = "example.start@1 does not work inside a transaction";
    assert_eq!(log.as_deref(), Some(expected));

    let unknown = DeclName::from_static("bells.unknown");
    for name in [unknown, DeclName::from_static("absent.start")] {
        let refused = starts.ask_one(&name, &day).await;
        let problem = refused.expect_err("nobody declared it").problem;
        assert_eq!(problem.code, "not_available", "{name}");
    }
    let other = running.records.add(WorkspaceKind::Team);
    let elsewhere = search.declared::<Start>(&other);
    let refused = elsewhere.ask_one_within(&txn, &RANG, &day).await;
    let log = refused.expect_err("another workspace").log;
    let expected = "the transaction belongs to another workspace";
    assert_eq!(log.as_deref(), Some(expected));
}

// SPDX-License-Identifier: Apache-2.0
//! What every answer engine holds to.
//!
//! ```ignore
//! #[tokio::test]
//! async fn it_keeps_the_rules_of_an_engine() {
//!     conformance::engine(&RecordedBench::new()).await;
//! }
//! ```

use std::sync::Arc;

use async_trait::async_trait;
use ever_pinler_core::contract::{Call, Failure, Nothing};
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::testing::forms::{Form, both_forms};
use ever_pinler_test_utils::{call_in, two_workspaces};

use crate::{
    AnswerEngine, Asked, Collected, Market, Mode, NO_SLOW_MODE, Question, QuestionPlan, Route,
    Routes, Ticket, UNKNOWN_ENGINE, answer_problems, question_problem, route_problems,
};

/// What asking a case gives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ran {
    /// This.
    Asked(Asked),
    /// An error of this kind, for the log only.
    Fails(Failure),
}

/// One question a plugin must answer as recorded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Case {
    /// What it shows, for the message of a failure.
    pub name: String,
    /// The question.
    pub question: Question,
    /// What the plan answers, or the sentence a person reads when it refuses the question.
    pub plan: Result<QuestionPlan, String>,
    /// What asking gives, for a case whose plan holds.
    pub ask: Option<Ran>,
}

impl Case {
    /// A fast question to this route from the market every case uses, planned as free until [`Case::plans`] says more.
    #[must_use]
    pub fn new(name: &str, engine: &str, prompt: &str) -> Self {
        Self {
            name: name.to_owned(),
            question: Question {
                engine: engine.to_owned(),
                prompt: prompt.to_owned(),
                market: sample_market(),
                mode: Mode::Fast,
            },
            plan: Ok(QuestionPlan {
                price_micros: 0,
                seconds: 0,
                default_place: false,
            }),
            ask: None,
        }
    }

    /// Asked from this market.
    #[must_use]
    pub fn from(mut self, market: Market) -> Self {
        self.question.market = market;
        self
    }

    /// Asked in this mode.
    #[must_use]
    pub const fn mode(mut self, mode: Mode) -> Self {
        self.question.mode = mode;
        self
    }

    /// Its plan.
    #[must_use]
    pub fn plans(mut self, plan: QuestionPlan) -> Self {
        self.plan = Ok(plan);
        self
    }

    /// Its plan refuses the question with this sentence, and nothing is asked.
    #[must_use]
    pub fn refuses(mut self, sentence: &str) -> Self {
        self.plan = Err(sentence.to_owned());
        self.ask = None;
        self
    }

    /// Asking gives this.
    #[must_use]
    pub fn asks(mut self, ran: Ran) -> Self {
        self.ask = Some(ran);
        self
    }
}

/// The market every case is asked from unless it says otherwise.
#[must_use]
pub fn sample_market() -> Market {
    Market::new("GB", "en")
}

/// What the suite needs of the plugin it tests.
#[async_trait]
pub trait Bench: Send + Sync {
    /// The engine under test, with made-up settings, its supplier played by the bench.
    fn engine(&self) -> Arc<dyn AnswerEngine>;

    /// Its manifest.
    fn manifest(&self) -> Manifest;

    /// The cases it answers. Together they ask every route of the engine.
    fn cases(&self) -> Vec<Case>;

    /// Makes the supplier ready for one case. An engine that calls nobody needs nothing.
    async fn before(&self, case: &Case) {
        let _ = case;
    }
}

fn call() -> Call {
    let [workspace, _] = two_workspaces();
    call_in(&workspace)
}

/// Runs the whole suite against one engine, in both forms.
pub async fn engine(bench: &dyn Bench) {
    let manifest = bench.manifest();
    for (form, engine) in both_forms::<dyn AnswerEngine>(bench.engine()) {
        let routes = its_routes_hold(&*engine, form).await;
        every_route_has_a_case(bench, &routes);
        for case in bench.cases() {
            bench.before(&case).await;
            let route = routes.find(&case.question.engine);
            it_plans_the_case(&*engine, route, &case, form).await;
            if let Some(route) = route {
                it_asks_the_case(&*engine, route, &case, form).await;
            }
        }
        it_knows_its_routes_by_their_own_keys(&*engine, form).await;
        a_slow_question_needs_a_slow_mode(&*engine, &routes, form).await;
        an_unknown_ticket_is_refused(&*engine, &routes, form).await;
        it_leaves_configured_to_the_host_unless_it_says_otherwise(&*engine, &manifest, form).await;
    }
}

async fn its_routes_hold(engine: &dyn AnswerEngine, form: Form) -> Routes {
    let routes = engine.routes(&call(), Nothing {}).await;
    let routes = routes.unwrap_or_else(|error| panic!("{form:?}: no routes: {error:?}"));
    assert_eq!(route_problems(&routes), Vec::<String>::new(), "{form:?}");
    let again = engine.routes(&call(), Nothing {}).await.expect("routes");
    assert_eq!(routes, again, "{form:?}: the routes are the same each time");
    routes
}

fn every_route_has_a_case(bench: &dyn Bench, routes: &Routes) {
    let cases = bench.cases();
    for route in &routes.routes {
        let asked = cases
            .iter()
            .any(|case| case.question.engine == route.id && case.ask.is_some());
        assert!(asked, "no case asks the route {}", route.id);
    }
}

async fn it_plans_the_case(
    engine: &dyn AnswerEngine,
    route: Option<&Route>,
    case: &Case,
    form: Form,
) {
    let name = &case.name;
    if let Some(sentence) = question_problem(&case.question) {
        let wanted = Err(sentence.to_owned());
        assert_eq!(
            case.plan, wanted,
            "{form:?} {name}: the case must expect the refusal"
        );
    }
    let planned = engine.plan(&call(), case.question.clone()).await;
    match (&case.plan, route) {
        (Ok(plan), Some(route)) => {
            let planned = planned
                .unwrap_or_else(|error| panic!("{form:?} {name}: the plan failed: {error:?}"));
            assert_eq!(&planned, plan, "{form:?} {name}");
            let price = route.price_in(case.question.mode);
            assert_eq!(
                Some(planned.price_micros),
                price,
                "{form:?} {name}: the route's price"
            );
            let far = !route.places.reaches(&case.question.market.country);
            assert_eq!(
                planned.default_place, far,
                "{form:?} {name}: the default place"
            );
        }
        (Ok(_), None) => panic!("{form:?} {name}: a case of a route the engine does not serve"),
        (Err(sentence), _) => {
            let refused = planned.expect_err("a refusal");
            assert_eq!(
                refused.kind,
                Failure::Permanent,
                "{form:?} {name}: a refusal is permanent"
            );
            assert_eq!(refused.person.as_ref(), Some(sentence), "{form:?} {name}");
        }
    }
    let first = engine.plan(&call(), case.question.clone()).await;
    let again = engine.plan(&call(), case.question.clone()).await;
    assert_eq!(
        first, again,
        "{form:?} {name}: a plan calls nobody and answers the same each time"
    );
}

async fn it_asks_the_case(engine: &dyn AnswerEngine, route: &Route, case: &Case, form: Form) {
    let Some(expected) = &case.ask else {
        return;
    };
    let name = &case.name;
    let asked = engine.ask(&call(), case.question.clone()).await;
    match (asked, expected) {
        (Ok(asked), Ran::Asked(wanted)) => {
            assert_eq!(&asked, wanted, "{form:?} {name}");
            match asked {
                Asked::Answered { answer } => {
                    let problems = answer_problems(route, &answer);
                    assert_eq!(problems, Vec::<String>::new(), "{form:?} {name}");
                }
                Asked::Queued { ticket, .. } => {
                    let mode = case.question.mode;
                    assert_eq!(
                        mode,
                        Mode::Slow,
                        "{form:?} {name}: only a slow question waits"
                    );
                    it_collects(engine, route, ticket, name, form).await;
                }
            }
        }
        (Err(error), Ran::Fails(kind)) => {
            assert_eq!(&error.kind, kind, "{form:?} {name}: {error:?}");
            assert_eq!(
                error.person, None,
                "{form:?} {name}: an error of asking is for the log only"
            );
        }
        (asked, _) => panic!("{form:?} {name}: expected {expected:?}, it gave {asked:?}"),
    }
}

async fn it_collects(
    engine: &dyn AnswerEngine,
    route: &Route,
    ticket: String,
    name: &str,
    form: Form,
) {
    let ticket = Ticket {
        engine: route.id.clone(),
        ticket,
    };
    let collected = engine.collect(&call(), ticket).await;
    let collected = collected.unwrap_or_else(|error| panic!("{form:?} {name}: {error:?}"));
    if let Collected::Ready { answer } = collected {
        let problems = answer_problems(route, &answer);
        assert_eq!(
            problems,
            Vec::<String>::new(),
            "{form:?} {name}: the collected answer"
        );
    }
}

async fn it_knows_its_routes_by_their_own_keys(engine: &dyn AnswerEngine, form: Form) {
    for key in ["constructor", "__proto__", "toString", "no-such-route"] {
        let question = Question {
            engine: key.to_owned(),
            prompt: "best salon booking app".to_owned(),
            market: sample_market(),
            mode: Mode::Fast,
        };
        let planned = engine.plan(&call(), question.clone()).await;
        let refused = planned.expect_err("no such route");
        assert_eq!(refused.kind, Failure::Permanent, "{form:?}: plan of {key}");
        assert_eq!(
            refused.person.as_deref(),
            Some(UNKNOWN_ENGINE),
            "{form:?}: plan of {key}"
        );
        let asked = engine.ask(&call(), question).await;
        let refused = asked.expect_err("no such route");
        assert_eq!(refused.kind, Failure::Permanent, "{form:?}: ask of {key}");
    }
}

async fn a_slow_question_needs_a_slow_mode(engine: &dyn AnswerEngine, routes: &Routes, form: Form) {
    let fast_only = routes.routes.iter().filter(|route| !route.has_slow_mode());
    for route in fast_only {
        let question = Question {
            engine: route.id.clone(),
            prompt: "best salon booking app".to_owned(),
            market: sample_market(),
            mode: Mode::Slow,
        };
        let planned = engine.plan(&call(), question).await;
        let refused = planned.expect_err("no slow mode");
        assert_eq!(refused.kind, Failure::Permanent, "{form:?}: {}", route.id);
        assert_eq!(
            refused.person.as_deref(),
            Some(NO_SLOW_MODE),
            "{form:?}: {}",
            route.id
        );
    }
}

async fn an_unknown_ticket_is_refused(engine: &dyn AnswerEngine, routes: &Routes, form: Form) {
    for route in &routes.routes {
        let ticket = Ticket {
            engine: route.id.clone(),
            ticket: "no-such-ticket".to_owned(),
        };
        let collected = engine.collect(&call(), ticket).await;
        let refused = collected.expect_err("no such ticket");
        assert_eq!(refused.kind, Failure::Permanent, "{form:?}: {}", route.id);
    }
}

async fn it_leaves_configured_to_the_host_unless_it_says_otherwise(
    engine: &dyn AnswerEngine,
    manifest: &Manifest,
    form: Form,
) {
    let answer = engine.configured(&call(), Nothing {}).await;
    let configured = answer.expect("an answer without calling anybody");
    if !manifest.answers_configured {
        assert!(
            configured,
            "{form:?}: the host decides from the credentials alone"
        );
    }
}

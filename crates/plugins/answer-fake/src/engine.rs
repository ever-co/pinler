// SPDX-License-Identifier: Apache-2.0
//! An answer engine that answers from its file. It calls nobody and reads no secret.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use ever_pinler_answer_engine_api::{
    AnswerEngine, Asked, Collected, EngineAnswer, Mode, NO_SLOW_MODE, Question, QuestionPlan,
    Route, Routes, Ticket, UNKNOWN_ENGINE, question_problem,
};
use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError, Nothing};

use crate::file::{EngineFile, Recorded};

/// What the engine was asked, and what it holds for later.
#[derive(Debug, Default)]
struct State {
    asked: Vec<Question>,
    down: BTreeSet<String>,
    queued: BTreeMap<String, EngineAnswer>,
}

/// The engines of one file. A copy shares what it was asked and which routes are down.
#[derive(Debug, Clone)]
pub struct FakeEngine {
    file: Arc<EngineFile>,
    state: Arc<Mutex<State>>,
}

impl FakeEngine {
    /// The engines of this file.
    #[must_use]
    pub fn new(file: EngineFile) -> Self {
        Self {
            file: Arc::new(file),
            state: Arc::default(),
        }
    }

    /// Every question asked so far, the first first.
    #[must_use]
    pub fn asked(&self) -> Vec<Question> {
        self.state().asked.clone()
    }

    /// From now on this route fails, as a supplier that is down does.
    pub fn down(&self, engine: &str) {
        self.state().down.insert(engine.to_owned());
    }

    /// From now on this route answers again.
    pub fn up(&self, engine: &str) {
        self.state().down.remove(engine);
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn route(&self, engine: &str) -> Answer<&Route> {
        let route = self.file.routes.iter().find(|route| route.id == engine);
        route.ok_or_else(|| {
            let log = format!("no route {engine}");
            CallError::permanent("unknown_engine", log).person(UNKNOWN_ENGINE)
        })
    }

    fn checked(&self, question: &Question) -> Answer<(&Route, u64)> {
        let route = self.route(&question.engine)?;
        if let Some(sentence) = question_problem(question) {
            return Err(CallError::permanent("invalid_question", sentence).person(sentence));
        }
        let Some(price) = route.price_in(question.mode) else {
            let log = format!("{} has no slow mode", route.id);
            return Err(CallError::permanent("no_slow_mode", log).person(NO_SLOW_MODE));
        };
        Ok((route, price))
    }

    fn recorded(&self, question: &Question) -> Answer<&Recorded> {
        let of_engine = self
            .file
            .answers
            .iter()
            .filter(|one| one.engine == question.engine);
        let wanted = question.prompt.trim().to_lowercase();
        let mut fallback = None;
        for one in of_engine {
            match &one.prompt {
                Some(prompt) if prompt.trim().to_lowercase() == wanted => return Ok(one),
                None if fallback.is_none() => fallback = Some(one),
                _ => {}
            }
        }
        fallback.ok_or_else(|| {
            let log = format!("no recorded answer of {} for {wanted:?}", question.engine);
            CallError::permanent("no_answer", log)
        })
    }
}

#[async_trait]
impl AnswerEngine for FakeEngine {
    async fn routes(&self, _: &Call, _: Nothing) -> Answer<Routes> {
        Ok(Routes {
            routes: self.file.routes.clone(),
        })
    }

    async fn plan(&self, _: &Call, question: Question) -> Answer<QuestionPlan> {
        let (route, price_micros) = self.checked(&question)?;
        let seconds = match question.mode {
            Mode::Fast => self.file.seconds.fast,
            Mode::Slow => self.file.seconds.slow,
        };
        Ok(QuestionPlan {
            price_micros,
            seconds,
            default_place: !route.places.reaches(&question.market.country),
        })
    }

    async fn ask(&self, call: &Call, question: Question) -> Answer<Asked> {
        let (route, _) = self.checked(&question).map_err(|mut error| {
            error.person = None;
            error
        })?;
        let default_place = !route.places.reaches(&question.market.country);
        let recorded = self.recorded(&question)?.clone();
        let mut state = self.state();
        state.asked.push(question.clone());
        if state.down.contains(&question.engine) {
            let log = format!("{} is down", question.engine);
            return Err(CallError::retry("engine_down", log));
        }
        if let Some(kind) = recorded.fails {
            return Err(kind.error(&question.engine));
        }
        let mut answer = recorded.answer;
        answer.default_place = default_place;
        if question.mode == Mode::Fast {
            return Ok(Asked::Answered { answer });
        }
        let ticket = call.id.to_string();
        state.queued.insert(ticket.clone(), answer);
        Ok(Asked::Queued {
            ticket,
            wait_seconds: self.file.seconds.slow,
        })
    }

    async fn collect(&self, _: &Call, ticket: Ticket) -> Answer<Collected> {
        let queued = self.state().queued.get(&ticket.ticket).cloned();
        let Some(answer) = queued else {
            let log = format!("no question queued as {}", ticket.ticket);
            return Err(CallError::permanent("unknown_ticket", log));
        };
        Ok(Collected::Ready { answer })
    }

    async fn configured(&self, _: &Call, _: Nothing) -> Answer<bool> {
        Ok(true)
    }
}

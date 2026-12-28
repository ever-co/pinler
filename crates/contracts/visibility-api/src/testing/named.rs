// SPDX-License-Identifier: Apache-2.0
//! `visibility.named@1` in memory, and the suite the fake and the module both pass.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use async_trait::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError};
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::principal::Workspace;
use ever_pinler_core::span::Span;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::{call_in, two_workspaces};
use time::OffsetDateTime;
use time::macros::datetime;

use crate::{
    AnswersNaming, NamedCompanies, NamedCompaniesAsked, NamedCompany, NamedInAnswers,
    NamedSpansAsked, ProjectNamed,
};

/// A company a project follows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Followed {
    /// Its name.
    pub name: String,
    /// The host of its site.
    pub host: Option<String>,
    /// It is the brand of the project.
    pub own: bool,
}

/// An answer: when it counts, and the names of the companies it names.
#[derive(Debug, Clone)]
struct Said {
    at: OffsetDateTime,
    names: Vec<String>,
}

#[derive(Debug, Clone, Default)]
struct Held {
    companies: Vec<Followed>,
    answers: Vec<Said>,
}

/// The service without a database. A copy shares the same projects.
#[derive(Debug, Clone, Default)]
pub struct FakeNamed {
    projects: Arc<Mutex<BTreeMap<(WorkspaceId, ProjectId), Held>>>,
    broken: Arc<AtomicBool>,
}

impl FakeNamed {
    /// From now on every question fails, as one whose database does not answer.
    pub fn break_down(&self) {
        self.broken.store(true, Ordering::Relaxed);
    }

    fn works(&self) -> Answer<()> {
        if self.broken.load(Ordering::Relaxed) {
            return Err(CallError::retry(
                "unavailable",
                "the test broke the answers",
            ));
        }
        Ok(())
    }

    /// A company a project of this workspace follows.
    pub fn follow(&self, workspace: WorkspaceId, project: ProjectId, company: Followed) {
        self.change(workspace, project, |held| held.companies.push(company));
    }

    /// An answer that names these companies.
    pub fn answer(
        &self,
        workspace: WorkspaceId,
        project: ProjectId,
        at: OffsetDateTime,
        names: &[&str],
    ) {
        let names = names.iter().map(|name| (*name).to_owned()).collect();
        self.change(workspace, project, |held| {
            held.answers.push(Said { at, names });
        });
    }

    fn change(&self, workspace: WorkspaceId, project: ProjectId, change: impl FnOnce(&mut Held)) {
        let mut projects = self.projects.lock().unwrap_or_else(PoisonError::into_inner);
        change(projects.entry((workspace, project)).or_default());
    }

    fn of(&self, call: &Call, project: ProjectId) -> Option<Held> {
        let workspace = call.workspace.as_ref().map(|one| one.id)?;
        let projects = self.projects.lock().unwrap_or_else(PoisonError::into_inner);
        projects.get(&(workspace, project)).cloned()
    }
}

fn counted(answers: impl Iterator<Item = bool>) -> AnswersNaming {
    answers.fold(AnswersNaming::default(), |sum, named| AnswersNaming {
        answers: sum.answers + 1,
        named: sum.named + u32::from(named),
    })
}

impl Held {
    fn during(&self, span: Span) -> impl Iterator<Item = &Said> {
        self.answers.iter().filter(move |said| span.holds(said.at))
    }

    fn naming(&self, span: Span, name: &str) -> AnswersNaming {
        let named = |said: &Said| said.names.iter().any(|one| one == name);
        counted(self.during(span).map(named))
    }
}

#[async_trait]
impl NamedInAnswers for FakeNamed {
    async fn named_spans(&self, call: &Call, asked: NamedSpansAsked) -> Answer<Vec<ProjectNamed>> {
        asked.check()?;
        self.works()?;
        let mut found: Vec<ProjectNamed> = Vec::new();
        for project in asked.projects {
            let is_named = found.iter().any(|one| one.project == project);
            let Some(held) = self.of(call, project).filter(|_| !is_named) else {
                continue;
            };
            let Some(brand) = held.companies.iter().find(|one| one.own) else {
                continue;
            };
            let spans = asked.spans.iter().map(|span| {
                let naming = held.naming(*span, &brand.name);
                (naming.answers > 0).then_some(naming)
            });
            let spans: Vec<Option<AnswersNaming>> = spans.collect();
            if spans.iter().any(Option::is_some) {
                found.push(ProjectNamed { project, spans });
            }
        }
        Ok(found)
    }

    async fn named_companies(
        &self,
        call: &Call,
        asked: NamedCompaniesAsked,
    ) -> Answer<NamedCompanies> {
        self.works()?;
        let Some(held) = self.of(call, asked.project) else {
            return Ok(NamedCompanies::default());
        };
        let companies = held.companies.iter().map(|company| NamedCompany {
            name: company.name.clone(),
            host: company.host.clone(),
            own: company.own,
            answers: held.naming(asked.span, &company.name).named,
        });
        let mut companies: Vec<NamedCompany> = companies.filter(|one| one.answers > 0).collect();
        companies.sort_by(|one, other| {
            let place = |company: &NamedCompany| (std::cmp::Reverse(company.answers), !company.own);
            (place(one), &one.name).cmp(&(place(other), &other.name))
        });
        let answers = u32::try_from(held.during(asked.span).count()).unwrap_or(u32::MAX);
        Ok(NamedCompanies { answers, companies })
    }
}

/// An implementation, with what the suite needs of it.
#[async_trait]
pub trait NamedBench: Send + Sync {
    /// The service.
    fn service(&self) -> Arc<dyn NamedInAnswers>;

    /// A project of this workspace that follows its brand `Acme` (`acme.example.com`), `Birch` (`birch.example.com`)
    /// and `Cedar` without a site, with these answers and no other:
    ///
    /// * 2026-02-23 10:00, naming Acme and Birch, and 23:55, naming Birch;
    /// * 2026-02-24 12:00, naming nobody;
    /// * 2026-02-25 12:00, one that was not read yet, where the implementation keeps such;
    /// * 2026-02-26 12:00, naming Cedar and Birch.
    ///
    /// An implementation that keeps when an answer came as well lets the one of 23:55 come after midnight.
    async fn seed(&self, workspace: &Workspace) -> ProjectId;
}

const DAYS: [OffsetDateTime; 5] = [
    datetime!(2026-02-23 00:00 UTC),
    datetime!(2026-02-24 00:00 UTC),
    datetime!(2026-02-25 00:00 UTC),
    datetime!(2026-02-26 00:00 UTC),
    datetime!(2026-02-27 00:00 UTC),
];

fn spans(moments: &[OffsetDateTime]) -> Vec<Span> {
    let pairs = moments.windows(2);
    pairs.map(|pair| Span::new(pair[0], pair[1])).collect()
}

/// Every answer once at its own time, no answers apart from answers that name nobody, and nothing of another workspace.
pub async fn named_in_answers(bench: &impl NamedBench) {
    let [workspace, other] = two_workspaces();
    let project = bench.seed(&workspace).await;
    let foreign = bench.seed(&other).await;
    let service = bench.service();
    let (call, theirs) = (call_in(&workspace), call_in(&other));
    let asked = |moments: &[OffsetDateTime]| NamedSpansAsked {
        projects: vec![foreign, project, project],
        spans: spans(moments),
    };
    let naming = |answers, named| Some(AnswersNaming { answers, named });

    let by_day = service.named_spans(&call, asked(&DAYS)).await;
    let expected = [ProjectNamed {
        project,
        spans: vec![naming(2, 1), naming(1, 0), None, naming(1, 0)],
    }];
    assert_eq!(by_day.expect("an answer"), expected);
    let whole = service.named_spans(&call, asked(&[DAYS[0], DAYS[4]])).await;
    let whole = whole.expect("an answer").remove(0).spans;
    assert_eq!(whole, [naming(4, 1)]);
    let edge = datetime!(2026-02-23 23:55 UTC);
    let halves = service.named_spans(&call, asked(&[DAYS[0], edge, DAYS[1]]));
    let halves = halves.await.expect("an answer").remove(0).spans;
    assert_eq!(halves, [naming(1, 1), naming(1, 0)], "the later span");
    let unread = service.named_spans(&call, asked(&DAYS[2..4])).await;
    assert_eq!(unread.expect("an answer"), [], "no answer was read");
    let refused = service.named_spans(&call, asked(&DAYS[..1])).await;
    assert_eq!(refused.expect_err("no span").code, "out_of_range");
    let mut own = asked(&DAYS);
    own.projects = vec![project];
    let hidden = service.named_spans(&theirs, own).await;
    assert_eq!(hidden.expect("an answer"), [], "of another workspace");

    let whole = NamedCompaniesAsked {
        project,
        span: Span::new(DAYS[0], DAYS[4]),
    };
    let company = |name: &str, host: Option<&str>, own, answers| NamedCompany {
        name: name.to_owned(),
        host: host.map(str::to_owned),
        own,
        answers,
    };
    let expected = NamedCompanies {
        answers: 4,
        companies: vec![
            company("Birch", Some("birch.example.com"), false, 3),
            company("Acme", Some("acme.example.com"), true, 1),
            company("Cedar", None, false, 1),
        ],
    };
    let named = service.named_companies(&call, whole).await;
    assert_eq!(named.expect("an answer"), expected);
    let quiet = NamedCompaniesAsked {
        project,
        span: Span::new(DAYS[1], DAYS[2]),
    };
    let quiet = service.named_companies(&call, quiet).await;
    let nobody = NamedCompanies {
        answers: 1,
        companies: Vec::new(),
    };
    assert_eq!(quiet.expect("an answer"), nobody);
    let hidden = service.named_companies(&theirs, whole).await;
    assert_eq!(hidden.expect("an answer"), NamedCompanies::default());
}

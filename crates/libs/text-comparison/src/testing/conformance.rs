// SPDX-License-Identifier: Apache-2.0
//! What every implementation of `templates.comparisons@1` holds to. The module `templates` and the fake run the same
//! suite:
//!
//! ```ignore
//! #[tokio::test]
//! async fn a_person_gets_the_same_text_every_time() {
//!     conformance::dividing(&ModuleBench::new().await).await;
//! }
//! ```
//!
//! Each function wants a bench of its own, without any comparison. Its clock stands at [`TEST_NOW`].

use std::sync::Arc;

use ever_pinler_core::actor::Actor;
use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_core::id::ContactId;
use ever_pinler_core::name::{ModuleId, RecordKind};
use ever_pinler_core::principal::Workspace;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::record::RecordRef;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_templates_api::{
    Compared, ComparisonId, ComparisonStands, ComparisonState, Getter, Letter, MAX_COMPARISONS,
    MAX_PICKED, Measure, PickTexts, ReadComparisons, StartComparison, StopComparison, TellCounts,
    TemplateComparisons, TextCount, VersionId,
};
use ever_pinler_test_utils::{CountedIds, TEST_NOW, Transactions, call_in, two_workspaces};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

/// What a suite needs of the thing it tests: its service, and what `delivery` and `inbox` would tell it.
#[async_trait]
pub trait Bench: Transactions {
    /// The service.
    fn comparisons(&self) -> Arc<dyn TemplateComparisons>;

    /// Sets the clock.
    fn turn_to(&self, now: OffsetDateTime);

    /// Makes a project in this workspace, and the workspace when it is not there. Its time zone is UTC.
    async fn add_project(&self, workspace: &Workspace) -> ProjectId;

    /// Saves a version of a text of this project.
    async fn add_version(&self, workspace: &Workspace, project: ProjectId) -> VersionId;

    /// A mail with this version went out. The same is said twice now and then.
    async fn sent(&self, place: (&Workspace, ProjectId), mail: SentMail);

    /// Somebody clicked in a mail or answered it. It can be said before the mail went out.
    async fn did(
        &self,
        place: (&Workspace, ProjectId),
        message: Uuid,
        measure: Measure,
        at: OffsetDateTime,
    );
}

/// A mail that went out.
#[derive(Debug, Clone, Copy)]
pub struct SentMail {
    /// Its message.
    pub message: Uuid,
    /// What it said.
    pub version: VersionId,
    /// When it went.
    pub at: OffsetDateTime,
}

/// Somebody who compares texts, and the project they do it in. The first desk of a case stands in a project of Acme.
struct Desk<'a, B> {
    bench: &'a B,
    comparisons: Arc<dyn TemplateComparisons>,
    workspace: Workspace,
    project: ProjectId,
    call: Call,
}

fn record() -> RecordRef {
    let module = ModuleId::from_static("emails");
    RecordRef::new(module, RecordKind::from_static("email"), CountedIds::nth(7))
}

/// The id of a mail of a text, or of somebody who gets one.
fn nth(text: u64, number: u64) -> Uuid {
    CountedIds::nth(0x10_0000 * (text + 1) + number)
}

fn later(days: i64) -> OffsetDateTime {
    TEST_NOW + Duration::days(days)
}

impl<'a, B: Bench> Desk<'a, B> {
    async fn new(bench: &'a B) -> Self {
        let [acme, _] = two_workspaces();
        let project = bench.add_project(&acme).await;
        Self::at(bench, acme, project)
    }

    fn at(bench: &'a B, workspace: Workspace, project: ProjectId) -> Self {
        Self {
            bench,
            comparisons: bench.comparisons(),
            call: call_in(&workspace),
            workspace,
            project,
        }
    }

    const fn place(&self) -> (&Workspace, ProjectId) {
        (&self.workspace, self.project)
    }

    async fn version(&self) -> VersionId {
        self.bench.add_version(&self.workspace, self.project).await
    }

    fn asks(&self, key: &str, compared: Compared, measure: Measure) -> StartComparison {
        StartComparison {
            key: key.to_owned(),
            project: self.project,
            record: record(),
            compared,
            measure,
            planned: 10,
            actor: Actor::LocalOwner,
        }
    }

    async fn try_start(&self, asked: StartComparison) -> Answer<Result<ComparisonStands, Problem>> {
        let transaction = self.bench.begin(self.workspace.id).await;
        let answer = self.comparisons.start(&self.call, &transaction, asked);
        let answer = answer.await;
        if matches!(&answer, Ok(Ok(_))) {
            self.bench.keep(transaction).await;
        } else {
            self.bench.undo(transaction).await;
        }
        answer
    }

    async fn start(&self, asked: StartComparison) -> ComparisonStands {
        let started = self.try_start(asked).await.expect("an answer");
        started.expect("a comparison")
    }

    /// Two texts of a mail, each in one language.
    async fn two(&self) -> (ComparisonStands, [VersionId; 2]) {
        let texts = [self.version().await, self.version().await];
        let compared = Compared::Mails(texts.iter().map(|one| vec![*one]).collect());
        let asked = self.asks("two", compared, Measure::Clicked);
        (self.start(asked).await, texts)
    }

    /// Two versions of a form.
    async fn two_pages(&self, key: &str) -> ComparisonStands {
        let compared = Compared::Others(vec![nth(0, 1), nth(0, 2)]);
        self.start(self.asks(key, compared, Measure::FilledIn))
            .await
    }

    async fn try_stop(&self, comparison: ComparisonId) -> Result<ComparisonStands, Problem> {
        let transaction = self.bench.begin(self.workspace.id).await;
        let asked = StopComparison {
            project: self.project,
            comparison,
            actor: Actor::LocalOwner,
        };
        let stopped = self.comparisons.stop(&self.call, &transaction, asked).await;
        self.bench.keep(transaction).await;
        stopped.expect("an answer")
    }

    async fn stop(&self, comparison: ComparisonId) -> ComparisonStands {
        self.try_stop(comparison).await.expect("a comparison")
    }

    async fn try_pick(
        &self,
        comparison: ComparisonId,
        getters: Vec<Getter>,
    ) -> Answer<Result<Vec<Letter>, Problem>> {
        let asked = PickTexts {
            project: self.project,
            comparison,
            getters,
        };
        self.comparisons.pick(&self.call, asked).await
    }

    async fn pick(&self, comparison: ComparisonId, getters: &[Getter]) -> Vec<Letter> {
        let mut letters = Vec::new();
        for some in getters.chunks(MAX_PICKED) {
            let picked = self.try_pick(comparison, some.to_vec()).await;
            letters.extend(picked.expect("an answer").expect("letters"));
        }
        letters
    }

    async fn read(&self, ids: &[ComparisonId]) -> Vec<ComparisonStands> {
        let asked = ReadComparisons {
            project: self.project,
            comparisons: ids.to_vec(),
        };
        let read = self.comparisons.read(&self.call, asked).await;
        read.expect("an answer")
    }

    async fn stands(&self, id: ComparisonId) -> ComparisonStands {
        let mut read = self.read(&[id]).await;
        assert_eq!(read.len(), 1, "one comparison");
        read.remove(0)
    }

    /// Sends mails of one text, the first ones of which are clicked an hour later.
    async fn send(&self, text: u64, version: VersionId, mails: (u64, u64), at: OffsetDateTime) {
        let (count, clicked) = mails;
        for number in 0..count {
            let message = nth(text, number);
            let mail = SentMail {
                message,
                version,
                at,
            };
            self.bench.sent(self.place(), mail).await;
            if number < clicked {
                self.clicks(message, at + Duration::HOUR).await;
            }
        }
    }

    async fn clicks(&self, message: Uuid, at: OffsetDateTime) {
        let clicked = Measure::Clicked;
        self.bench.did(self.place(), message, clicked, at).await;
    }

    async fn try_tell(
        &self,
        comparison: ComparisonId,
        counts: &[(u32, u32)],
        counted_at: OffsetDateTime,
    ) -> Answer<Result<(), Problem>> {
        let told = TellCounts {
            project: self.project,
            comparison,
            counts: counted(counts),
            first_at: TEST_NOW,
            counted_at,
        };
        let transaction = self.bench.begin(self.workspace.id).await;
        let answer = self.comparisons.tell(&self.call, &transaction, told).await;
        self.bench.keep(transaction).await;
        answer
    }

    async fn tell(
        &self,
        comparison: ComparisonId,
        counts: &[(u32, u32)],
        counted_at: OffsetDateTime,
    ) {
        let told = self.try_tell(comparison, counts, counted_at).await;
        told.expect("an answer").expect("told");
    }
}

/// Of each text: how many did it, and how many got it.
fn counted(counts: &[(u32, u32)]) -> Vec<TextCount> {
    let counts = counts.iter();
    counts.map(|&(did, got)| TextCount { got, did }).collect()
}

fn code<T: std::fmt::Debug>(answer: Answer<T>) -> String {
    answer
        .expect_err("a mistake of the caller")
        .code
        .into_owned()
}

/// A comparison begins once for a key, with the texts of its own project.
pub async fn starting(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let (started, texts) = desk.two().await;
    assert_eq!(started.record, record());
    assert_eq!((started.measure, started.planned), (Measure::Clicked, 10));
    assert_eq!(started.counts, counted(&[(0, 0), (0, 0)]));
    assert_eq!(started.state, ComparisonState::Waits);
    assert_eq!(started.words, "Not sent yet.");
    assert_eq!(started.started_at, TEST_NOW);
    let compared = started.compared.clone();
    assert_eq!(compared, Compared::Mails(texts.map(|one| vec![one]).into()));

    let mut again = desk.asks("two", compared.clone(), Measure::Answered);
    again.planned = 99;
    assert_eq!(desk.start(again).await, started, "the same key");
    let other = desk.asks("other", compared.clone(), Measure::Clicked);
    let other = desk.start(other).await;
    assert_ne!(other.id, started.id, "another key");
    let ids = [other.id, ComparisonId(Uuid::nil()), started.id];
    let read = desk.read(&ids).await;
    assert_eq!(read, [other, started.clone()], "in their order");

    let tools = bench.add_project(&desk.workspace).await;
    let tools = Desk::at(bench, desk.workspace.clone(), tools);
    let asked = tools.asks("two", compared, Measure::Clicked);
    let refused = tools.try_start(asked).await.expect("an answer");
    assert_eq!(refused.expect_err("texts of another project").status, 404);
    let own = tools.two().await.0;
    assert_ne!(own.id, started.id, "the same key in another project");

    let alone = Compared::Mails(vec![vec![texts[0]]]);
    let refused = desk.try_start(desk.asks("alone", alone, Measure::Clicked));
    let refused = refused.await.expect("an answer").expect_err("one text");
    assert_eq!(refused.code, "validation_failed");

    let transaction = bench.begin(desk.workspace.id).await;
    let undone = desk.asks("undone", started.compared.clone(), Measure::Clicked);
    let undone = desk.comparisons.start(&desk.call, &transaction, undone);
    let undone = undone.await.expect("an answer").expect("a comparison");
    bench.undo(transaction).await;
    assert_eq!(desk.read(&[undone.id]).await, [], "it was never started");
}

/// Chance divides the people evenly, and the same one gets the same text every time.
pub async fn dividing(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let texts = [desk.version().await, desk.version().await];
    let four = [texts, [desk.version().await, desk.version().await]].concat();
    for count in 2..=4_usize {
        let compared = Compared::Mails(four[..count].iter().map(|one| vec![*one]).collect());
        let key = format!("{count} texts");
        let one = desk
            .start(desk.asks(&key, compared, Measure::Clicked))
            .await;
        let people = (0..3_000).map(|number| Getter::Contact(ContactId(nth(0, number))));
        let people: Vec<_> = people.collect();
        let letters = desk.pick(one.id, &people).await;
        assert_eq!(letters.len(), people.len(), "a text for each");
        for letter in &Letter::ALL[..count] {
            let got = letters.iter().filter(|one| *one == letter).count();
            let even = 3_000 / count;
            assert!(
                got.abs_diff(even) < even / 5,
                "{letter:?} of {count}: {got}"
            );
        }
        let back: Vec<_> = people.iter().rev().copied().collect();
        let mut again = desk.pick(one.id, &back).await;
        again.reverse();
        assert_eq!(again, letters, "the same text every time");
        desk.stop(one.id).await;
        assert_eq!(desk.pick(one.id, &people).await, letters, "after the end");
    }

    // Whoever got the first text here gets either one there.
    let showings: Vec<_> = (0..2_000).map(|one| Getter::Showing(nth(1, one))).collect();
    let here = desk.two_pages("here").await;
    let there = desk.two_pages("there").await;
    let here = desk.pick(here.id, &showings).await;
    let there = desk.pick(there.id, &showings).await;
    let both = here
        .iter()
        .zip(&there)
        .filter(|(here, there)| here == there);
    let both = both.count();
    assert!((800..1_200).contains(&both), "the same in both: {both}");

    let (one, _) = desk.two().await;
    assert_eq!(desk.pick(one.id, &[]).await, []);
    let most = vec![Getter::Showing(Uuid::nil()); MAX_PICKED + 1];
    assert_eq!(code(desk.try_pick(one.id, most).await), "too_many");
}

/// Each mail counts once, with what decides, from the start on. Nothing is said before each text has its people and the
/// last mail is two days old, and then it is said once.
pub async fn counting(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let (one, [a, b]) = desk.two().await;
    let too_old = SentMail {
        message: nth(9, 1),
        version: a,
        at: TEST_NOW - Duration::HOUR,
    };
    bench.sent(desk.place(), too_old).await;
    desk.clicks(too_old.message, TEST_NOW).await;
    let another = desk.version().await;
    desk.send(5, another, (30, 30), TEST_NOW).await;
    let still = desk.stands(one.id).await;
    assert_eq!(
        still, one,
        "one went before the start, the others say something else"
    );

    // A click is heard of before its mail, a mail twice, and an answer is no click.
    desk.clicks(nth(0, 0), TEST_NOW + Duration::HOUR).await;
    desk.send(0, a, (9, 0), TEST_NOW).await;
    desk.send(0, a, (9, 0), TEST_NOW).await;
    let answered = Measure::Answered;
    bench.did(desk.place(), nth(0, 5), answered, later(1)).await;
    desk.send(1, b, (20, 20), later(1)).await;
    bench.turn_to(later(1));
    let early = desk.stands(one.id).await;
    assert_eq!(early.counts, counted(&[(1, 9), (20, 20)]));
    let is_early = matches!(early.state, ComparisonState::TooEarly { .. });
    assert!(is_early, "A has nine of ten: {:?}", early.state);

    let last = SentMail {
        message: nth(0, 9),
        version: a,
        at: later(1),
    };
    bench.sent(desk.place(), last).await;
    bench.turn_to(later(3) - Duration::SECOND);
    let early = desk.stands(one.id).await;
    let looks_on = Some(later(3).date());
    assert_eq!(early.state, ComparisonState::TooEarly { looks_on });
    let words = "Too early to say. A: 1 of 10 clicked, B: 20 of 20. Each has its 10. We look today, two days after the last \
                 mail.";
    assert_eq!(early.words, words);

    // What comes after the day of the look counts no more, whenever somebody asks.
    desk.clicks(nth(0, 8), later(3) + Duration::HOUR).await;
    bench.turn_to(later(6));
    let result = desk.stands(one.id).await;
    assert_eq!(result.state, ComparisonState::Better(Letter::B));
    assert_eq!(result.counts, counted(&[(1, 10), (20, 20)]));
    let words = "B did better. 20 of 20 people clicked in B, 1 of 10 in A. If both were equally good, a gap this wide would \
                 come up in fewer than 1 of 100 comparisons.";
    assert_eq!(result.words, words);
    desk.send(2, b, (50, 0), later(5)).await;
    desk.clicks(nth(0, 7), later(2)).await;
    assert_eq!(desk.stands(one.id).await, result, "it was looked at once");
    assert_eq!(desk.stop(one.id).await, result, "a result it has stays");
}

/// Every language of a text counts for it, and mails that go on without an end do not put the result off.
pub async fn going_on(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let a = [desk.version().await, desk.version().await];
    let b = desk.version().await;
    let compared = Compared::Mails(vec![a.to_vec(), vec![b]]);
    let asked = desk.asks("languages", compared, Measure::Clicked);
    let one = desk.start(asked).await;
    desk.send(0, a[0], (5, 5), TEST_NOW).await;
    desk.send(1, a[1], (5, 5), TEST_NOW).await;
    desk.send(2, b, (10, 0), TEST_NOW).await;
    // One more of each text every day, for a month.
    for day in 1..=30_i64 {
        for (text, version) in [(3, a[0]), (4, b)] {
            let mail = SentMail {
                message: nth(text, day.unsigned_abs()),
                version,
                at: later(day),
            };
            bench.sent(desk.place(), mail).await;
        }
    }
    bench.turn_to(later(4) - Duration::SECOND);
    let early = desk.stands(one.id).await;
    let looks_on = Some(later(4).date());
    assert_eq!(early.state, ComparisonState::TooEarly { looks_on });
    bench.turn_to(later(4));
    let result = desk.stands(one.id).await;
    assert_eq!(result.state, ComparisonState::Better(Letter::A));
    assert_eq!(result.counts, counted(&[(10, 12), (0, 12)]));
}

/// A person can end it. Without a result it says that there were too few, and the first text goes on.
pub async fn stopping(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let (one, [a, b]) = desk.two().await;
    let transaction = bench.begin(desk.workspace.id).await;
    let asked = StopComparison {
        project: desk.project,
        comparison: one.id,
        actor: Actor::LocalOwner,
    };
    let stopped = desk.comparisons.stop(&desk.call, &transaction, asked).await;
    stopped.expect("an answer").expect("a comparison");
    bench.undo(transaction).await;
    assert_eq!(desk.stands(one.id).await, one, "nobody ended it");

    desk.send(0, a, (3, 0), TEST_NOW).await;
    desk.send(1, b, (3, 3), TEST_NOW).await;
    let stopped = desk.stop(one.id).await;
    assert_eq!(stopped.state, ComparisonState::Stopped);
    assert_eq!(stopped.state.goes_on(), Some(Letter::A));
    let words = "Stopped after 6 people. That is too few to say which is better.";
    assert_eq!(stopped.words, words);
    assert_eq!(desk.stop(one.id).await, stopped, "once more");
    desk.send(2, b, (90, 90), TEST_NOW).await;
    desk.send(3, a, (90, 0), TEST_NOW).await;
    bench.turn_to(later(9));
    assert_eq!(desk.stands(one.id).await, stopped, "it stays ended");
}

/// Another module counts versions of its own. It says whole numbers, and nobody is waited for.
pub async fn telling(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let one = desk.two_pages("form").await;
    assert_eq!(one.words, "Not shown yet.");
    let first = TEST_NOW + Duration::HOUR;
    desk.tell(one.id, &[(0, 0), (0, 0)], first).await;
    assert_eq!(desk.stands(one.id).await, one, "it was not shown yet");
    let second = first + Duration::HOUR;
    bench.turn_to(second);
    desk.tell(one.id, &[(0, 9), (12, 12)], second).await;
    let early = desk.stands(one.id).await;
    assert_eq!(early.counts, counted(&[(0, 9), (12, 12)]));
    let is_early = matches!(early.state, ComparisonState::TooEarly { .. });
    assert!(is_early, "A has nine of ten: {:?}", early.state);
    desk.tell(one.id, &[(9, 9), (9, 9)], first).await;
    desk.tell(one.id, &[(9, 9), (9, 9)], second).await;
    assert_eq!(desk.stands(one.id).await, early, "nothing newer was said");

    let transaction = bench.begin(desk.workspace.id).await;
    let told = TellCounts {
        project: desk.project,
        comparison: one.id,
        counts: counted(&[(20, 20), (0, 20)]),
        first_at: TEST_NOW,
        counted_at: later(1),
    };
    let told = desk.comparisons.tell(&desk.call, &transaction, told).await;
    told.expect("an answer").expect("told");
    bench.undo(transaction).await;
    assert_eq!(desk.stands(one.id).await, early, "nobody said it");

    let third = second + Duration::HOUR;
    bench.turn_to(third);
    desk.tell(one.id, &[(1, 14), (13, 13)], third).await;
    // Nobody asked in between, and the next numbers are here already.
    desk.tell(one.id, &[(90, 90), (13, 90)], third + Duration::SECOND)
        .await;
    let result = desk.stands(one.id).await;
    assert_eq!(result.state, ComparisonState::Better(Letter::B));
    assert_eq!(result.counts, counted(&[(1, 14), (13, 13)]));
    let words = "B did better. It was filled in 13 of 13 times it was shown, A 1 of 14. If both were equally good, a gap this \
                 wide would come up in fewer than 1 of 100 comparisons.";
    assert_eq!(result.words, words);

    let alone = desk.try_tell(one.id, &[(0, 1)], third).await;
    assert_eq!(code(alone), "wrong_counts");
    let (mails, _) = desk.two().await;
    let told = desk.try_tell(mails.id, &[(0, 1), (0, 1)], third).await;
    assert_eq!(code(told), "wrong_counts");
}

/// Another project and another workspace know nothing of a comparison, and what they send does not count.
pub async fn keeping_apart(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let (one, [a, _]) = desk.two().await;
    let pages = desk.two_pages("form").await;
    let [_, birch] = two_workspaces();
    let tools = bench.add_project(&desk.workspace).await;
    let abroad = bench.add_project(&birch).await;
    for other in [
        Desk::at(bench, desk.workspace.clone(), tools),
        Desk::at(bench, birch.clone(), abroad),
        Desk::at(bench, birch, desk.project),
    ] {
        assert_eq!(other.read(&[one.id]).await, []);
        // They say it of their own project: whoever names a project that is not theirs has nothing here either.
        let getter = Getter::Contact(ContactId(nth(0, 1)));
        let picked = other.try_pick(one.id, vec![getter]).await;
        let refused = [
            picked.expect("an answer").expect_err("not here"),
            other.try_stop(one.id).await.expect_err("not here"),
            other
                .try_tell(pages.id, &[(5, 20), (5, 20)], TEST_NOW)
                .await
                .expect("an answer")
                .expect_err("not here"),
        ];
        for problem in refused {
            assert_eq!(problem.message, "Comparison was not found.");
            assert_eq!(problem.status, 404);
        }
        other.send(0, a, (3, 3), TEST_NOW).await;
    }
    let read = desk.read(&[one.id, pages.id]).await;
    assert_eq!(read, [one.clone(), pages], "nothing happened to them");
    let most = ReadComparisons {
        project: desk.project,
        comparisons: vec![one.id; MAX_COMPARISONS + 1],
    };
    let refused = desk.comparisons.read(&desk.call, most).await;
    assert_eq!(code(refused), "too_many");
}

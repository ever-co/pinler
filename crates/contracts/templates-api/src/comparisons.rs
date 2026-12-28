// SPDX-License-Identifier: Apache-2.0
//! The service `templates.comparisons@1`: two to four texts against each other, and which did better.

use std::collections::BTreeSet;

use ever_pinler_core::actor::Actor;
use ever_pinler_core::contract;
use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_core::id::ContactId;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::record::RecordRef;
use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use crate::check::Wrong;
use crate::library::KEY_LENGTH;
use crate::version::VersionId;

time::serde::format_description!(day, Date, "[year]-[month]-[day]");

/// How many people or showings one call gives a text to.
pub const MAX_PICKED: usize = 500;

/// How many comparisons one call reads.
pub const MAX_COMPARISONS: usize = 50;

/// How many languages a text of a comparison has at most.
const MAX_LANGUAGES: usize = 20;

ever_pinler_core::id_type!(
    /// A comparison that was started.
    ComparisonId
);

/// The name of a text on the page.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
pub enum Letter {
    /// The first text. It is the one that goes on when there is no clear result.
    A,
    /// The second text.
    B,
    /// The third text.
    C,
    /// The fourth text.
    D,
}

impl Letter {
    /// All of them, in their order.
    pub const ALL: [Self; 4] = [Self::A, Self::B, Self::C, Self::D];
}

/// What decides. Whether a mail was opened is never counted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Measure {
    /// People who clicked a link.
    Clicked,
    /// People who answered.
    Answered,
    /// Showings of a page after which it was filled in. Nobody is known there, so it counts pages and not people.
    FilledIn,
}

/// What is held against each other.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Compared {
    /// Texts of mails, A first. Each is one version for each language. `templates` hears itself who got one and what they
    /// did. Mails from before the start do not count, and neither do those that go out more than two days after each text
    /// had its number: an automation goes on, and gets its result all the same.
    Mails(Vec<Vec<VersionId>>),
    /// Versions of a record of another module, A first, by the ids that module gave them. The module says the numbers with
    /// [`tell`](TemplateComparisons::tell).
    Others(Vec<Uuid>),
}

impl Compared {
    /// How many texts there are.
    #[must_use]
    pub const fn count(&self) -> usize {
        match self {
            Self::Mails(texts) => texts.len(),
            Self::Others(versions) => versions.len(),
        }
    }

    fn ids(&self) -> Vec<Uuid> {
        match self {
            Self::Mails(texts) => texts.iter().flatten().map(|version| version.0).collect(),
            Self::Others(versions) => versions.clone(),
        }
    }
}

/// A comparison that begins now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StartComparison {
    /// Names this start. The same key gives the same comparison again.
    pub key: String,
    /// The project.
    pub project: ProjectId,
    /// The record it belongs to, such as the e-mail.
    pub record: RecordRef,
    /// What is held against each other.
    pub compared: Compared,
    /// What decides.
    pub measure: Measure,
    /// How many people get each text at least. It is fixed here: whoever looks every day and stops at a good moment finds a
    /// winner where there is none.
    pub planned: u32,
    /// Who starts it.
    pub actor: Actor,
}

impl StartComparison {
    /// Whether it is a comparison, or the refusal with each wrong place.
    pub fn check(&self) -> Result<(), Problem> {
        let mut wrong = Wrong::default();
        if self.key.trim().is_empty() {
            wrong.add("key", "must not be empty");
        }
        wrong.length("key", &self.key, KEY_LENGTH);
        if !(2..=Letter::ALL.len()).contains(&self.compared.count()) {
            wrong.add("compared", "must be two to four texts");
        }
        if let Compared::Mails(texts) = &self.compared {
            for (index, versions) in texts.iter().enumerate() {
                if !(1..=MAX_LANGUAGES).contains(&versions.len()) {
                    let sentence = format!("must have 1 to {MAX_LANGUAGES} languages");
                    wrong.add(&format!("compared.{}", index + 1), sentence);
                }
            }
        }
        let ids = self.compared.ids();
        if ids.iter().collect::<BTreeSet<_>>().len() < ids.len() {
            wrong.add("compared", "holds the same version twice");
        }
        let is_of_mails = matches!(self.compared, Compared::Mails(_));
        if is_of_mails == (self.measure == Measure::FilledIn) {
            wrong.add("measure", "cannot be counted for these texts");
        }
        if self.planned == 0 {
            wrong.add("planned", "must be at least one");
        }
        wrong.finish()
    }
}

/// Which comparison is meant.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StopComparison {
    /// The project.
    pub project: ProjectId,
    /// The comparison.
    pub comparison: ComparisonId,
    /// Who ends it.
    pub actor: Actor,
}

/// Who gets a text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Getter {
    /// This person, now and every other time.
    Contact(ContactId),
    /// One showing of a page to somebody nobody knows. The caller makes a random id for each.
    Showing(Uuid),
}

/// The question which text each one gets.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PickTexts {
    /// The project.
    pub project: ProjectId,
    /// The comparison.
    pub comparison: ComparisonId,
    /// Who gets one, at most [`MAX_PICKED`].
    pub getters: Vec<Getter>,
}

/// Comparisons somebody asks about.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ReadComparisons {
    /// The project.
    pub project: ProjectId,
    /// The comparisons, at most [`MAX_COMPARISONS`].
    pub comparisons: Vec<ComparisonId>,
}

/// How one text did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TextCount {
    /// How many got it.
    pub got: u32,
    /// How many of them did what decides, each once.
    pub did: u32,
}

/// What another module counted, for a comparison of [`Compared::Others`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TellCounts {
    /// The project.
    pub project: ProjectId,
    /// The comparison.
    pub comparison: ComparisonId,
    /// The numbers of each text since the start, A first. They are whole numbers and nothing to add, so the same twice is
    /// one.
    pub counts: Vec<TextCount>,
    /// When the first of all was shown.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub first_at: OffsetDateTime,
    /// When they were counted. Numbers that are older than those that are known change nothing.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub counted_at: OffsetDateTime,
}

/// What can be said. It is looked at once: for mails two days after the last one that counts, else as soon as each text
/// has its number. What people do later changes nothing, whenever somebody asks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum ComparisonState {
    /// Nobody got a text yet.
    Waits,
    /// A text has fewer people than planned, or the last mail is younger than two days.
    TooEarly {
        /// The day it can be said, in the time zone of the project. Nothing while nobody can guess it.
        #[serde(default, with = "day::option", skip_serializing_if = "Option::is_none")]
        #[schemars(with = "Option<String>", extend("format" = "date"))]
        looks_on: Option<Date>,
    },
    /// This text did better than every other one.
    Better(Letter),
    /// No text did better than every other one. A goes on.
    NoDifference,
    /// Somebody ended it before each text had its number. A goes on.
    Stopped,
}

impl ComparisonState {
    /// The text that goes on, as soon as nothing changes any more.
    #[must_use]
    pub const fn goes_on(self) -> Option<Letter> {
        match self {
            Self::Waits | Self::TooEarly { .. } => None,
            Self::Better(letter) => Some(letter),
            Self::NoDifference | Self::Stopped => Some(Letter::A),
        }
    }
}

/// A comparison as it stands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ComparisonStands {
    /// The comparison.
    pub id: ComparisonId,
    /// The record it belongs to.
    pub record: RecordRef,
    /// What is held against each other.
    pub compared: Compared,
    /// What decides.
    pub measure: Measure,
    /// How many each text gets at least.
    pub planned: u32,
    /// What can be said.
    pub state: ComparisonState,
    /// The numbers of each text, A first. After a result they are the ones it rests on.
    pub counts: Vec<TextCount>,
    /// The same in words, as every page shows it: "B did better. 49 of 800 people clicked in B, 24 of 800 in A. …"
    pub words: String,
    /// When it began.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub started_at: OffsetDateTime,
}

contract! {
    /// Two to four texts against each other. What follows from a result is up to the caller, and stood in the yes.
    pub trait TemplateComparisons = "templates.comparisons" @ 1, Service {
        /// Starts one, in the transaction of the yes that names it. The same key gives the same one again. A version the
        /// project does not have is refused as [`template_not_found`](crate::template_not_found).
        fn start(in transaction, StartComparison) -> Result<ComparisonStands, Problem> as "start", resend Safe;
        /// Ends one. A result it has stays. Without one it says from now on that there were too few.
        fn stop(in transaction, StopComparison) -> Result<ComparisonStands, Problem> as "stop", resend Safe;
        /// The text of each one, in their order. Chance divides them, and nothing is noted: the same person gets the same text
        /// every time, and another one in another comparison. It answers after the end too.
        fn pick(PickTexts) -> Result<Vec<Letter>, Problem> as "pick", resend Safe;
        /// How they stand. One the project does not have is left out. A result that was given once never changes.
        fn read(ReadComparisons) -> Vec<ComparisonStands> as "read", resend Safe;
        /// Notes what another module counted for versions of its own.
        fn tell(in transaction, TellCounts) -> Result<(), Problem> as "tell", resend Safe;
    }
}

fn at_most(what: &str, count: usize, most: usize) -> Answer<()> {
    if count <= most {
        return Ok(());
    }
    let log = format!("{count} {what}, and at most {most} are answered");
    Err(CallError::permanent("too_many", log))
}

impl PickTexts {
    /// Refuses more than [`MAX_PICKED`]. Whoever implements the service asks this first.
    pub fn check(&self) -> Answer<()> {
        at_most("getters", self.getters.len(), MAX_PICKED)
    }
}

impl ReadComparisons {
    /// Refuses more than [`MAX_COMPARISONS`]. Whoever implements the service asks this first.
    pub fn check(&self) -> Answer<()> {
        at_most("comparisons", self.comparisons.len(), MAX_COMPARISONS)
    }
}

impl TellCounts {
    /// Whether these can be the numbers of what is compared. Whoever implements the service asks this first.
    pub fn check(&self, compared: &Compared) -> Answer<()> {
        let wrong = |what: &str| Err(CallError::permanent("wrong_counts", what));
        if matches!(compared, Compared::Mails(_)) {
            return wrong("templates counts the mails itself");
        }
        if self.counts.len() != compared.count() {
            return wrong("each text has its two numbers");
        }
        if self.counts.iter().any(|count| count.did > count.got) {
            return wrong("more did it than got it");
        }
        if self.first_at > self.counted_at {
            return wrong("it was counted before the first was shown");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::contract::{Contract, Resend};
    use ever_pinler_core::name::{ModuleId, RecordKind};
    use time::Duration;
    use time::macros::datetime;

    use super::*;

    const NOW: OffsetDateTime = datetime!(2026-12-01 09:00 UTC);

    fn versions(count: u128) -> Vec<Uuid> {
        (1..=count).map(Uuid::from_u128).collect()
    }

    fn mails(texts: u128) -> Compared {
        let texts = versions(texts).into_iter();
        Compared::Mails(texts.map(|id| vec![VersionId(id)]).collect())
    }

    fn start(compared: Compared, measure: Measure) -> StartComparison {
        let module = ModuleId::from_static("emails");
        StartComparison {
            key: "start-1".to_owned(),
            project: ProjectId(Uuid::nil()),
            record: RecordRef::new(module, RecordKind::from_static("email"), Uuid::nil()),
            compared,
            measure,
            planned: 750,
            actor: Actor::LocalOwner,
        }
    }

    fn wrong(start: &StartComparison) -> Vec<String> {
        let problem = start.check().expect_err("refused");
        let errors = problem.errors.into_iter();
        let errors = errors.map(|one| format!("{} {}", one.path, one.message));
        errors.collect()
    }

    fn log(answer: Answer<()>) -> Option<String> {
        answer.err().map(|error| error.log)
    }

    #[test]
    fn a_comparison_has_two_to_four_texts_and_a_number_that_is_fixed() {
        for texts in 2..=4 {
            assert_eq!(start(mails(texts), Measure::Clicked).check(), Ok(()));
            let pages = Compared::Others(versions(texts));
            assert_eq!(start(pages, Measure::FilledIn).check(), Ok(()));
        }
        for texts in [0, 1, 5] {
            let sentence = "compared must be two to four texts";
            let refused = start(mails(texts), Measure::Answered);
            assert_eq!(wrong(&refused), [sentence]);
        }
        let mut refused = start(mails(2), Measure::Clicked);
        refused.key = " ".to_owned();
        refused.planned = 0;
        let expected = ["key must not be empty", "planned must be at least one"];
        assert_eq!(wrong(&refused), expected);
        refused = start(mails(2), Measure::Clicked);
        refused.key = "k".repeat(KEY_LENGTH + 1);
        assert_eq!(
            wrong(&refused),
            ["key This text is too long: 201 of 200 characters."]
        );
    }

    #[test]
    fn each_text_of_a_mail_has_its_languages_and_no_version_stands_in_two() {
        let languages = |first: u128, second: Vec<Uuid>| {
            let of = |ids: Vec<Uuid>| ids.into_iter().map(VersionId).collect::<Vec<_>>();
            start(
                Compared::Mails(vec![of(versions(first)), of(second)]),
                Measure::Clicked,
            )
        };
        let other = vec![Uuid::from_u128(100)];
        assert_eq!(languages(20, other.clone()).check(), Ok(()));
        let sentence = "must have 1 to 20 languages";
        assert_eq!(
            wrong(&languages(21, other)),
            [format!("compared.1 {sentence}")]
        );
        assert_eq!(
            wrong(&languages(1, Vec::new())),
            [format!("compared.2 {sentence}")]
        );
        let twice = languages(2, versions(1));
        assert_eq!(wrong(&twice), ["compared holds the same version twice"]);
    }

    #[test]
    fn a_page_counts_what_was_filled_in_and_a_mail_what_people_did() {
        let sentence = "measure cannot be counted for these texts";
        assert_eq!(wrong(&start(mails(2), Measure::FilledIn)), [sentence]);
        for measure in [Measure::Clicked, Measure::Answered] {
            let pages = Compared::Others(versions(2));
            assert_eq!(wrong(&start(pages, measure)), [sentence]);
        }
    }

    #[test]
    fn numbers_that_contradict_themselves_are_a_mistake_of_their_module() {
        let tell = |counts: &[(u32, u32)]| TellCounts {
            project: ProjectId(Uuid::nil()),
            comparison: ComparisonId(Uuid::nil()),
            counts: counts
                .iter()
                .map(|&(did, got)| TextCount { got, did })
                .collect(),
            first_at: NOW,
            counted_at: NOW,
        };
        let pages = Compared::Others(versions(2));
        assert_eq!(tell(&[(0, 0), (3, 3)]).check(&pages), Ok(()));
        let early = TellCounts {
            counted_at: NOW - Duration::SECOND,
            ..tell(&[(0, 1), (0, 1)])
        };
        let table = [
            (tell(&[(0, 0)]), &pages, "each text has its two numbers"),
            (tell(&[(0, 9), (4, 3)]), &pages, "more did it than got it"),
            (early, &pages, "it was counted before the first was shown"),
            (
                tell(&[(0, 0), (0, 0)]),
                &mails(2),
                "templates counts the mails itself",
            ),
        ];
        for (told, compared, expected) in table {
            assert_eq!(log(told.check(compared)).as_deref(), Some(expected));
        }
    }

    #[test]
    fn one_call_has_a_limit() {
        let project = ProjectId(Uuid::nil());
        let pick = |count| PickTexts {
            project,
            comparison: ComparisonId(Uuid::nil()),
            getters: vec![Getter::Showing(Uuid::nil()); count],
        };
        assert_eq!(pick(MAX_PICKED).check(), Ok(()));
        let sentence = "501 getters, and at most 500 are answered";
        assert_eq!(log(pick(MAX_PICKED + 1).check()).as_deref(), Some(sentence));
        let read = |count| ReadComparisons {
            project,
            comparisons: vec![ComparisonId(Uuid::nil()); count],
        };
        assert_eq!(read(MAX_COMPARISONS).check(), Ok(()));
        let sentence = "51 comparisons, and at most 50 are answered";
        assert_eq!(
            log(read(MAX_COMPARISONS + 1).check()).as_deref(),
            Some(sentence)
        );
    }

    #[test]
    fn the_first_text_goes_on_unless_another_one_did_better() {
        let too_early = ComparisonState::TooEarly { looks_on: None };
        let table = [
            (ComparisonState::Waits, None),
            (too_early, None),
            (ComparisonState::Better(Letter::C), Some(Letter::C)),
            (ComparisonState::NoDifference, Some(Letter::A)),
            (ComparisonState::Stopped, Some(Letter::A)),
        ];
        for (state, expected) in table {
            assert_eq!(state.goes_on(), expected);
        }
    }

    #[test]
    fn every_method_says_whether_it_is_asked_again() {
        let operations = <dyn TemplateComparisons as Contract>::operations();
        let marks: Vec<(&str, Resend, bool)> = operations
            .iter()
            .map(|one| (one.name.as_str(), one.resend, one.in_transaction))
            .collect();
        let expected = [
            ("start", Resend::Safe, true),
            ("stop", Resend::Safe, true),
            ("pick", Resend::Safe, false),
            ("read", Resend::Safe, false),
            ("tell", Resend::Safe, true),
        ];
        assert_eq!(marks, expected);
        let name = <dyn TemplateComparisons as Contract>::CONTRACT.to_string();
        assert_eq!(name, "templates.comparisons@1");
    }
}

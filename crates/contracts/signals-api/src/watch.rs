// SPDX-License-Identifier: Apache-2.0
//! A watch: one thing that is looked at again and again.

use ever_pinler_core::actor::Actor;
use ever_pinler_core::name::DeclName;
use ever_pinler_core::problem::{FieldProblem, Problem};
use ever_pinler_core::record::RecordRef;
use ever_pinler_people_api::{CompanyId, SegmentId, TagId};
use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::kind::SignalKind;
use crate::refusals::{check_watch, too_many_companies};
use crate::signal::MAX_COMPANIES;

/// How many sites or companies one watch names at most.
pub const MAX_SITES: usize = MAX_COMPANIES;

/// How many words a topic, or a kind of a watch, has at most.
pub const MAX_WORDS: usize = 20;

/// The longest word or group of words, in characters.
pub const WORD_LENGTH: usize = 80;

/// The longest title, in characters.
const TITLE_LENGTH: usize = 120;

/// The longest address, name or part of a page, in characters.
const PLACE_LENGTH: usize = 2_000;

/// How many kinds one watch has at most.
const MAX_KINDS: usize = 12;

/// How many lines one kind of a watch has at most.
const MAX_LINES: usize = 10;

ever_pinler_core::id_type!(
    /// A watch.
    WatchId
);

/// How often a watch looks.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "kebab-case")]
pub enum Every {
    /// Once an hour. Only what costs nothing.
    Hour,
    /// Once a day.
    Day,
    /// Once a week.
    Week,
    /// Once a month.
    Month,
}

impl Every {
    /// How many looks a month can have at most. A price for a month counts so many.
    #[must_use]
    pub const fn most_a_month(self) -> u64 {
        match self {
            Self::Hour => 31 * 24,
            Self::Day => 31,
            Self::Week => 5,
            Self::Month => 1,
        }
    }
}

/// What is watched.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Watched {
    /// Companies, by their sites.
    Companies(WhichCompanies),
    /// One page of the web, or one part of it.
    Page {
        /// Its address.
        address: String,
        /// The part, as a selector. The whole page without one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        part: Option<String>,
    },
    /// A repository of source code.
    Repository {
        /// Its address.
        address: String,
    },
    /// A package.
    Package {
        /// The registry, such as `npm`.
        registry: String,
        /// Its name there.
        name: String,
    },
    /// An app.
    App {
        /// The store.
        store: String,
        /// Its id there.
        app: String,
    },
    /// A product or a business on a public site of reviews.
    Product {
        /// The site of reviews.
        site: String,
        /// Its name or number there.
        business: String,
    },
    /// Words.
    Topic {
        /// The words. One of them is enough.
        words: Vec<String>,
    },
    /// A number a part of Pinler offers with an [`OwnNumberDecl`](crate::OwnNumberDecl).
    OwnNumber {
        /// Its name.
        number: DeclName,
    },
}

/// Which companies.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum WhichCompanies {
    /// Those with these sites, at most [`MAX_SITES`].
    Sites(Vec<String>),
    /// These companies of the project, at most [`MAX_SITES`].
    These(Vec<CompanyId>),
    /// Those with this tag, asked at each look.
    Tag(TagId),
    /// Those the people of this segment work at, asked at each look.
    Segment(SegmentId),
}

/// A line a person sets on a number.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Line {
    /// Which number, by its name in the file of the kind, such as `rating`.
    pub measure: String,
    /// Tells a figure that is less than this.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub below: Option<f64>,
    /// Tells a figure that is more than this.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub above: Option<f64>,
}

/// One kind a watch looks for.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct WatchedKind {
    /// The kind.
    pub kind: SignalKind,
    /// Only what has one of these words, at most [`MAX_WORDS`]. Everything without any.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub words: Vec<String>,
    /// Lines on its numbers.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lines: Vec<Line>,
}

impl WatchedKind {
    /// This kind, without words and lines.
    #[must_use]
    pub const fn plain(kind: SignalKind) -> Self {
        Self {
            kind,
            words: Vec::new(),
            lines: Vec::new(),
        }
    }
}

/// A watch that is not there yet.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct NewWatch {
    /// The project.
    pub project: ProjectId,
    /// What people call it. Without one it gets a name from what it watches.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// What is watched.
    pub what: Watched,
    /// What is looked for. Without any it is every kind that is free for this thing.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub kinds: Vec<WatchedKind>,
    /// How often. Without it, as often as its kinds say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub every: Option<Every>,
    /// The record of another module it is for, such as a competitor. That module stops it when the record goes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub what_for: Option<RecordRef>,
}

/// A watch that starts now.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct StartWatch {
    /// What the caller names this start, at most [`KEY_LENGTH`](crate::KEY_LENGTH) characters. The same key is the same
    /// watch. Nothing personal belongs in it.
    pub key: String,
    /// The watch.
    pub watch: NewWatch,
    /// What a month costs by the price the person read, in millionths of a US dollar. When it costs more by now, the start
    /// is refused and the person reads the new price. 0 says that nothing may be paid.
    pub read_a_month_micros: u64,
    /// Who starts it.
    pub actor: Actor,
}

/// A watch that ends. What it found stays.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StopWatch {
    /// The project.
    pub project: ProjectId,
    /// The watch.
    pub watch: WatchId,
    /// Who ends it.
    pub actor: Actor,
}

/// How a watch is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum WatchState {
    /// The first look goes on, or waits for its turn.
    First,
    /// It looks at its times.
    Works,
    /// A person paused it.
    Paused,
    /// The money of the month is used. What is free goes on.
    Money,
    /// Three looks in a row failed.
    Broken,
    /// It ended.
    Stopped,
}

/// A watch.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Watch {
    /// Its id.
    pub id: WatchId,
    /// The project.
    pub project: ProjectId,
    /// What people call it.
    pub title: String,
    /// What is watched.
    pub what: Watched,
    /// What is looked for.
    pub kinds: Vec<WatchedKind>,
    /// How often.
    pub every: Every,
    /// How it is.
    pub state: WatchState,
    /// The record it is for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub what_for: Option<RecordRef>,
    /// When it looked last.
    #[serde(with = "time::serde::rfc3339::option")]
    #[schemars(with = "Option<String>", extend("format" = "date-time"))]
    pub looked_at: Option<OffsetDateTime>,
    /// When it looks next. Nothing while it is paused or ended.
    #[serde(with = "time::serde::rfc3339::option")]
    #[schemars(with = "Option<String>", extend("format" = "date-time"))]
    pub next_at: Option<OffsetDateTime>,
}

/// Everything that is wrong with a watch.
#[derive(Default)]
struct Wrong(Vec<FieldProblem>);

impl Wrong {
    fn add(&mut self, path: &str, message: impl Into<String>) {
        self.0.push(FieldProblem {
            path: path.to_owned(),
            message: message.into(),
        });
    }

    /// The text without spaces around it, which has 1 to `most` characters.
    fn text(&mut self, path: &str, text: &mut String, most: usize) {
        *text = text.trim().to_owned();
        if !(1..=most).contains(&text.chars().count()) {
            self.add(path, format!("needs 1 to {most} characters"));
        }
    }

    fn words(&mut self, path: &str, words: &mut Vec<String>) {
        for word in words.iter_mut() {
            self.text(path, word, WORD_LENGTH);
        }
        let mut seen = std::collections::BTreeSet::new();
        words.retain(|word| seen.insert(word.to_lowercase()));
        if words.len() > MAX_WORDS {
            self.add(path, format!("has at most {MAX_WORDS} words"));
        }
    }

    fn lines(&mut self, lines: &mut [Line]) {
        if lines.len() > MAX_LINES {
            self.add("kinds.lines", format!("has at most {MAX_LINES} lines"));
        }
        for line in lines {
            self.text("kinds.lines.measure", &mut line.measure, WORD_LENGTH);
            let given = [line.below, line.above];
            let mut numbers = given.iter().flatten();
            let is_one = given.iter().flatten().count() == 1;
            if !is_one || !numbers.all(|number| number.is_finite()) {
                self.add("kinds.lines", "needs one number, below or above");
            }
        }
    }
}

impl NewWatch {
    /// The watch without spaces around its texts and without a word twice, or everything that is wrong with it. Whoever
    /// implements [`Watches`](crate::Watches) asks this first.
    ///
    /// Whether the thing is there, whether a tool can read it and what it costs is for the module to say.
    pub fn check(mut self) -> Result<Self, Problem> {
        let mut wrong = Wrong::default();
        if let Some(title) = &mut self.title {
            wrong.text("title", title, TITLE_LENGTH);
        }
        let count = check_what(&mut self.what, &mut wrong);
        if self.kinds.len() > MAX_KINDS {
            wrong.add("kinds", format!("has at most {MAX_KINDS} kinds"));
        }
        let mut seen = std::collections::BTreeSet::new();
        if !self.kinds.iter().all(|one| seen.insert(one.kind.clone())) {
            wrong.add("kinds", "names a kind twice");
        }
        for kind in &mut self.kinds {
            wrong.words("kinds.words", &mut kind.words);
            wrong.lines(&mut kind.lines);
        }
        if !wrong.0.is_empty() {
            return Err(check_watch(wrong.0));
        }
        if count > MAX_SITES {
            return Err(too_many_companies(count));
        }
        Ok(self)
    }
}

/// How many companies it names itself.
fn check_what(what: &mut Watched, wrong: &mut Wrong) -> usize {
    match what {
        Watched::Companies(which) => return check_companies(which, wrong),
        Watched::Page { address, part } => {
            wrong.text("what.address", address, PLACE_LENGTH);
            if let Some(part) = part {
                wrong.text("what.part", part, PLACE_LENGTH);
            }
        }
        Watched::Repository { address } => wrong.text("what.address", address, PLACE_LENGTH),
        Watched::Package { registry, name } => {
            wrong.text("what.registry", registry, WORD_LENGTH);
            wrong.text("what.name", name, PLACE_LENGTH);
        }
        Watched::App { store, app } => {
            wrong.text("what.store", store, WORD_LENGTH);
            wrong.text("what.app", app, PLACE_LENGTH);
        }
        Watched::Product { site, business } => {
            wrong.text("what.site", site, PLACE_LENGTH);
            wrong.text("what.business", business, PLACE_LENGTH);
        }
        Watched::Topic { words } => {
            if words.is_empty() {
                wrong.add("what.words", "needs a word");
            }
            wrong.words("what.words", words);
        }
        Watched::OwnNumber { .. } => {}
    }
    0
}

fn check_companies(which: &mut WhichCompanies, wrong: &mut Wrong) -> usize {
    let count = match which {
        WhichCompanies::Sites(sites) => {
            for site in sites.iter_mut() {
                wrong.text("what.sites", site, PLACE_LENGTH);
            }
            sites.len()
        }
        WhichCompanies::These(companies) => {
            let mut seen = std::collections::BTreeSet::new();
            companies.retain(|company| seen.insert(*company));
            companies.len()
        }
        WhichCompanies::Tag(_) | WhichCompanies::Segment(_) => return 0,
    };
    if count == 0 {
        wrong.add("what", "needs a company");
    }
    count
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;

    fn watch(what: Watched) -> NewWatch {
        NewWatch {
            project: ProjectId(Uuid::nil()),
            title: None,
            what,
            kinds: vec![WatchedKind::plain(SignalKind::JOB_ADS)],
            every: None,
            what_for: None,
        }
    }

    fn sites(count: usize) -> Watched {
        let site = |number| format!("company-{number}.example");
        Watched::Companies(WhichCompanies::Sites((0..count).map(site).collect()))
    }

    fn paths(refused: Result<NewWatch, Problem>) -> Vec<String> {
        let problem = refused.expect_err("a refusal");
        assert_eq!((problem.status, &*problem.code), (400, "validation_failed"));
        problem.errors.into_iter().map(|one| one.path).collect()
    }

    #[test]
    fn a_watch_is_made_even() {
        let words = [" Oven ", "oven", "baker"].map(str::to_owned).to_vec();
        let asked = NewWatch {
            title: Some(" Ovens ".to_owned()),
            ..watch(Watched::Topic { words })
        };
        let checked = asked.check().expect("a watch");
        assert_eq!(checked.title.as_deref(), Some("Ovens"));
        let expected = ["Oven", "baker"].map(str::to_owned).to_vec();
        assert_eq!(checked.what, Watched::Topic { words: expected });
    }

    #[test]
    fn a_watch_names_what_it_is_about() {
        let nothing = Watched::Topic { words: Vec::new() };
        assert_eq!(paths(watch(nothing).check()), ["what.words"]);
        assert_eq!(paths(watch(sites(0)).check()), ["what"]);
        let page = Watched::Page {
            address: " ".to_owned(),
            part: Some(String::new()),
        };
        assert_eq!(paths(watch(page).check()), ["what.address", "what.part"]);
        let twice = NewWatch {
            kinds: vec![WatchedKind::plain(SignalKind::MONEY); 2],
            ..watch(sites(1))
        };
        assert_eq!(paths(twice.check()), ["kinds"]);
    }

    #[test]
    fn five_hundred_companies_are_the_most() {
        assert!(watch(sites(MAX_SITES)).check().is_ok());
        let refused = watch(sites(1_204)).check().expect_err("too many");
        assert_eq!((refused.status, &*refused.code), (409, "limit_reached"));
        let sentence =
            "A watch has at most 500 companies. This one has 1,204. Choose a smaller one.";
        assert_eq!(refused.message, sentence);
    }

    #[test]
    fn a_line_has_one_number() {
        let with = |below, above| {
            let measure = "rating".to_owned();
            let line = Line {
                measure,
                below,
                above,
            };
            let kind = WatchedKind {
                lines: vec![line],
                ..WatchedKind::plain(SignalKind::JOB_ADS)
            };
            NewWatch {
                kinds: vec![kind],
                ..watch(sites(1))
            }
        };
        assert!(with(Some(4.0), None).check().is_ok());
        for (below, above) in [(None, None), (Some(4.0), Some(5.0)), (Some(f64::NAN), None)] {
            assert_eq!(paths(with(below, above).check()), ["kinds.lines"]);
        }
    }
}

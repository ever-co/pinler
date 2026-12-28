// SPDX-License-Identifier: Apache-2.0
//! The ways people come: e-mails, search, entries in directories. A module whose records bring people declares its way, and
//! the results page asks all of them the same.
//!
//! A new way needs nothing in the module `attribution`. It shows up with the words and the place it declares.

use std::borrow::Cow;
use std::collections::BTreeSet;

use ever_pinler_core::contract::{Answer, CallError, ContractRef};
use ever_pinler_core::declaration::Declaration;
use ever_pinler_core::name::{DeclName, RecordKind};
use ever_pinler_core::record::RecordRef;
use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::{Date, OffsetDateTime};

use crate::days::Days;
use crate::measure::{MAX_MEASURES, Measure};

time::serde::format_description!(day, Date, "[year]-[month]-[day]");

/// How many records one answer holds at most.
pub const MAX_RECORDS: usize = 200;

/// How many sites and how many pages stand beside one record at most.
pub const MAX_PLACES: usize = 5;

/// How many happenings one answer holds at most.
pub const MAX_HAPPENINGS: usize = 300;

/// The longest words of a way, a record or a happening, in characters.
const WORDS_LENGTH: usize = 200;

/// The id of a way, such as `e-mails`: lower-case words joined by hyphens.
///
/// Several modules can fill the same way. A single e-mail, a campaign and an automation all bring people by e-mail, so they
/// stand in one row.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Way(Cow<'static, str>);

impl Way {
    /// E-mails to people of the project.
    pub const E_MAILS: Self = Self(Cow::Borrowed("e-mails"));
    /// Letters to somebody who writes about others.
    pub const LETTERS: Self = Self(Cow::Borrowed("letters"));
    /// Answers of answer engines.
    pub const AI_ANSWERS: Self = Self(Cow::Borrowed("ai-answers"));
    /// Search engines.
    pub const SEARCH: Self = Self(Cow::Borrowed("search"));
    /// Entries in directories.
    pub const ENTRIES: Self = Self(Cow::Borrowed("entries"));
    /// Releases, and the pages that took them.
    pub const PRESS: Self = Self(Cow::Borrowed("press"));
    /// Pages of others that name the project.
    pub const MENTIONS: Self = Self(Cow::Borrowed("mentions"));
    /// Links a person marked here.
    pub const MARKED_LINKS: Self = Self(Cow::Borrowed("marked-links"));
    /// Social networks.
    pub const SOCIAL: Self = Self(Cow::Borrowed("social"));
    /// Ads.
    pub const ADS: Self = Self(Cow::Borrowed("ads"));
    /// Sites nobody here knows anything about.
    pub const OTHER_SITES: Self = Self(Cow::Borrowed("other-sites"));

    /// The way of this id, or nothing when it is no id.
    #[must_use]
    pub fn parse(text: impl Into<String>) -> Option<Self> {
        let text = text.into();
        let is_word = |word: &str| {
            let is_plain = |byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit();
            !word.is_empty() && word.bytes().all(is_plain)
        };
        let is_id = text.len() <= 60
            && text.starts_with(|first: char| first.is_ascii_lowercase())
            && text.split('-').all(is_word);
        is_id.then_some(Self(Cow::Owned(text)))
    }

    /// The id as text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for Way {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl TryFrom<String> for Way {
    type Error = String;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        Self::parse(text.clone()).ok_or_else(|| format!("'{text}' is no id of a way"))
    }
}

impl From<Way> for String {
    fn from(way: Way) -> Self {
        way.0.into_owned()
    }
}

impl JsonSchema for Way {
    fn schema_name() -> Cow<'static, str> {
        "Way".into()
    }

    fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
        let pattern = "^[a-z][a-z0-9]*(-[a-z0-9]+)*$";
        schemars::json_schema!({ "type": "string", "pattern": pattern, "maxLength": 60 })
    }
}

/// What a module says about the way its records bring people.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WayDecl {
    /// Its name, such as `submissions.entries`. A module with two ways declares two.
    pub name: DeclName,
    /// The way.
    pub way: Way,
    /// What a person calls it, such as "E-mails". Where several modules fill a way, the words of the first one count.
    pub words: String,
    /// Its place in the list, small numbers first. Two with the same number stand in the order of their names.
    pub order: u16,
    /// The kinds of records of this module that belong to it. What somebody followed to such a record came by this way.
    #[serde(default)]
    pub kinds: Vec<RecordKind>,
}

/// What brought somebody, within a way.
#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "kebab-case")]
pub enum Thing {
    /// A record: an e-mail, an entry in a directory.
    Record(RecordRef),
    /// A search engine, an answer engine or a social network, by the id it has in the lists of hosts, such as `openai`.
    Service(String),
    /// Any other site, by its host.
    Site(String),
}

/// What the results page asks a way.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum WayAsked {
    /// What there was in these days.
    Days {
        /// The project.
        project: ProjectId,
        /// The days.
        days: Days,
        /// The same number of days directly before, where numbers of then are wanted too.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        before: Option<Days>,
    },
    /// Which record a site or a page of others belongs to. It is asked when somebody arrived from there, so it looks at all
    /// records and not only at those of some days.
    Whose {
        /// The project.
        project: ProjectId,
        /// The host the person came from, small letters, without `www.`.
        host: String,
        /// The page there, when it is known: the path, without a query.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        path: Option<String>,
        /// When the person arrived. A record that was not there yet, or not any more, is not theirs.
        #[serde(with = "time::serde::rfc3339")]
        #[schemars(with = "String", extend("format" = "date-time"))]
        at: OffsetDateTime,
    },
}

/// What a way answers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum WayTold {
    /// What there was.
    Days(WayRead),
    /// The record, or nothing when the site belongs to none.
    Whose(Option<Owner>),
}

/// The record a site belongs to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Owner {
    /// The record.
    pub record: RecordRef,
    /// Whether this very page is known to belong to it. A page beats a host, whichever way knows it.
    pub is_page: bool,
}

/// What there was in some days.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WayRead {
    /// What stands in the row of the way, at most three numbers.
    #[serde(default)]
    pub measures: Vec<Measure>,
    /// Its records, those of these days and those that were there all along, the most important first.
    #[serde(default)]
    pub records: Vec<WayRecord>,
    /// How many records there are beyond [`MAX_RECORDS`].
    #[serde(default)]
    pub more: u64,
    /// What happened on single days, for the marks in the line of the goal.
    #[serde(default)]
    pub happened: Vec<Happening>,
}

/// One record of a way.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WayRecord {
    /// What it is.
    pub thing: Thing,
    /// Its title. Never the name or the address of a person.
    pub words: String,
    /// The day it went out or went live.
    #[serde(default, with = "day::option", skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<String>", extend("format" = "date"))]
    pub day: Option<Date>,
    /// The day it ended or was taken down.
    #[serde(default, with = "day::option", skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<String>", extend("format" = "date"))]
    pub ended: Option<Date>,
    /// The hosts visits of it come from, at most [`MAX_PLACES`].
    #[serde(default)]
    pub hosts: Vec<String>,
    /// The pages of the project it belongs to, by their paths, at most [`MAX_PLACES`].
    #[serde(default)]
    pub pages: Vec<String>,
    /// Its numbers, at most three.
    #[serde(default)]
    pub measures: Vec<Measure>,
}

/// Something that happened on a day.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Happening {
    /// The day, in the time zone of the project.
    #[serde(with = "day")]
    #[schemars(with = "String", extend("format" = "date"))]
    pub day: Date,
    /// What kind of thing.
    pub kind: HappeningKind,
    /// The words of a person for it, such as "Entry live on Example Directory".
    pub words: String,
    /// What it happened to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thing: Option<Thing>,
}

/// The kinds of things that happen.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "kebab-case")]
pub enum HappeningKind {
    /// Something went out to people.
    Sent,
    /// Something was published.
    Published,
    /// Something of ours can be seen at another place from this day on.
    Live,
    /// It cannot be seen there any more.
    Gone,
    /// Somebody began to name the project.
    Named,
    /// Something that takes a while began.
    Began,
    /// It ended.
    Ended,
}

impl Declaration for WayDecl {
    const DECLARATION: ContractRef = ContractRef::from_static("attribution.way", 1);
    type Asked = WayAsked;
    type Answer = WayTold;

    fn name(&self) -> &DeclName {
        &self.name
    }

    fn problems(&self) -> Vec<String> {
        let mut problems = Vec::new();
        if !are_words(&self.words) {
            problems.push(format!("its words need 1 to {WORDS_LENGTH} characters"));
        }
        let kinds: BTreeSet<_> = self.kinds.iter().collect();
        if kinds.len() < self.kinds.len() {
            problems.push("it names a kind of record twice".to_owned());
        }
        problems
    }
}

impl WayDecl {
    /// Whether what somebody followed to this record came by this way.
    #[must_use]
    pub fn is_of(&self, record: &RecordRef) -> bool {
        self.name.module() == record.module.as_str() && self.kinds.contains(&record.kind)
    }
}

impl WayAsked {
    /// What there was in the days that were asked about. An answer to another question, too long, or with a number that
    /// contradicts itself is a mistake of the module, and nothing of it is shown.
    pub fn days(&self, told: WayTold) -> Answer<WayRead> {
        let (Self::Days { days, .. }, WayTold::Days(read)) = (self, told) else {
            return Err(wrong_answer("it answers another question"));
        };
        match read.problem(days) {
            Some(problem) => Err(wrong_answer(problem)),
            None => Ok(read),
        }
    }

    /// The record the site belongs to, if any.
    pub fn whose(&self, told: WayTold) -> Answer<Option<Owner>> {
        let (Self::Whose { path, .. }, WayTold::Whose(owner)) = (self, told) else {
            return Err(wrong_answer("it answers another question"));
        };
        if path.is_none() && owner.as_ref().is_some_and(|owner| owner.is_page) {
            return Err(wrong_answer("it knows a page that nobody named"));
        }
        Ok(owner)
    }
}

impl WayRead {
    /// The first thing that is wrong with it, if anything is.
    fn problem(&self, days: &Days) -> Option<String> {
        if self.records.len() > MAX_RECORDS || self.happened.len() > MAX_HAPPENINGS {
            return Some("it is longer than an answer can be".to_owned());
        }
        if let Some(problem) = problem_of(&self.measures) {
            return Some(format!("its row: {problem}"));
        }
        let mut things = BTreeSet::new();
        for record in &self.records {
            if !things.insert(&record.thing) {
                return Some(format!("'{}' stands there twice", record.words));
            }
            if let Some(problem) = record.problem() {
                return Some(format!("'{}': {problem}", record.words));
            }
        }
        let is_wrong = |one: &&Happening| {
            !are_words(&one.words) || one.day < days.first || one.day > days.last
        };
        let wrong = self.happened.iter().find(is_wrong)?;
        Some(format!(
            "'{}' has no words or is of another day",
            wrong.words
        ))
    }
}

impl WayRecord {
    fn problem(&self) -> Option<String> {
        if !are_words(&self.words) {
            return Some("it has no title or one that is too long".to_owned());
        }
        if self.hosts.len() > MAX_PLACES || self.pages.len() > MAX_PLACES {
            return Some(format!("it names more than {MAX_PLACES} places"));
        }
        if let (Some(day), Some(ended)) = (self.day, self.ended)
            && ended < day
        {
            return Some("it ended before it began".to_owned());
        }
        problem_of(&self.measures)
    }
}

/// What is wrong with the numbers of a row.
fn problem_of(measures: &[Measure]) -> Option<String> {
    if measures.len() > MAX_MEASURES {
        return Some(format!("more than {MAX_MEASURES} numbers"));
    }
    measures.iter().flat_map(Measure::problems).next()
}

fn are_words(text: &str) -> bool {
    !text.trim().is_empty() && text.chars().count() <= WORDS_LENGTH
}

fn wrong_answer(log: impl Into<String>) -> CallError {
    CallError::permanent("wrong_answer", log.into())
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::name::ModuleId;
    use serde_json::json;
    use time::macros::{date, datetime};
    use uuid::Uuid;

    use super::*;
    use crate::measure::Figure;

    const PROJECT: ProjectId = ProjectId(Uuid::from_u128(1));

    fn march() -> Days {
        Days {
            first: date!(2026 - 03 - 01),
            last: date!(2026 - 03 - 31),
            begins: datetime!(2026-03-01 00:00 UTC),
            ends: datetime!(2026-04-01 00:00 UTC),
        }
    }

    fn entry(id: u128) -> RecordRef {
        let (module, kind) = (
            ModuleId::from_static("submissions"),
            RecordKind::from_static("entry"),
        );
        RecordRef::new(module, kind, Uuid::from_u128(id))
    }

    fn entries() -> WayDecl {
        WayDecl {
            name: DeclName::from_static("submissions.entries"),
            way: Way::ENTRIES,
            words: "Entries".to_owned(),
            order: 50,
            kinds: vec![RecordKind::from_static("entry")],
        }
    }

    fn live(id: u128) -> WayRecord {
        WayRecord {
            thing: Thing::Record(entry(id)),
            words: "Example Directory".to_owned(),
            day: Some(date!(2026 - 03 - 12)),
            ended: None,
            hosts: vec!["directory.example".to_owned()],
            pages: Vec::new(),
            measures: Vec::new(),
        }
    }

    fn read() -> WayRead {
        WayRead {
            measures: vec![Measure::counted(
                "{value} live",
                "Pinler",
                Figure::of_value(14),
            )],
            records: vec![live(1), live(2)],
            more: 0,
            happened: vec![Happening {
                day: date!(2026 - 03 - 12),
                kind: HappeningKind::Live,
                words: "Entry live on Example Directory".to_owned(),
                thing: Some(Thing::Record(entry(1))),
            }],
        }
    }

    fn asked() -> WayAsked {
        WayAsked::Days {
            project: PROJECT,
            days: march(),
            before: None,
        }
    }

    fn whose(path: Option<&str>) -> WayAsked {
        WayAsked::Whose {
            project: PROJECT,
            host: "directory.example".to_owned(),
            path: path.map(str::to_owned),
            at: datetime!(2026-03-20 10:00 UTC),
        }
    }

    #[test]
    fn a_way_has_an_id_that_programs_can_keep() {
        for good in [Way::E_MAILS, Way::AI_ANSWERS, Way::OTHER_SITES] {
            assert_eq!(Way::parse(good.as_str()), Some(good));
        }
        for wrong in [
            "", "E-mails", "e--mails", "-mails", "mails-", "9-mails", "e mails",
        ] {
            assert_eq!(Way::parse(wrong), None, "{wrong}");
        }
        assert_eq!(Way::parse("x".repeat(61)), None);
        assert!(serde_json::from_value::<Way>(json!("no way")).is_err());
        assert_eq!(
            serde_json::to_value(Way::SEARCH).expect("JSON"),
            json!("search")
        );
    }

    #[test]
    fn a_record_belongs_to_the_way_of_its_module_and_kind() {
        let decl = entries();
        assert_eq!(WayDecl::DECLARATION.to_string(), "attribution.way@1");
        assert_eq!(decl.problems(), [] as [&str; 0]);
        assert!(decl.is_of(&entry(1)));
        let release = RecordRef {
            kind: RecordKind::from_static("release"),
            ..entry(1)
        };
        let elsewhere = RecordRef {
            module: ModuleId::from_static("mentions"),
            ..entry(1)
        };
        assert!(!decl.is_of(&release) && !decl.is_of(&elsewhere));
        let kind = RecordKind::from_static("entry");
        let wrong = WayDecl {
            words: " ".to_owned(),
            kinds: vec![kind.clone(), kind],
            ..entries()
        };
        assert_eq!(wrong.problems().len(), 2);
    }

    #[test]
    fn what_there_was_is_shown_when_it_is_whole() {
        assert_eq!(asked().days(WayTold::Days(read())), Ok(read()));
        let of_february = Happening {
            day: date!(2026 - 02 - 28),
            ..read().happened[0].clone()
        };
        let ended = WayRecord {
            ended: Some(date!(2026 - 03 - 11)),
            ..live(3)
        };
        let placed = WayRecord {
            hosts: vec!["directory.example".to_owned(); 6],
            ..live(3)
        };
        let share = Measure::counted("{value} of {of}", "Pinler", Figure::part(5, 4));
        let table = [
            (
                WayRead {
                    records: vec![live(1), live(1)],
                    ..read()
                },
                "stands there twice",
            ),
            (
                WayRead {
                    records: vec![ended],
                    ..read()
                },
                "ended before it began",
            ),
            (
                WayRead {
                    records: vec![placed],
                    ..read()
                },
                "more than 5 places",
            ),
            (
                WayRead {
                    measures: vec![share],
                    ..read()
                },
                "more than what it is a part of",
            ),
            (
                WayRead {
                    measures: vec![read().measures[0].clone(); 4],
                    ..read()
                },
                "more than 3 numbers",
            ),
            (
                WayRead {
                    happened: vec![of_february],
                    ..read()
                },
                "of another day",
            ),
            (
                WayRead {
                    records: (0..201).map(live).collect(),
                    ..read()
                },
                "longer than an answer",
            ),
        ];
        for (read, expected) in table {
            let mistake = asked().days(WayTold::Days(read)).expect_err(expected);
            assert_eq!(&*mistake.code, "wrong_answer");
            assert!(mistake.log.contains(expected), "{}", mistake.log);
        }
    }

    #[test]
    fn a_site_belongs_to_one_record_or_to_none() {
        let owner = |is_page| Owner {
            record: entry(1),
            is_page,
        };
        let by_host = whose(None).whose(WayTold::Whose(Some(owner(false))));
        assert_eq!(by_host, Ok(Some(owner(false))));
        let by_page = whose(Some("/tools/acme")).whose(WayTold::Whose(Some(owner(true))));
        assert_eq!(by_page, Ok(Some(owner(true))));
        assert_eq!(whose(None).whose(WayTold::Whose(None)), Ok(None));
        for mistake in [
            whose(None).whose(WayTold::Whose(Some(owner(true)))),
            whose(None).whose(WayTold::Days(read())),
            asked().whose(WayTold::Whose(None)),
        ] {
            assert_eq!(mistake.expect_err("a mistake").code, "wrong_answer");
        }
    }
}

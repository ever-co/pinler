// SPDX-License-Identifier: Apache-2.0
//! A kind of signal: where it is read, what makes two findings the same, what is kept, and how it reads in a sentence.
//!
//! What is kept has a closed list of names ([`Field`]), and none of them is about a person. A field of a job that is in
//! no list of a file is a mistake of the file, so a new field of the catalog stays out until somebody decides about it.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::Deserialize;

/// The kinds of this version, by file name.
pub const FILES: [(&str, &str); 11] = [
    ("job-ads", include_str!("../data/kinds/job-ads.yaml")),
    ("money", include_str!("../data/kinds/money.yaml")),
    ("news", include_str!("../data/kinds/news.yaml")),
    ("numbers", include_str!("../data/kinds/numbers.yaml")),
    (
        "own-numbers",
        include_str!("../data/kinds/own-numbers.yaml"),
    ),
    ("page", include_str!("../data/kinds/page.yaml")),
    ("posts", include_str!("../data/kinds/posts.yaml")),
    ("questions", include_str!("../data/kinds/questions.yaml")),
    ("releases", include_str!("../data/kinds/releases.yaml")),
    ("reviews", include_str!("../data/kinds/reviews.yaml")),
    ("software", include_str!("../data/kinds/software.yaml")),
];

/// One file of `data/kinds`.
#[derive(Debug, Clone, PartialEq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(title = "A kind of signal")]
pub struct Kind {
    /// The name of the file. It is part of the mark of every finding, so it never changes.
    pub kind: String,
    /// Goes up when the file says something else.
    pub version: u32,
    /// How the kind is called on a page.
    pub title: Words,
    /// What can be watched for it.
    pub about: Vec<About>,
    /// How often a watch looks, until somebody chooses.
    pub every: Every,
    /// Whether a watch has words of its own for it.
    #[serde(default)]
    pub words: OurWords,
    /// A piece of the text that is kept for a time. Without it no text is kept.
    #[serde(default)]
    pub text: Option<KeptText>,
    /// Where it is read, in this order. Two reads that ask the same thing the same are one call.
    pub reads: Vec<Read>,
    /// The numbers it reads, by name.
    #[serde(default)]
    pub measures: BTreeMap<String, Measure>,
    /// What can have happened, by name, with its sentences.
    pub tells: BTreeMap<String, Happening>,
}

/// A text in the languages of Pinler.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Words<T = String> {
    /// English.
    pub en: T,
    /// German.
    pub de: T,
}

/// What a watch is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum About {
    /// A company, by its site.
    Company,
    /// One page of the web.
    Page,
    /// A repository of source code.
    Repository,
    /// A package in a registry.
    Package,
    /// An app in a store.
    App,
    /// A product or a business on a site of reviews.
    Product,
    /// Words.
    Topic,
    /// The project itself.
    Own,
}

/// How often.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Every {
    /// Once an hour.
    Hour,
    /// Once a day.
    Day,
    /// Once a week.
    Week,
    /// Once a month.
    Month,
}

/// Whether a watch has words of its own.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum OurWords {
    /// The kind asks for none.
    #[default]
    None,
    /// With words only what has one of them is found.
    Can,
    /// Without words nothing is found.
    Must,
}

/// How much of a text is kept, and how long.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct KeptText {
    /// Characters.
    #[schemars(range(min = 1, max = 200))]
    pub at_most: u16,
    /// Then the text goes, and title, link and day stay.
    #[schemars(range(min = 1, max = 90))]
    pub days: u16,
}

/// One place where a kind is read.
#[derive(Debug, Clone, PartialEq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Read {
    /// Who reads.
    #[serde(default)]
    pub with: Reader,
    /// The job of the catalog whose fields the answer has. The feed reader and the host of a repository answer with the
    /// fields of a job as well. A page and our own numbers have none.
    #[serde(default)]
    pub job: Option<String>,
    /// Which tools may do the job.
    #[serde(default)]
    pub tools: Tools,
    /// What it is read for. Each is in `about` of the kind.
    #[serde(rename = "for")]
    pub about: Vec<About>,
    /// Whether it is read at every look.
    #[serde(default)]
    pub when: When,
    /// Seldomer than the watch looks.
    #[serde(default)]
    pub every: Option<Every>,
    /// What the job is asked: its fields, with places such as `{site}`.
    #[serde(default)]
    pub ask: BTreeMap<String, Ask>,
    /// What is kept: our name, and the field of the answer. Of several fields the first that has something.
    #[serde(default)]
    pub gives: BTreeMap<Field, OneOrMore>,
    /// Names that are kept only when another field of the answer has something, such as the site of a buyer: a buyer
    /// without a site can be a person. The rest of the finding stays.
    #[serde(default)]
    pub only_with: BTreeMap<Field, String>,
    /// The numbers it gives: our name, and the field of the answer. `rows` is how many rows the answer has.
    #[serde(default)]
    pub counts: BTreeMap<String, String>,
    /// Which company a row is about. It is compared with the watched one and then dropped.
    #[serde(default)]
    pub whose: Option<Whose>,
    /// Fields that are only searched for our words, in memory, and then dropped. What is kept is searched as well.
    #[serde(default)]
    pub looks_in: Vec<String>,
    /// Fields that are dropped before anything else happens.
    #[serde(default)]
    pub leave_out: Vec<String>,
    /// What makes two findings the same. Each line is one mark of a finding, when all its fields have something. A
    /// finding whose mark is known, one is enough, is no news. A finding without any mark is not kept.
    #[serde(default)]
    pub same: Vec<Vec<Same>>,
    /// What it can tell, by the names of `tells` of the kind.
    pub tells: Vec<String>,
}

/// Who reads.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Reader {
    /// A tool of the toolbox.
    #[default]
    Toolbox,
    /// Our reader of feeds.
    Feed,
    /// The host of the source code, by its own connection.
    Host,
    /// Our reader of pages.
    Page,
    /// The parts of Pinler that offer a number of a day.
    OwnNumbers,
}

/// Which tools may do a job.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Tools {
    /// Free ones first, then paid ones inside the limit of the project.
    #[default]
    Any,
    /// Only those that cost nothing.
    Free,
}

/// Whether a read is done at every look.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum When {
    /// At every look.
    #[default]
    Always,
    /// Only when no read above it had an answer for this thing.
    NoAnswerBefore,
}

/// What a field of a job is asked with.
#[derive(Debug, Clone, PartialEq, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Ask {
    /// A number.
    Number(u32),
    /// A text, which can have places.
    Text(String),
    /// Several texts.
    List(Vec<String>),
}

/// One field, or several of which the first that has something counts.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum OneOrMore {
    /// One field.
    One(String),
    /// Several, the best first.
    More(Vec<String>),
}

impl OneOrMore {
    /// The fields, in order.
    #[must_use]
    pub fn all(&self) -> &[String] {
        match self {
            Self::One(field) => std::slice::from_ref(field),
            Self::More(fields) => fields,
        }
    }
}

/// Which company a row is about.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Whose {
    /// The field with the site of the company.
    #[serde(default)]
    pub site: Option<String>,
    /// The field with its name.
    #[serde(default)]
    pub name: Option<String>,
}

/// Everything a finding can keep. There is no name here for somebody who wrote, asked, reviewed or answers a phone, and
/// names, addresses and numbers of persons inside a text are taken out before it is kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Field {
    /// The number of the record at its source.
    Number,
    /// The title or the headline.
    Title,
    /// Where: a town, a forum, a site of reviews.
    Place,
    /// When it happened.
    Day,
    /// Where it can be read. An answer without it takes the address of the watched thing, when that has one: a page, a
    /// repository, a package, an app, a product. A company and a topic have none, so there a finding without an address is
    /// not kept, and a tool that never gives one is not asked.
    Link,
    /// The start of the text, for a time. Needs `text` of the kind.
    Text,
    /// The version that came out.
    Version,
    /// What the source calls it, as `opens-office`.
    What,
    /// Which round of money.
    Round,
    /// In US dollars.
    AmountUsd,
    /// An amount of money in `currency`.
    Amount,
    /// The currency of the amounts, as `EUR`.
    Currency,
    /// The company that was bought.
    Target,
    /// Its site.
    TargetSite,
    /// The company that buys.
    Buyer,
    /// Its site.
    BuyerSite,
    /// How many there are in all. It is news when there are more than at the look before; `{more}` is how many more.
    Count,
    /// Of 5.
    Rating,
    /// A price before.
    Was,
    /// And after.
    Now,
    /// The lines that went and the lines that came.
    Lines,
}

/// A part of a mark, and how it is made even.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Same {
    /// As it is.
    Number,
    /// Small letters, no marks, single spaces.
    Title,
    /// As a title.
    Place,
    /// Which of our words it has. The one part that is in no field: the words are looked for in what is kept and in
    /// `looks-in`.
    Word,
    /// Without a `v` before it.
    Version,
    /// In small letters.
    Round,
    /// Site and path, without what follows `?` and `#`.
    Link,
    /// As it is.
    Count,
    /// As a title.
    Target,
    /// As a title.
    Buyer,
    /// The hash of the lines that changed.
    Lines,
    /// The day in UTC.
    Day,
    /// The month of the day.
    Month,
}

impl Same {
    /// The field it is made of. A word of ours has none.
    #[must_use]
    pub fn field(self) -> Option<Field> {
        Some(match self {
            Self::Word => return None,
            Self::Number => Field::Number,
            Self::Title => Field::Title,
            Self::Place => Field::Place,
            Self::Version => Field::Version,
            Self::Round => Field::Round,
            Self::Link => Field::Link,
            Self::Count => Field::Count,
            Self::Target => Field::Target,
            Self::Buyer => Field::Buyer,
            Self::Lines => Field::Lines,
            Self::Day | Self::Month => Field::Day,
        })
    }
}

/// A number that is read once a day.
#[derive(Debug, Clone, PartialEq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Measure {
    /// What the number is, which says how the rules read it.
    pub figures: Figures,
    /// How it is called, as "Stars".
    pub title: Words,
    /// How new ones are called after a number, as "new stars".
    #[serde(default)]
    pub new: Option<Words>,
}

/// What a number is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Figures {
    /// So many on this day.
    Amount,
    /// So many in all. The rules read what came since the day before.
    Level,
    /// A mark or an estimate. Only a line that somebody sets is watched on it.
    Mark,
}

/// Something that can have happened.
#[derive(Debug, Clone, PartialEq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Happening {
    /// 1 to 5. In a message with room for ten signals those with more stand first.
    #[schemars(range(min = 1, max = 5))]
    pub weight: u8,
    /// How it reads.
    pub sentences: Words<Sentences>,
}

/// The sentences of one language. In each list the first counts whose places all have a value, so the last one has only
/// places that always do.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Sentences {
    /// For one finding.
    pub one: Vec<String>,
    /// For several of one thing at one look: `{n}` is how many.
    pub many: Vec<String>,
}

impl Kind {
    /// Reads a file.
    ///
    /// # Errors
    ///
    /// When the text is no YAML or has a name that is not in the schema.
    pub fn read(text: &str) -> Result<Self, serde_saphyr::Error> {
        serde_saphyr::from_str(text)
    }
}

/// The places of a sentence, in order: `{site}` is `site`.
pub fn places(sentence: &str) -> impl Iterator<Item = &str> {
    sentence
        .split('{')
        .skip(1)
        .filter_map(|rest| rest.split_once('}').map(|(place, _)| place))
}

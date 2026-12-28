// SPDX-License-Identifier: Apache-2.0
//! The counts of one day, made from its samples and answers. The day of an answer is the day in UTC its sample was due,
//! or the day it was asked when it was imported. The figures and the pages read only these counts.

use std::collections::{BTreeMap, BTreeSet};

use uuid::Uuid;

use crate::tables::kinds::{MentionState, SlotState, Tone};

/// What is counted together on a day: a prompt on an engine in a country.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Pair {
    pub(crate) prompt: Uuid,
    pub(crate) engine: Uuid,
    pub(crate) country: String,
}

/// A sample of the day.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Sample {
    pub(crate) pair: Pair,
    pub(crate) state: SlotState,
}

/// How an answer came out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Came {
    Answered,
    Refused,
    Empty,
}

/// What an answer does with a company.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Verdict {
    pub(crate) company: Uuid,
    pub(crate) state: MentionState,
    pub(crate) recommended: bool,
    pub(crate) tone: Option<Tone>,
    pub(crate) position: Option<i32>,
}

/// A page an answer cites, by its place among the links, from 1.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Cited {
    pub(crate) domain: String,
    pub(crate) kind: Option<String>,
    pub(crate) place: i64,
}

/// An answer of the day with what came with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Answered {
    pub(crate) pair: Pair,
    /// It was imported, so no sample of the day stands for it.
    pub(crate) imported: bool,
    pub(crate) came: Came,
    pub(crate) verdicts: Vec<Verdict>,
    pub(crate) cited: Vec<Cited>,
    /// The searches behind it, as they are compared.
    pub(crate) searches: BTreeSet<String>,
}

/// The samples of a pair.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct PairDay {
    pub(crate) planned: i32,
    pub(crate) answered: i32,
    pub(crate) refused: i32,
    pub(crate) empty: i32,
    pub(crate) not_checked: i32,
}

/// What the answers of a pair did with one company.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct CompanyDay {
    pub(crate) named: i32,
    pub(crate) recommended: i32,
    pub(crate) knows_nothing: i32,
    /// The answers that give it a place among the companies they name. One a judge left out is named without a place.
    pub(crate) placed: i32,
    pub(crate) position_sum: i64,
    /// The sum of the squares of its places, for how far they spread.
    pub(crate) position_squares: i64,
    pub(crate) first_places: i32,
    pub(crate) positive: i32,
    pub(crate) neutral: i32,
    pub(crate) mixed: i32,
    pub(crate) negative: i32,
}

impl CompanyDay {
    /// The counts of two companies that are one, for a day whose answers are gone. An answer that named both counts once,
    /// and which ones did is no longer known, so no count passes the answers read for one of them.
    pub(crate) fn joined(self, other: Self, read: i32) -> Self {
        let named = (self.named + other.named).min(read);
        let both = self.placed + other.placed;
        let placed = both.min(named);
        let scaled = |sum: i64| {
            if both > placed {
                sum * i64::from(placed) / i64::from(both)
            } else {
                sum
            }
        };
        let toned = self.toned() + other.toned();
        let tone = |one: i32, two: i32| {
            let sum = i64::from(one + two);
            let kept = sum * i64::from(named) / i64::from(toned.max(named).max(1));
            i32::try_from(kept).unwrap_or(named)
        };
        Self {
            named,
            recommended: (self.recommended + other.recommended).min(named),
            knows_nothing: (self.knows_nothing + other.knows_nothing).min(read - named),
            placed,
            position_sum: scaled(self.position_sum + other.position_sum),
            position_squares: scaled(self.position_squares + other.position_squares),
            first_places: (self.first_places + other.first_places).min(placed),
            positive: tone(self.positive, other.positive),
            neutral: tone(self.neutral, other.neutral),
            mixed: tone(self.mixed, other.mixed),
            negative: tone(self.negative, other.negative),
        }
    }

    /// The answers whose tone towards it is known.
    const fn toned(self) -> i32 {
        self.positive + self.neutral + self.mixed + self.negative
    }
}

/// How the answers of a pair cited one domain.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct DomainDay {
    pub(crate) kind: Option<String>,
    pub(crate) citations: i32,
    pub(crate) answers: i32,
    pub(crate) place_sum: i64,
    pub(crate) answers_naming_brand: i32,
}

/// How often a search ran behind the answers of a pair.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct SearchDay {
    pub(crate) answers: i32,
    /// Those of them that were read for the brand.
    pub(crate) answers_read: i32,
    pub(crate) answers_naming_brand: i32,
}

/// The counts of a day.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Counts {
    pub(crate) pairs: BTreeMap<Pair, PairDay>,
    pub(crate) companies: BTreeMap<(Pair, Uuid), CompanyDay>,
    /// The answers read for each company, whether they name it or not.
    pub(crate) reads: BTreeMap<(Pair, Uuid), i32>,
    pub(crate) domains: BTreeMap<(Pair, String), DomainDay>,
    pub(crate) searches: BTreeMap<(Pair, String), SearchDay>,
}

/// Whether an answer in this state names the company. A company no judge has ruled on yet counts as named, as it does
/// by names alone.
pub(crate) const fn is_named(state: MentionState) -> bool {
    matches!(state, MentionState::Named | MentionState::Unjudged)
}

/// Counts a day. A sample still waiting or being asked is planned and nothing else yet.
pub(crate) fn count(samples: &[Sample], answers: &[Answered], brand: Option<Uuid>) -> Counts {
    let mut counts = Counts::default();
    for sample in samples {
        let day = counts.pairs.entry(sample.pair.clone()).or_default();
        day.planned += 1;
        match sample.state {
            SlotState::Planned | SlotState::Running => {}
            SlotState::Answered => day.answered += 1,
            SlotState::Refused => {
                day.answered += 1;
                day.refused += 1;
            }
            SlotState::Empty => day.empty += 1,
            SlotState::Failed | SlotState::Skipped | SlotState::Late => day.not_checked += 1,
        }
    }
    for answer in answers {
        if answer.imported {
            let day = counts.pairs.entry(answer.pair.clone()).or_default();
            day.planned += 1;
            match answer.came {
                Came::Answered => day.answered += 1,
                Came::Refused => {
                    day.answered += 1;
                    day.refused += 1;
                }
                Came::Empty => day.empty += 1,
            }
        }
        count_answer(&mut counts, answer, brand);
    }
    counts
}

fn count_answer(counts: &mut Counts, answer: &Answered, brand: Option<Uuid>) {
    let has_text = answer.came != Came::Empty;
    let on_brand = answer
        .verdicts
        .iter()
        .find(|verdict| Some(verdict.company) == brand);
    let brand_named = i32::from(on_brand.is_some_and(|verdict| is_named(verdict.state)));
    let brand_read = i32::from(on_brand.is_some() && has_text);
    if has_text {
        for verdict in &answer.verdicts {
            let key = (answer.pair.clone(), verdict.company);
            *counts.reads.entry(key).or_default() += 1;
        }
    }
    for verdict in &answer.verdicts {
        let named = is_named(verdict.state);
        let unknown = verdict.state == MentionState::KnowsNothing;
        if !named && !unknown {
            continue;
        }
        let key = (answer.pair.clone(), verdict.company);
        let day = counts.companies.entry(key).or_default();
        if unknown {
            day.knows_nothing += 1;
            continue;
        }
        day.named += 1;
        day.recommended += i32::from(verdict.recommended);
        if let Some(place) = verdict.position.map(i64::from) {
            day.placed += 1;
            day.position_sum += place;
            day.position_squares += place * place;
            day.first_places += i32::from(place == 1);
        }
        match verdict.tone {
            Some(Tone::Positive) => day.positive += 1,
            Some(Tone::Neutral) => day.neutral += 1,
            Some(Tone::Mixed) => day.mixed += 1,
            Some(Tone::Negative) => day.negative += 1,
            None => {}
        }
    }
    let mut cited = BTreeSet::new();
    for page in &answer.cited {
        let key = (answer.pair.clone(), page.domain.clone());
        let day = counts.domains.entry(key).or_default();
        day.citations += 1;
        day.place_sum += page.place;
        if day.kind.is_none() {
            day.kind.clone_from(&page.kind);
        }
        if cited.insert(&page.domain) {
            day.answers += 1;
            day.answers_naming_brand += brand_named;
        }
    }
    for search in &answer.searches {
        let key = (answer.pair.clone(), search.clone());
        let day = counts.searches.entry(key).or_default();
        day.answers += 1;
        day.answers_read += brand_read;
        day.answers_naming_brand += brand_named;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BRAND: Uuid = Uuid::from_u128(1);
    const RIVAL: Uuid = Uuid::from_u128(2);

    fn pair() -> Pair {
        Pair {
            prompt: Uuid::from_u128(10),
            engine: Uuid::from_u128(20),
            country: "US".to_owned(),
        }
    }

    fn sample(state: SlotState) -> Sample {
        Sample {
            pair: pair(),
            state,
        }
    }

    fn names(company: Uuid, position: i32, tone: Tone, recommended: bool) -> Verdict {
        Verdict {
            company,
            state: MentionState::Named,
            recommended,
            tone: Some(tone),
            position: Some(position),
        }
    }

    fn in_state(company: Uuid, state: MentionState) -> Verdict {
        Verdict {
            company,
            state,
            recommended: false,
            tone: None,
            position: None,
        }
    }

    fn cites(domain: &str, place: i64) -> Cited {
        Cited {
            domain: domain.to_owned(),
            kind: None,
            place,
        }
    }

    fn answer(verdicts: Vec<Verdict>, cited: Vec<Cited>, searches: &[&str]) -> Answered {
        Answered {
            pair: pair(),
            imported: false,
            came: Came::Answered,
            verdicts,
            cited,
            searches: searches.iter().map(|one| (*one).to_owned()).collect(),
        }
    }

    #[test]
    fn a_sample_counts_as_it_ended_and_only_once_planned_while_it_waits() {
        use SlotState::{Answered, Empty, Failed, Late, Planned, Refused, Running, Skipped};
        let states = [
            Planned, Running, Answered, Answered, Refused, Empty, Failed, Skipped, Late,
        ];
        let samples: Vec<Sample> = states.into_iter().map(sample).collect();
        let counts = count(&samples, &[], Some(BRAND));
        let expected = PairDay {
            planned: 9,
            answered: 3,
            refused: 1,
            empty: 1,
            not_checked: 3,
        };
        assert_eq!(counts.pairs.get(&pair()), Some(&expected));
        assert_eq!(counts.companies.len(), 0);
    }

    #[test]
    fn a_company_counts_where_it_is_named_and_apart_where_the_engine_does_not_know_it() {
        let answers = [
            answer(
                vec![
                    names(BRAND, 1, Tone::Positive, true),
                    names(RIVAL, 2, Tone::Neutral, false),
                ],
                vec![],
                &[],
            ),
            answer(
                vec![
                    names(BRAND, 3, Tone::Negative, false),
                    in_state(RIVAL, MentionState::OtherCompany),
                ],
                vec![],
                &[],
            ),
            answer(
                vec![
                    in_state(BRAND, MentionState::KnowsNothing),
                    in_state(RIVAL, MentionState::Unjudged),
                ],
                vec![],
                &[],
            ),
        ];
        let counts = count(&[], &answers, Some(BRAND));
        let brand = CompanyDay {
            named: 2,
            recommended: 1,
            knows_nothing: 1,
            placed: 2,
            position_sum: 4,
            position_squares: 10,
            first_places: 1,
            positive: 1,
            negative: 1,
            ..CompanyDay::default()
        };
        let rival = CompanyDay {
            named: 2,
            placed: 1,
            position_sum: 2,
            position_squares: 4,
            neutral: 1,
            ..CompanyDay::default()
        };
        assert_eq!(counts.companies.get(&(pair(), BRAND)), Some(&brand));
        assert_eq!(counts.companies.get(&(pair(), RIVAL)), Some(&rival));
        let read = BTreeMap::from([((pair(), BRAND), 3), ((pair(), RIVAL), 3)]);
        assert_eq!(counts.reads, read, "also where it is not named");
        assert_eq!(
            counts.pairs.len(),
            0,
            "a sampled answer is counted by its sample"
        );
    }

    #[test]
    fn an_answer_counts_for_a_company_only_once_it_was_read_for_it() {
        let not_named = |company| in_state(company, MentionState::NotNamed);
        let empty = Answered {
            came: Came::Empty,
            ..answer(vec![not_named(BRAND)], vec![], &[])
        };
        let answers = [
            answer(vec![not_named(BRAND), not_named(RIVAL)], vec![], &[]),
            answer(vec![not_named(BRAND)], vec![], &[]),
            answer(vec![], vec![], &[]),
            empty,
        ];
        let counts = count(&[], &answers, Some(BRAND));
        let read = BTreeMap::from([((pair(), BRAND), 2), ((pair(), RIVAL), 1)]);
        assert_eq!(counts.reads, read);
        assert_eq!(counts.companies.len(), 0, "none of them names it");
    }

    #[test]
    fn a_domain_counts_each_page_and_each_answer_once() {
        let answers = [
            answer(
                vec![names(BRAND, 1, Tone::Neutral, false)],
                vec![
                    cites("acme.test", 1),
                    cites("reviews.example.com", 2),
                    cites("acme.test", 4),
                ],
                &["salon software"],
            ),
            answer(
                vec![in_state(BRAND, MentionState::NotNamed)],
                vec![cites("acme.test", 2)],
                &["salon software", "booking app"],
            ),
        ];
        let counts = count(&[], &answers, Some(BRAND));
        let own = DomainDay {
            kind: None,
            citations: 3,
            answers: 2,
            place_sum: 7,
            answers_naming_brand: 1,
        };
        assert_eq!(
            counts.domains.get(&(pair(), "acme.test".to_owned())),
            Some(&own)
        );
        let software = SearchDay {
            answers: 2,
            answers_read: 2,
            answers_naming_brand: 1,
        };
        assert_eq!(
            counts.searches.get(&(pair(), "salon software".to_owned())),
            Some(&software)
        );
        assert_eq!(counts.searches.len(), 2);
    }

    #[test]
    fn a_search_tells_the_answers_nobody_read_for_the_brand_apart() {
        let search = ["salon software"];
        let answers = [
            answer(vec![names(BRAND, 1, Tone::Neutral, false)], vec![], &search),
            answer(
                vec![in_state(BRAND, MentionState::NotNamed)],
                vec![],
                &search,
            ),
            answer(vec![names(RIVAL, 1, Tone::Neutral, false)], vec![], &search),
            answer(vec![], vec![], &search),
        ];
        let of = |brand: Option<Uuid>| {
            let counts = count(&[], &answers, brand);
            let day = counts.searches.get(&(pair(), "salon software".to_owned()));
            day.map(|day| (day.answers, day.answers_read, day.answers_naming_brand))
        };
        assert_eq!(of(Some(BRAND)), Some((4, 2, 1)));
        assert_eq!(of(None), Some((4, 0, 0)), "a project without a brand");
    }

    #[test]
    fn two_companies_that_are_one_never_pass_the_answers_of_their_day() {
        let day = |named, position_sum| CompanyDay {
            named,
            recommended: named,
            placed: named,
            position_sum,
            positive: named,
            ..CompanyDay::default()
        };
        let apart = day(2, 4).joined(day(1, 1), 6);
        assert_eq!(apart, day(3, 5));
        let over = day(4, 8).joined(day(4, 4), 6);
        assert_eq!(over, day(6, 9));
        let sour = CompanyDay {
            positive: 1,
            negative: 3,
            ..day(4, 4)
        };
        let mixed = day(4, 8).joined(sour, 6);
        assert_eq!((mixed.named, mixed.positive, mixed.negative), (6, 3, 2));
    }

    #[test]
    fn an_imported_answer_stands_for_its_own_sample() {
        let imported = |came| Answered {
            imported: true,
            came,
            ..answer(vec![], vec![], &[])
        };
        let answers = [Came::Answered, Came::Refused, Came::Empty].map(imported);
        let counts = count(&[sample(SlotState::Answered)], &answers, None);
        let expected = PairDay {
            planned: 4,
            answered: 3,
            refused: 1,
            empty: 1,
            not_checked: 0,
        };
        assert_eq!(counts.pairs.get(&pair()), Some(&expected));
    }
}

// SPDX-License-Identifier: Apache-2.0
//! A report made of the classified answers of a project: the answers of its buckets in groups, the groups with the most
//! answers first, and the newest answers of each group as its evidence.

use std::collections::BTreeMap;

use ever_pinler_projects_api::ProjectId;
use ever_pinler_research_data_api::{Bucket, BucketCount, ClassifiedAnswer};

use crate::definitions::{Definition, GroupBy};
use crate::key::group_key;

/// A part of a list: how many, after how many.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Page {
    pub(crate) limit: u64,
    pub(crate) offset: u64,
}

impl Page {
    pub(crate) fn of<T>(self, all: Vec<T>) -> Vec<T> {
        let offset = usize::try_from(self.offset).unwrap_or(usize::MAX);
        let limit = usize::try_from(self.limit).unwrap_or(usize::MAX);
        all.into_iter().skip(offset).take(limit).collect()
    }
}

/// What a reader asks of a report.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Asked<'a> {
    /// Which groups.
    pub(crate) groups: Page,
    /// Which answers of each group.
    pub(crate) evidence: Page,
    /// Only the group with this key.
    pub(crate) only: Option<&'a str>,
}

/// A group: a question, or a question and an engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Group {
    pub(crate) key: String,
    pub(crate) question: String,
    /// The engine, when the report groups by it.
    pub(crate) engine: Option<String>,
    /// How many answers it holds.
    pub(crate) samples: u64,
    /// The asked part of them, the newest first.
    pub(crate) evidence: Vec<ClassifiedAnswer>,
}

/// A page of a report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Report {
    /// How many answers of the project fall in each bucket, all eight named.
    pub(crate) coverage: BTreeMap<Bucket, u64>,
    /// How many groups there are, or one when a key was asked and is there.
    pub(crate) total_groups: u64,
    pub(crate) groups: Vec<Group>,
}

/// The report of a definition over the answers and counts of one project.
pub(crate) fn report(
    definition: &Definition,
    project: ProjectId,
    answers: Vec<ClassifiedAnswer>,
    counts: &[BucketCount],
    asked: Asked<'_>,
) -> Report {
    let mut coverage: BTreeMap<Bucket, u64> =
        Bucket::ALL.into_iter().map(|bucket| (bucket, 0)).collect();
    for count in counts.iter().filter(|count| count.project == project) {
        coverage.insert(count.bucket, count.count);
    }
    let taken = answers.into_iter().filter(|answer| {
        let is_own = answer.project == project;
        is_own && definition.include.contains(&answer.bucket)
    });
    let mut grouped: BTreeMap<(String, Option<String>), Vec<ClassifiedAnswer>> = BTreeMap::new();
    for answer in taken {
        let engine = match definition.group_by {
            GroupBy::Question => None,
            GroupBy::QuestionEngine => answer.engine.clone(),
        };
        grouped
            .entry((answer.question.clone(), engine))
            .or_default()
            .push(answer);
    }
    let mut groups: Vec<Group> = grouped
        .into_iter()
        .map(|((question, engine), answers)| Group {
            key: group_key(&question, engine.as_deref()),
            samples: u64::try_from(answers.len()).unwrap_or(u64::MAX),
            evidence: answers,
            question,
            engine,
        })
        .filter(|group| asked.only.is_none_or(|key| group.key == key))
        .collect();
    // The map gave them by question, then engine with none first: a stable sort by count keeps that order within a count.
    groups.sort_by_key(|group| std::cmp::Reverse(group.samples));
    let total_groups = u64::try_from(groups.len()).unwrap_or(u64::MAX);
    let groups = asked
        .groups
        .of(groups)
        .into_iter()
        .map(|mut group| {
            group.evidence.sort_by(|one, other| {
                let newest = other.recorded_at.cmp(&one.recorded_at);
                newest.then_with(|| (one.run, one.position).cmp(&(other.run, other.position)))
            });
            group.evidence = asked.evidence.of(group.evidence);
            group
        })
        .collect();
    Report {
        coverage,
        total_groups,
        groups,
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_research_data_api::RunId;
    use time::macros::datetime;
    use uuid::Uuid;

    use super::*;
    use crate::definitions::topic_gaps;

    const PROJECT: ProjectId = ProjectId(Uuid::from_u128(1));

    fn answer(
        run: u128,
        question: &str,
        engine: Option<&str>,
        bucket: Bucket,
        minute: u8,
    ) -> ClassifiedAnswer {
        ClassifiedAnswer {
            run: RunId(Uuid::from_u128(run)),
            project: PROJECT,
            provider: "made-up".to_owned(),
            recorded_at: datetime!(2026-03-02 09:00 UTC) + time::Duration::minutes(minute.into()),
            position: 0,
            question: question.to_owned(),
            engine: engine.map(str::to_owned),
            bucket,
            coverage_position: None,
            competing_position: None,
            competing_host: None,
        }
    }

    fn all() -> Asked<'static> {
        let page = Page {
            limit: 50,
            offset: 0,
        };
        Asked {
            groups: page,
            evidence: page,
            only: None,
        }
    }

    #[test]
    fn groups_with_more_answers_come_first_then_by_question_in_byte_order() {
        let gap = Bucket::CompetingNoOwned;
        let answers = vec![
            answer(1, "b", None, gap, 1),
            answer(2, "a", Some("x"), gap, 2),
            answer(3, "B", None, gap, 3),
            answer(4, "c", None, gap, 4),
            answer(5, "c", Some("y"), gap, 5),
            answer(6, "a", None, Bucket::OwnedCited, 6),
        ];
        let read = report(&topic_gaps(), PROJECT, answers, &[], all());
        let order: Vec<(&str, u64)> = read
            .groups
            .iter()
            .map(|group| (group.question.as_str(), group.samples))
            .collect();
        assert_eq!(order, [("c", 2), ("B", 1), ("a", 1), ("b", 1)]);
        assert_eq!(read.total_groups, 4);
        assert!(read.groups.iter().all(|group| group.engine.is_none()));
        assert_eq!(read.coverage.len(), 8);
        assert!(read.coverage.values().all(|count| *count == 0));
    }

    #[test]
    fn grouped_by_engine_a_question_without_one_comes_first() {
        let mut definition = topic_gaps();
        definition.group_by = GroupBy::QuestionEngine;
        let gap = Bucket::CompetingNoOwned;
        let answers = vec![
            answer(1, "a", Some("y"), gap, 1),
            answer(2, "a", Some("x"), gap, 2),
            answer(3, "a", None, gap, 3),
        ];
        let read = report(&definition, PROJECT, answers, &[], all());
        let engines: Vec<Option<&str>> = read
            .groups
            .iter()
            .map(|group| group.engine.as_deref())
            .collect();
        assert_eq!(engines, [None, Some("x"), Some("y")]);
        assert_eq!(read.groups[1].key, group_key("a", Some("x")));
    }

    #[test]
    fn evidence_is_the_newest_first_then_by_run_and_position() {
        let gap = Bucket::CompetingNoOwned;
        let mut second = answer(2, "a", None, gap, 5);
        second.position = 1;
        let answers = vec![
            answer(1, "a", None, gap, 1),
            answer(3, "a", None, gap, 5),
            second,
            answer(2, "a", None, gap, 5),
        ];
        let mut asked = all();
        asked.evidence = Page {
            limit: 3,
            offset: 0,
        };
        let read = report(&topic_gaps(), PROJECT, answers, &[], asked);
        let order: Vec<(u128, u32)> = read.groups[0]
            .evidence
            .iter()
            .map(|one| (one.run.0.as_u128(), one.position))
            .collect();
        assert_eq!(order, [(2, 0), (2, 1), (3, 0)]);
        assert_eq!(read.groups[0].samples, 4);
        asked.evidence = Page {
            limit: 3,
            offset: 3,
        };
        let rest = report(&topic_gaps(), PROJECT, read_again(), &[], asked);
        assert_eq!(rest.groups[0].evidence.len(), 1);
    }

    fn read_again() -> Vec<ClassifiedAnswer> {
        let gap = Bucket::CompetingNoOwned;
        (1..=4).map(|run| answer(run, "a", None, gap, 1)).collect()
    }

    #[test]
    fn a_key_keeps_one_group_and_counts_it_alone() {
        let gap = Bucket::CompetingNoOwned;
        let answers = vec![answer(1, "a", None, gap, 1), answer(2, "b", None, gap, 2)];
        let key = group_key("b", None);
        let mut asked = all();
        asked.only = Some(&key);
        let read = report(&topic_gaps(), PROJECT, answers.clone(), &[], asked);
        assert_eq!(
            (read.total_groups, read.groups[0].question.as_str()),
            (1, "b")
        );
        let unknown = "a".repeat(64);
        asked.only = Some(&unknown);
        let read = report(&topic_gaps(), PROJECT, answers, &[], asked);
        assert_eq!((read.total_groups, read.groups.len()), (0, 0));
    }

    #[test]
    fn coverage_counts_the_project_asked() {
        let other = ProjectId(Uuid::from_u128(2));
        let counts = [
            BucketCount {
                project: PROJECT,
                bucket: Bucket::NoAnswer,
                count: 3,
            },
            BucketCount {
                project: other,
                bucket: Bucket::NoAnswer,
                count: 9,
            },
        ];
        let read = report(&topic_gaps(), PROJECT, Vec::new(), &counts, all());
        assert_eq!(read.coverage[&Bucket::NoAnswer], 3);
        assert_eq!(read.coverage.values().sum::<u64>(), 3);
    }
}

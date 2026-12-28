// SPDX-License-Identifier: Apache-2.0
//! The product cards and the sponsored blocks inside answers, counted: the same title of the same site is one row.

use std::collections::{BTreeMap, BTreeSet};

use ever_pinler_answer_text::keys::name_key;
use uuid::Uuid;

/// One block of one answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Block {
    pub(crate) answer: Uuid,
    pub(crate) prompt: Uuid,
    pub(crate) title: String,
    /// The host its link leads to.
    pub(crate) site: Option<String>,
    pub(crate) price: Option<String>,
}

/// A block over all answers that show it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Shown {
    pub(crate) title: String,
    pub(crate) site: Option<String>,
    /// As the first of them shows it.
    pub(crate) price: Option<String>,
    pub(crate) answers: usize,
    /// The prompts whose answers show it, the one with most answers first.
    pub(crate) prompts: Vec<(Uuid, usize)>,
}

/// The rows by name and site, each with the answers of its prompts.
type Rows = BTreeMap<(String, Option<String>), (Shown, BTreeMap<Uuid, BTreeSet<Uuid>>)>;

/// The blocks that show the same thing as one row, the most shown first.
pub(crate) fn shown(blocks: Vec<Block>) -> Vec<Shown> {
    let mut found = Rows::new();
    for block in blocks {
        let key = (name_key(&block.title), block.site.clone());
        let (row, answers) = found.entry(key).or_insert_with(|| {
            let row = Shown {
                title: block.title,
                site: block.site,
                ..Shown::default()
            };
            (row, BTreeMap::new())
        });
        row.price = row.price.take().or(block.price);
        answers
            .entry(block.prompt)
            .or_default()
            .insert(block.answer);
    }
    let rows = found.into_values().map(|(row, by_prompt)| {
        let mut prompts: Vec<(Uuid, usize)> = by_prompt
            .into_iter()
            .map(|(prompt, answers)| (prompt, answers.len()))
            .collect();
        prompts.sort_by(|one, other| other.1.cmp(&one.1).then(one.0.cmp(&other.0)));
        Shown {
            answers: prompts.iter().map(|(_, answers)| answers).sum(),
            prompts,
            ..row
        }
    });
    let mut rows: Vec<Shown> = rows.collect();
    rows.sort_by(|one, other| {
        let most = other.answers.cmp(&one.answers);
        most.then_with(|| one.title.cmp(&other.title))
            .then_with(|| one.site.cmp(&other.site))
    });
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(answer: u128, prompt: u128, title: &str, price: Option<&str>) -> Block {
        Block {
            answer: Uuid::from_u128(answer),
            prompt: Uuid::from_u128(prompt),
            title: title.to_owned(),
            site: Some("cedar.example.com".to_owned()),
            price: price.map(str::to_owned),
        }
    }

    #[test]
    fn the_same_title_of_the_same_site_is_one_row_that_counts_each_answer_once() {
        let mut other_site = block(3, 7, "Cedar Suite", None);
        other_site.site = None;
        let rows = shown(vec![
            block(1, 7, "Cedar Suite", None),
            block(1, 7, "CEDAR suite", Some("29 US dollars")),
            block(2, 8, "Cedar Suite", Some("31 US dollars")),
            block(4, 8, "Cedar Suite", None),
            other_site,
        ]);
        assert_eq!(rows.len(), 2, "{rows:?}");
        let row = &rows[0];
        assert_eq!((row.title.as_str(), row.answers), ("Cedar Suite", 3));
        assert_eq!(row.price.as_deref(), Some("29 US dollars"));
        let prompts = [(Uuid::from_u128(8), 2), (Uuid::from_u128(7), 1)];
        assert_eq!(row.prompts, prompts);
        assert_eq!((rows[1].site.as_deref(), rows[1].answers), (None, 1));
    }
}

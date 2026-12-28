// SPDX-License-Identifier: Apache-2.0
//! What is different between two states of a text, as somebody reads it who has to say yes to the newer one.
//!
//! Nothing that a reader gets may change without a word about it here: another link behind the same words, bold words,
//! another picture. Two different blocks never answer that they are the same.

mod flat;
mod words;

#[cfg(test)]
mod tests;

use std::collections::HashSet;

use ever_pinler_templates_api::TemplateText;

pub(crate) use flat::{BlockKind, LinkChange, Other};
pub(crate) use words::{Stretch, Told};

use flat::{Flat, flat, line_of};
use words::{Budget, longest_common, shared, stayed, told};

/// Two blocks of a kind are one that changed when at least this share of their words stayed, in percent.
const ALIKE: usize = 40;

/// What is different between two texts.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Difference {
    pub(crate) subject: Vec<Stretch>,
    pub(crate) preview: Vec<Stretch>,
    /// Every block of the newer text in its place, and those that went where they stood.
    pub(crate) blocks: Vec<BlockChange>,
}

/// What became of a block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BlockChange {
    pub(crate) what: What,
    /// Its place in the newer text, such as `blocks.3.columns.1.2`. For one that went, its place in the older text.
    pub(crate) place: String,
    pub(crate) kind: BlockKind,
    pub(crate) words: Vec<Stretch>,
    /// The addresses of its links, in the order they are read.
    pub(crate) links: Vec<LinkChange>,
    /// What else is different.
    pub(crate) others: Vec<Other>,
}

/// What became of a block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum What {
    Same,
    Added,
    Removed,
    Changed,
}

/// What is different between two states of a text. With no older one, everything is new.
pub(crate) fn compare(before: Option<&TemplateText>, after: &TemplateText) -> Difference {
    let mut budget = Budget::default();
    let empty = Vec::new();
    let subject = before.map_or(&empty, |before| &before.subject);
    let preview = before.map_or(&empty, |before| &before.preview);
    let old = before.map(|before| flat(&before.body.blocks));
    Difference {
        subject: told(&line_of(subject), &line_of(&after.subject), &mut budget).words,
        preview: told(&line_of(preview), &line_of(&after.preview), &mut budget).words,
        blocks: blocks(
            &old.unwrap_or_default(),
            &flat(&after.body.blocks),
            &mut budget,
        ),
    }
}

fn blocks(old: &[Flat<'_>], new: &[Flat<'_>], budget: &mut Budget) -> Vec<BlockChange> {
    let stayed = stayed(old, new, budget, Flat::is_same);
    let mut changes = Vec::new();
    let (mut from, mut to) = (0, 0);
    let end = (old.len(), new.len());
    for (next_old, next_new) in stayed.into_iter().chain([end]) {
        gap(
            &old[from..next_old],
            &new[to..next_new],
            budget,
            &mut changes,
        );
        if let Some(same) = new.get(next_new) {
            changes.push(same.alone(What::Same, Told::Same));
        }
        (from, to) = (next_old + 1, next_new + 1);
    }
    changes
}

/// The blocks between two that stayed: those that say nearly the same are one that changed.
fn gap(old: &[Flat<'_>], new: &[Flat<'_>], budget: &mut Budget, changes: &mut Vec<BlockChange>) {
    let mut alike = HashSet::new();
    for (one, before) in old.iter().enumerate() {
        for (other, after) in new.iter().enumerate() {
            if is_alike(before, after, budget) {
                alike.insert((one, other));
            }
        }
    }
    let places = |blocks: &[Flat<'_>]| (0..blocks.len()).collect::<Vec<usize>>();
    let pairs = longest_common(&places(old), &places(new), |one, other| {
        alike.contains(&(*one, *other))
    });
    let (mut from, mut to) = (0, 0);
    let end = (old.len(), new.len());
    for (next_old, next_new) in pairs.into_iter().chain([end]) {
        let went = old[from..next_old].iter();
        changes.extend(went.map(|block| block.alone(What::Removed, Told::Removed)));
        let came = new[to..next_new].iter();
        changes.extend(came.map(|block| block.alone(What::Added, Told::Added)));
        if let (Some(before), Some(after)) = (old.get(next_old), new.get(next_new)) {
            changes.push(changed(before, after, budget));
        }
        (from, to) = (next_old + 1, next_new + 1);
    }
}

fn is_alike(one: &Flat<'_>, other: &Flat<'_>, budget: &mut Budget) -> bool {
    if one.kind != other.kind || one.column != other.column {
        return false;
    }
    let all = one.words + other.words;
    let is_read = budget.take(all);
    all == 0 || is_read && 200 * shared(&one.tokens, &other.tokens) >= ALIKE * all
}

fn changed(before: &Flat<'_>, after: &Flat<'_>, budget: &mut Budget) -> BlockChange {
    let line = told(&before.tokens, &after.tokens, budget);
    let links = before.links(after, budget);
    let mut others = before.others(after);
    let is_silent = others.is_empty()
        && line.words.iter().all(|one| one.told == Told::Same)
        && links.iter().all(|one| one.told == Told::Same);
    if (line.looks_different || is_silent) && !others.contains(&Other::Look) {
        others.push(Other::Look);
        others.sort_unstable();
    }
    BlockChange {
        what: What::Changed,
        place: after.place.clone(),
        kind: after.kind,
        words: line.words,
        links,
        others,
    }
}

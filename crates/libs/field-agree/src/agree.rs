// SPDX-License-Identifier: Apache-2.0

use std::collections::BTreeMap;

use crate::{Agreed, Agreement, Goes, Record, Side, Value, Winner, Write, tidy};

/// What there is to do in each field of two records. `mark` gets the name of a field and a tidy value.
///
/// A field that one of the records does not hold was not read, so nothing is known of it and it is left out.
#[must_use]
pub fn agree_records<'a>(
    theirs: &Record<'a>,
    ours: &Record<'a>,
    agreed: &BTreeMap<String, Agreed>,
    fields: &BTreeMap<&'a str, Goes>,
    mark: impl Fn(&str, &str) -> String,
) -> BTreeMap<&'a str, Agreement<'a>> {
    fields
        .iter()
        .filter_map(|(&field, &goes)| {
            let their_value = *theirs.get(field)?;
            let our_value = *ours.get(field)?;
            let mark = |value: &str| mark(field, value);
            let agreement = agree_field(their_value, our_value, agreed.get(field), goes, mark);
            Some((field, agreement))
        })
        .collect()
}

/// What there is to do in one field. `mark` gets a tidy value and gives the same mark for the same value.
#[must_use]
pub fn agree_field<'a>(
    theirs: Value<'a>,
    ours: Value<'a>,
    agreed: Option<&Agreed>,
    goes: Goes,
    mark: impl Fn(&str) -> String,
) -> Agreement<'a> {
    let their_mark = mark_of(theirs, &mark);
    let our_mark = mark_of(ours, &mark);
    if their_mark == our_mark {
        return Agreement {
            write: None,
            emptied: None,
            agreed: their_mark.map(plain),
        };
    }

    let last = agreed.map(|agreed| agreed.mark.as_str());
    let has_changed = |mark: &Option<String>| mark.is_some() && mark.as_deref() != last;
    let they_changed = has_changed(&their_mark);
    let we_changed = has_changed(&our_mark);
    let from = match (goes, they_changed, we_changed) {
        (Goes::BothWays(winner), true, true) => Some(decide(winner, theirs, ours)),
        (Goes::BothWays(_) | Goes::OnlyIn, true, _) => Some(Side::Theirs),
        (Goes::BothWays(_) | Goes::OnlyOut, _, true) => Some(Side::Ours),
        _ => None,
    };

    match from {
        Some(Side::Theirs) => Agreement {
            write: Some(Write {
                to: Side::Ours,
                value: theirs.text,
                lost: we_changed.then_some(ours.text),
            }),
            emptied: None,
            agreed: their_mark.map(plain),
        },
        Some(Side::Ours) => Agreement {
            write: Some(Write {
                to: Side::Theirs,
                value: ours.text,
                lost: they_changed.then_some(theirs.text),
            }),
            emptied: None,
            agreed: our_mark.map(plain),
        },
        None => {
            let emptied = match (&their_mark, &our_mark) {
                (None, _) => Some(Side::Theirs),
                (_, None) => Some(Side::Ours),
                _ => None,
            };
            stays(agreed, emptied)
        }
    }
}

/// Nothing is written though the sides differ: one of them took the value away, or changed what does not go across.
fn stays(agreed: Option<&Agreed>, emptied: Option<Side>) -> Agreement<'static> {
    let known = agreed.and_then(|agreed| agreed.emptied);
    Agreement {
        write: None,
        emptied: emptied.filter(|_| agreed.is_some() && emptied != known),
        agreed: agreed.map(|agreed| Agreed {
            mark: agreed.mark.clone(),
            emptied,
        }),
    }
}

fn decide(winner: Winner, theirs: Value<'_>, ours: Value<'_>) -> Side {
    match winner {
        Winner::Theirs => Side::Theirs,
        Winner::Ours => Side::Ours,
        Winner::Newer => match (theirs.changed_at, ours.changed_at) {
            (Some(there), Some(here)) if here > there => Side::Ours,
            _ => Side::Theirs,
        },
    }
}

fn mark_of(value: Value<'_>, mark: impl Fn(&str) -> String) -> Option<String> {
    let value = tidy(value.text);
    (!value.is_empty()).then(|| mark(&value))
}

const fn plain(mark: String) -> Agreed {
    Agreed {
        mark,
        emptied: None,
    }
}

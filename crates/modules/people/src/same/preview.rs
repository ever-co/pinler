// SPDX-License-Identifier: Apache-2.0
//! What becomes of two people when they are made one, before anybody does it: both beside each other, field by field, and
//! which value would stand.

use std::collections::BTreeSet;

use ever_pinler_core::problem::{FieldProblem, Problem};
use ever_pinler_people_api::{ContactId, person_not_found, same_person};
use time::OffsetDateTime;

use crate::people::merge::Take;
use crate::people::{AllFacts, Halt, People, Whole, fields};
use crate::tables::fact;

/// Why one of two values would stand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Why {
    /// The other one has none.
    OnlyOne,
    /// Both have the same.
    Same,
    /// The other address may not be written to.
    MayBeWrittenTo,
    /// It was seen later.
    Newer,
    /// Nobody knows which one is newer, so the one who stays keeps theirs.
    Own,
    /// The one who stays had one, and somebody took it away after the other one was seen.
    Emptied,
    /// Somebody chose it, and without them the other one would stand.
    Chosen,
}

/// What one of the two has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Has {
    pub(crate) value: String,
    pub(crate) seen_at: Option<OffsetDateTime>,
}

/// One line of the two beside each other.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Line {
    pub(crate) what: Take,
    /// What people read, as it stands within a sentence.
    pub(crate) label: String,
    pub(crate) stays: Option<Has>,
    pub(crate) goes: Option<Has>,
    /// Whether the value of the one who goes would stand.
    pub(crate) takes: bool,
    pub(crate) why: Why,
}

impl Line {
    /// The value that would not be shown any more.
    pub(crate) fn lost(&self) -> Option<&Has> {
        let lost = if self.takes { &self.stays } else { &self.goes };
        lost.as_ref().filter(|_| self.why != Why::Same)
    }
}

/// What an undo does not bring back. Somebody reads it before they merge.
pub(crate) const NOT_UNDONE: [&str; 4] = [
    "After 30 days they cannot be made two people again.",
    "What you write or change after the merge stays with the person who stays, also when you undo it. Only a new source stays with the one of the two it was given for.",
    "What you remove after the merge is not brought back by an undo.",
    "What was sent, or passed on to another system, after the merge is not taken back.",
];

/// The same for somebody who was merged before.
pub(crate) const EARLIER_ONE: &str = "One of them was merged with somebody else before. You can only undo that merge after you undid this one.";

/// How many lines somebody can take over.
const MOST_TAKEN: usize = 100;

/// Which of two addresses may be written to, as long as they are the ones that were asked about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MayWrite {
    addresses: [Option<String>; 2],
    may: [bool; 2],
}

/// What somebody decided about the lines of two people.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Choice {
    /// Each line becomes what the preview says.
    AsShown(MayWrite),
    /// These values of the one who goes stand. In every other line the one who stays keeps theirs when they have one.
    These(BTreeSet<Take>),
}

/// Two people as they are now, with everything known about them.
pub(crate) struct Both {
    pub(crate) stays: Whole,
    pub(crate) goes: Whole,
    facts: [AllFacts; 2],
    /// Whether one of them was merged before, and that can still be undone.
    has_earlier_one: bool,
}

impl People<'_> {
    /// Reads both. Two ids of one person are refused.
    pub(crate) async fn both(&self, stays: ContactId, goes: ContactId) -> Result<Both, Halt> {
        let found = self.read(&[stays, goes]).await?;
        let of = |id: ContactId| {
            let found = found.iter().find(|(asked, _)| *asked == id);
            found.map(|(_, whole)| whole.clone())
        };
        let stays = of(stays).ok_or_else(person_not_found)?;
        let goes = of(goes).ok_or_else(person_not_found)?;
        if stays.person.contact_id == goes.person.contact_id {
            return Err(same_person().into());
        }
        self.beside(stays, goes).await
    }

    /// What is known about two different people, for the preview and for the merge.
    async fn beside(&self, stays: Whole, goes: Whole) -> Result<Both, Halt> {
        let ids = [&stays, &goes].map(|whole| ContactId(whole.person.contact_id));
        let facts = [
            self.everything_about(ids[0]).await?,
            self.everything_about(ids[1]).await?,
        ];
        Ok(Both {
            stays,
            goes,
            facts,
            has_earlier_one: self.has_merge_to_undo(ids).await?,
        })
    }

    /// Every value the one who stays takes over from the one who goes. The rows of both are held, so nobody changes what
    /// was decided about them.
    pub(crate) async fn taken(
        &self,
        stays: &Whole,
        goes: &Whole,
        choice: &Choice,
    ) -> Result<BTreeSet<Take>, Halt> {
        let both = self.beside(stays.clone(), goes.clone()).await?;
        if let Choice::AsShown(may_write) = choice
            && may_write.addresses != both.addresses()
        {
            return Err(Halt::Overtaken);
        }
        let lines = both.lines(choice).into_iter();
        let taken = lines.filter(|line| line.takes).map(|line| line.what);
        Ok(taken.collect())
    }

    /// What of the other one somebody chose, by name: `address`, `note`, or a field of the people of this project.
    pub(crate) async fn chosen(&self, names: &[String]) -> Result<BTreeSet<Take>, Halt> {
        if names.len() > MOST_TAKEN {
            let path = "takes".to_owned();
            let message = format!("may hold at most {MOST_TAKEN}");
            return Err(check_choice(vec![FieldProblem { path, message }]).into());
        }
        let declared = self.declared_fields().await?;
        let (mut chosen, mut errors) = (BTreeSet::new(), Vec::new());
        for (index, name) in names.iter().enumerate() {
            let field = declared.iter().find(|field| field.name.as_str() == name);
            let take = match (name.as_str(), field) {
                (ADDRESS, _) => Take::Address,
                (NOTE, _) => Take::Note,
                (_, Some(field)) => Take::Field(field.name.clone()),
                (_, None) => {
                    errors.push(FieldProblem {
                        path: format!("takes.{index}"),
                        message: "must be a line of the preview".to_owned(),
                    });
                    continue;
                }
            };
            chosen.insert(take);
        }
        if errors.is_empty() {
            Ok(chosen)
        } else {
            Err(check_choice(errors).into())
        }
    }
}

/// How the address and the note are called beside the fields.
pub(crate) const ADDRESS: &str = "address";
pub(crate) const NOTE: &str = "note";

impl Take {
    pub(crate) fn name(&self) -> &str {
        match self {
            Self::Address => ADDRESS,
            Self::Note => NOTE,
            Self::Field(name) => name.as_str(),
        }
    }
}

fn check_choice(errors: Vec<FieldProblem>) -> Problem {
    Problem::invalid("Check what the person who stays takes over.", errors)
}

/// The address somebody has, and when it was seen last.
fn address_of(whole: &Whole) -> Option<Has> {
    let value = whole.person.address.clone()?;
    let places = whole.places();
    let gave = places.iter().filter(|place| place.gave_address);
    Some(Has {
        value,
        seen_at: gave.map(|place| place.read_at).max(),
    })
}

/// When somebody took a value of this field away the last time.
fn emptied_at(known: &AllFacts, name: &str) -> Option<OffsetDateTime> {
    let rows = known.earlier.iter().filter(|row| row.name == name);
    rows.filter_map(|row| row.cleared_at).max()
}

fn note_of(whole: &Whole) -> Option<Has> {
    let value = whole.person.note.clone()?;
    Some(Has {
        value,
        seen_at: None,
    })
}

fn value_of(fact: &fact::Model) -> Option<Has> {
    Some(Has {
        value: fields::text_of(&fact.value()?),
        seen_at: Some(fact.observed_at),
    })
}

/// Which of the two stands, and why. Without a day the one who stays keeps what they have.
fn choose(stays: Option<&Has>, goes: Option<&Has>) -> (bool, Why) {
    match (stays, goes) {
        (Some(own), Some(other)) if own.value == other.value => (false, Why::Same),
        (Some(own), Some(other)) => match own.seen_at.zip(other.seen_at) {
            Some((own, other)) => (other > own, Why::Newer),
            None => (false, Why::Own),
        },
        (own, _) => (own.is_none(), Why::OnlyOne),
    }
}

impl Both {
    fn addresses(&self) -> [Option<String>; 2] {
        [&self.stays, &self.goes].map(|whole| whole.person.address.clone())
    }

    /// The choice nobody made: what the preview shows is what happens.
    pub(crate) fn as_shown(&self, may: [bool; 2]) -> Choice {
        Choice::AsShown(MayWrite {
            addresses: self.addresses(),
            may,
        })
    }

    /// What an undo would not bring back.
    pub(crate) fn not_undone(&self) -> Vec<&'static str> {
        let earlier = self.has_earlier_one.then_some(EARLIER_ONE);
        NOT_UNDONE.into_iter().chain(earlier).collect()
    }

    /// Every line in which at least one of them has something, and whose value stands. The preview shows these, and the
    /// merge does exactly what they say.
    pub(crate) fn lines(&self, choice: &Choice) -> Vec<Line> {
        let mut lines = match choice {
            Choice::AsShown(may_write) => self.proposed(may_write.may),
            Choice::These(_) => self.proposed([true; 2]),
        };
        if let Choice::These(taken) = choice {
            for line in &mut lines {
                let is_only_theirs = line.stays.is_none() && line.why != Why::Emptied;
                let is_taken = is_only_theirs || taken.contains(&line.what);
                let takes = line.goes.is_some() && is_taken;
                if takes != line.takes && line.why != Why::Same {
                    line.why = Why::Chosen;
                }
                line.takes = takes;
            }
        }
        lines
    }

    /// Whose value would stand in each line without a choice. Of the two addresses it is said which may be written to.
    fn proposed(&self, may_write: [bool; 2]) -> Vec<Line> {
        let line = |what: Take, label: &str, stays: Option<Has>, goes: Option<Has>| {
            let (takes, why) = choose(stays.as_ref(), goes.as_ref());
            let has_any = stays.is_some() || goes.is_some();
            has_any.then(|| Line {
                what,
                label: label.to_owned(),
                stays,
                goes,
                takes,
                why,
            })
        };
        let mut lines = Vec::new();
        let addresses = [&self.stays, &self.goes].map(address_of);
        let [stays, goes] = addresses;
        let has_two = stays.is_some() && goes.is_some();
        let mut address = line(Take::Address, "address", stays, goes);
        if let Some(address) = address.as_mut()
            && has_two
            && address.why != Why::Same
            && may_write[0] != may_write[1]
        {
            address.takes = may_write[1];
            address.why = Why::MayBeWrittenTo;
        }
        lines.extend(address);
        let [own, others] = &self.facts;
        for (field, fact) in &own.fields {
            let other = others
                .fields
                .iter()
                .find(|(other, _)| other.name == field.name);
            let other = other.and_then(|(_, fact)| fact.as_ref());
            let what = Take::Field(field.name.clone());
            let (stays, goes) = (fact.as_ref().and_then(value_of), other.and_then(value_of));
            let is_older = |emptied| goes.as_ref().is_some_and(|goes| goes.seen_at <= emptied);
            let emptied = stays.is_none() && is_older(emptied_at(own, field.name.as_str()));
            let mut line = line(what, &field.label, stays, goes);
            if let Some(line) = line.as_mut().filter(|_| emptied) {
                (line.takes, line.why) = (false, Why::Emptied);
            }
            lines.extend(line);
        }
        let [stays, goes] = [&self.stays, &self.goes].map(note_of);
        lines.extend(line(Take::Note, "note", stays, goes));
        lines
    }
}

#[cfg(test)]
mod tests {
    use time::Duration;
    use time::macros::datetime;

    use super::*;

    const EARLY: OffsetDateTime = datetime!(2026-03-02 09:00 UTC);

    fn has(value: &str, day: Option<i64>) -> Has {
        Has {
            value: value.to_owned(),
            seen_at: day.map(|day| EARLY + Duration::days(day)),
        }
    }

    #[test]
    fn the_newer_one_stands_or_the_only_one() {
        for (stays, goes, takes, why) in [
            (
                Some(has("Ada", Some(0))),
                Some(has("Augusta", Some(1))),
                true,
                Why::Newer,
            ),
            (
                Some(has("Ada", Some(1))),
                Some(has("Augusta", Some(0))),
                false,
                Why::Newer,
            ),
            (
                Some(has("Ada", Some(0))),
                Some(has("Augusta", Some(0))),
                false,
                Why::Newer,
            ),
            (
                Some(has("Ada", Some(0))),
                Some(has("Ada", Some(1))),
                false,
                Why::Same,
            ),
            (
                Some(has("Ada", None)),
                Some(has("Augusta", Some(1))),
                false,
                Why::Own,
            ),
            (Some(has("Ada", Some(0))), None, false, Why::OnlyOne),
            (None, Some(has("Ada", Some(0))), true, Why::OnlyOne),
        ] {
            let chosen = choose(stays.as_ref(), goes.as_ref());
            assert_eq!(chosen, (takes, why), "{stays:?} {goes:?}");
        }
    }
}

// SPDX-License-Identifier: Apache-2.0
//! What is known about a company: where it is, how big it is, what it uses, and what other parts note.

use std::collections::BTreeSet;

use ever_pinler_audience_rule::compared;
use ever_pinler_core::actor::Actor;
use ever_pinler_core::name::DeclName;
use ever_pinler_core::problem::{FieldProblem, Problem};
use ever_pinler_db::DbErr;
use ever_pinler_people_api::{
    CompanyId, ContactId, FACTS_OF_ONE, Fact, FactId, FactValue, FieldKind, InText, MAX_FACTS,
    NewFact, PersonField, PutCompanyFacts, ReadCompany, check_company_facts,
    too_many_company_facts,
};
use sea_orm::entity::prelude::*;
use sha2::{Digest as _, Sha256};

use crate::facts::{Notebook, is_of_the_people};
use crate::people::{AllFacts, Halt, People, typed_by};
use crate::tables::company;
use crate::tables::fact;
use crate::tables::kinds::Subject;

pub(crate) const COUNTRY: DeclName = DeclName::from_static("people.company-country");
pub(crate) const SIZE: DeclName = DeclName::from_static("people.company-size");
/// Something the company uses, such as a database. A company has many, each told apart by its name.
pub(crate) const TECHNOLOGY: DeclName = DeclName::from_static("people.company-technology");

/// Something somebody types about a company: where it stands in what they sent, the field, and its new text. Without a text
/// the field is cleared.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Typed {
    pub(crate) path: String,
    pub(crate) name: DeclName,
    pub(crate) text: Option<String>,
}

const ONLY_ONE: &str = "must be left out, because a company has one of these at a time";
const NO_SIZE: &str = "must be a number of people, such as 40, 11-50 or 1000+";

/// The fields this module itself knows about every company.
pub(crate) fn declared() -> Vec<PersonField> {
    let field = |name: DeclName, label: &str, phrase: &str| PersonField {
        name,
        label: label.to_owned(),
        phrase: Some(phrase.to_owned()),
        kind: FieldKind::Text,
        has_about: false,
        in_text: InText::Ask,
    };
    vec![
        field(
            COUNTRY,
            "country of the company",
            "whose company is in {value}",
        ),
        field(
            SIZE,
            "size of the company",
            "whose company has {value} people",
        ),
        field(
            TECHNOLOGY,
            "technology of the company",
            "whose company uses {value}",
        ),
    ]
}

/// How many people work somewhere: at least, and at most when somebody knows.
type Size = (i32, Option<i32>);

/// Reads `40`, `11-50` or `1000+`.
fn read_size(text: &str) -> Option<Size> {
    let plain: String = text.chars().filter(|one| !one.is_whitespace()).collect();
    let number = |text: &str| -> Option<i32> {
        let is_plain = text.bytes().all(|one| one.is_ascii_digit());
        text.parse().ok().filter(|number| is_plain && *number >= 1)
    };
    if let Some(from) = plain.strip_suffix('+') {
        return Some((number(from)?, None));
    }
    let (from, to) = plain.split_once(['-', '–']).unwrap_or((&plain, &plain));
    let (from, to) = (number(from)?, number(to)?);
    (from <= to).then_some((from, Some(to)))
}

/// A size as it is kept.
fn size_text((from, to): Size) -> String {
    match to {
        None => format!("{from}+"),
        Some(to) if to == from => from.to_string(),
        Some(to) => format!("{from}-{to}"),
    }
}

/// What tells two things a company uses apart: their name, however it is written.
pub(crate) fn mark_of(technology: &str) -> Uuid {
    let hash = Sha256::digest(compared(technology).as_bytes());
    let mut bytes = [0; 16];
    bytes.copy_from_slice(&hash[..16]);
    uuid::Builder::from_custom_bytes(bytes).into_uuid()
}

/// The same refusal with the places named as whoever typed the facts knows them.
fn at_their_places(mut problem: Problem, facts: &[Typed]) -> Problem {
    for error in &mut problem.errors {
        let rest = error.path.strip_prefix("facts.").unwrap_or_default();
        let index = rest.split('.').next().unwrap_or_default();
        let index: Option<usize> = index.parse().ok();
        if let Some(fact) = index.and_then(|index| facts.get(index)) {
            error.path.clone_from(&fact.path);
        }
    }
    problem
}

impl People<'_> {
    /// Writes facts about one company, all or none, and answers the id of what stands there now for each.
    pub(crate) async fn put_company_facts(
        &self,
        put: &PutCompanyFacts,
        facts: Vec<NewFact>,
    ) -> Result<Vec<FactId>, Halt> {
        let mut facts = self.as_known(put.company, &put.actor, facts)?;
        let mut row = self.hold_company(put.company).await?;
        let mut notebook = self.notebook(Subject::Company, row.id).await?;
        let before = notebook.how_many();
        for fact in &mut facts {
            // Another way to write its name makes it no other thing.
            if fact.name == TECHNOLOGY
                && let Some(value) = notebook.value(&fact.name, fact.about)
            {
                fact.value = value;
            }
            if notebook.put(fact, &put.actor) {
                copy(&mut row, &fact.name, Some(&fact.value));
            }
        }
        let after = notebook.how_many();
        if after > before && after > FACTS_OF_ONE {
            return Err(too_many_company_facts().into());
        }
        notebook.write().await?;
        row.updated_at = self.now();
        self.write_company(row).await?;
        let ids = facts.iter().map(|fact| {
            let id = notebook.last_id(&fact.name, fact.about);
            id.ok_or(Halt::Overtaken)
        });
        ids.collect()
    }

    /// Writes what somebody types about a company whose row this holds, and takes off what it no longer uses. It says whether
    /// anything changed.
    pub(super) async fn say_about(
        &self,
        row: &mut company::Model,
        typed: Vec<Typed>,
        takes_off: &[String],
        actor: &Actor,
    ) -> Result<bool, Halt> {
        if typed.is_empty() && takes_off.is_empty() {
            return Ok(false);
        }
        if typed.len() + takes_off.len() > MAX_FACTS {
            let path = "facts".to_owned();
            let message = format!("may hold at most {MAX_FACTS}");
            return Err(check_company_facts(vec![FieldProblem { path, message }]).into());
        }
        let (said, cleared): (Vec<Typed>, Vec<Typed>) =
            typed.into_iter().partition(|one| one.text.is_some());
        let now = self.now();
        let facts = said.iter().map(|one| NewFact {
            name: one.name.clone(),
            value: FactValue::Text(one.text.clone().unwrap_or_default()),
            about: None,
            source: typed_by(actor, now),
            observed_at: now,
            ends_at: None,
        });
        let put = PutCompanyFacts {
            project: self.project,
            company: CompanyId(row.id),
            facts: facts.collect(),
            actor: actor.clone(),
        };
        // First what holds for the facts of every part: a text can be too long, or hold an address that is not kept.
        let facts = put
            .check(&declared())
            .map_err(|error| DbErr::Custom(error.to_string()))?;
        let facts = facts.map_err(|problem| at_their_places(problem, &said))?;
        let facts = self.as_known(CompanyId(row.id), actor, facts);
        let facts = facts.map_err(|problem| at_their_places(problem, &said))?;

        let mut notebook = self.notebook(Subject::Company, row.id).await?;
        let before = notebook.how_many();
        let mut is_other = false;
        for technology in takes_off {
            is_other |= notebook.clear(&TECHNOLOGY, Some(mark_of(technology)));
        }
        for one in cleared {
            is_other |= say(&mut notebook, row, &one.name, None, actor);
        }
        for fact in &facts {
            is_other |= say(&mut notebook, row, &fact.name, Some(fact), actor);
        }
        let after = notebook.how_many();
        if after > before && after > FACTS_OF_ONE {
            return Err(too_many_company_facts().into());
        }
        notebook.write().await?;
        Ok(is_other)
    }

    /// Everything known about one company. Each thing it uses is a line of its own.
    pub(crate) async fn everything_about_company(&self, id: Uuid) -> Result<AllFacts, DbErr> {
        let ids = BTreeSet::from([id]);
        let facts = self.known_facts(Subject::Company, &ids, None).await?;
        let (own, others): (Vec<_>, Vec<_>) = facts
            .into_iter()
            .partition(|row| is_of_the_people(&row.name));
        let mut fields = Vec::new();
        for field in declared() {
            let theirs = own.iter().filter(|row| row.name == field.name.as_str());
            let mut theirs: Vec<fact::Model> = theirs.cloned().collect();
            theirs.sort_by(|one, other| one.form.cmp(&other.form));
            if theirs.is_empty() {
                fields.push((field, None));
                continue;
            }
            let lines = theirs.into_iter();
            fields.extend(lines.map(|row| (field.clone(), Some(row))));
        }
        Ok(AllFacts {
            fields,
            others,
            earlier: self.earlier_facts(Subject::Company, id).await?,
        })
    }

    /// The facts as they are kept, or the refusal: what this module itself knows about a company has its own rules.
    fn as_known(
        &self,
        company: CompanyId,
        actor: &Actor,
        mut facts: Vec<NewFact>,
    ) -> Result<Vec<NewFact>, Problem> {
        let mut errors = Vec::new();
        for (index, fact) in facts.iter_mut().enumerate() {
            if !is_of_the_people(fact.name.as_str()) {
                continue;
            }
            let mut wrong = |member: &str, message: String| {
                let path = format!("facts.{index}.{member}");
                errors.push(FieldProblem { path, message });
            };
            let FactValue::Text(text) = &fact.value else {
                continue;
            };
            let text = text.trim().to_owned();
            if fact.name == TECHNOLOGY {
                fact.about = Some(mark_of(&text));
                if text.is_empty() {
                    wrong("value", "must not be empty".to_owned());
                }
                fact.value = FactValue::Text(text);
                continue;
            }
            if fact.ends_at.is_some() {
                wrong("ends_at", ONLY_ONE.to_owned());
            }
            if fact.name == SIZE {
                match read_size(&text) {
                    Some(size) => fact.value = FactValue::Text(size_text(size)),
                    None => wrong("value", NO_SIZE.to_owned()),
                }
                continue;
            }
            // A country is written like the one of a person.
            let name = DeclName::from_static("people.country");
            let somebody = ContactId(company.uuid());
            match self.as_detail(somebody, actor, &name, FactValue::Text(text)) {
                Ok(value) => fact.value = value,
                Err(why) => why.into_iter().for_each(|why| wrong("value", why)),
            }
        }
        if errors.is_empty() {
            Ok(facts)
        } else {
            Err(check_company_facts(errors))
        }
    }

    /// The companies that were asked for, in their order, with what still counts about each of them.
    pub(crate) async fn read_with_facts(
        &self,
        asked: &[CompanyId],
        names: &[DeclName],
    ) -> Result<Vec<ReadCompany>, DbErr> {
        let ids: BTreeSet<Uuid> = asked.iter().map(|id| id.uuid()).collect();
        let companies = self.read_companies(&ids).await?;
        let facts = if names.is_empty() {
            Vec::new()
        } else {
            self.known_facts(Subject::Company, &ids, Some(names))
                .await?
        };
        let found = asked.iter().filter_map(|asked| {
            let company = companies.get(&asked.uuid())?.company();
            let theirs = facts.iter().filter(|row| row.subject_id == asked.uuid());
            let facts: Vec<Fact> = theirs.filter_map(told).collect();
            Some(ReadCompany {
                asked: *asked,
                company,
                facts,
            })
        });
        Ok(found.collect())
    }
}

/// A fact as other parts read it. What tells two technologies apart stays here, because no part gives it with a fact.
fn told(row: &fact::Model) -> Option<Fact> {
    let mut fact = row.fact()?;
    if fact.fact.name == TECHNOLOGY {
        fact.fact.about = None;
    }
    Some(fact)
}

/// Writes what somebody says now over what stands there, or takes it away, and says whether that changed something.
fn say(
    notebook: &mut Notebook<'_>,
    row: &mut company::Model,
    name: &DeclName,
    fact: Option<&NewFact>,
    by: &Actor,
) -> bool {
    let is_other = match fact {
        None => notebook.clear(name, None),
        // What it is called stays as it was written first. One it stopped to use it uses again.
        Some(fact) if *name == TECHNOLOGY && notebook.counts(name, fact.about) => false,
        Some(fact) => notebook.say(fact, by),
    };
    if is_other {
        copy(row, name, fact.map(|fact| &fact.value));
    }
    is_other
}

/// Writes the copy of a fact into the row, where a list and a rule read it.
fn copy(row: &mut company::Model, name: &DeclName, value: Option<&FactValue>) {
    let text = match value {
        None => None,
        Some(FactValue::Text(text)) => Some(text),
        Some(_) => return,
    };
    if *name == COUNTRY {
        row.country = text.cloned();
    } else if *name == SIZE {
        let size = text.and_then(|text| read_size(text));
        (row.size_from, row.size_to) = size.map_or((None, None), |(from, to)| (Some(from), to));
    }
}

/// How many people work at a company, as somebody reads it.
pub(crate) fn size_of(row: &company::Model) -> Option<String> {
    row.size_from.map(|from| size_text((from, row.size_to)))
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::declaration::Declaration as _;

    use super::*;

    #[test]
    fn a_size_is_a_number_or_two() {
        for (text, kept) in [
            ("40", "40"),
            (" 11 - 50 ", "11-50"),
            ("11–50", "11-50"),
            ("7-7", "7"),
            ("1000+", "1000+"),
        ] {
            let size = read_size(text).map(size_text);
            assert_eq!(size.as_deref(), Some(kept), "{text}");
        }
        for text in ["", "0", "-5", "50-11", "many", "1,000", "+", "99999999999"] {
            assert_eq!(read_size(text), None, "{text}");
        }
    }

    #[test]
    fn a_technology_is_the_same_however_it_is_written() {
        assert_eq!(mark_of("PostgreSQL"), mark_of(" postgresql "));
        assert_ne!(mark_of("PostgreSQL"), mark_of("MySQL"));
    }

    #[test]
    fn every_field_can_be_declared() {
        for field in declared() {
            assert_eq!(field.problems(), Vec::<String>::new(), "{}", field.name);
        }
    }
}

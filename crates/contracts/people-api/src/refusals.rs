// SPDX-License-Identifier: Apache-2.0
//! The refusals of this contract, each with its one sentence.

use ever_pinler_core::contract::CallError;
use ever_pinler_core::id::ContactId;
use ever_pinler_core::problem::{FieldProblem, Problem};

use crate::audience::MAX_IN_SNAPSHOT;
use crate::contacts::MAX_TAGS;
use crate::facts::FACTS_OF_ONE;
use crate::profile::MAX_CUSTOM;

/// No such person in this project. Nobody learns whether another project or workspace knows them.
#[must_use]
pub fn person_not_found() -> Problem {
    Problem::not_found("Person was not found.")
}

/// Members of the input break their rules, each with a sentence of its own.
#[must_use]
pub fn check_details(errors: Vec<FieldProblem>) -> Problem {
    Problem::invalid("Check the details of this person.", errors)
}

/// Facts break their rules, each with a sentence of its own.
#[must_use]
pub fn check_facts(errors: Vec<FieldProblem>) -> Problem {
    Problem::invalid("Check the facts of this person.", errors)
}

/// The refusal for facts that would give somebody more than [`FACTS_OF_ONE`]. Then none is written.
#[must_use]
pub fn too_many_facts() -> Problem {
    let message = format!("would give this person more than {FACTS_OF_ONE} facts");
    let path = "facts".to_owned();
    check_facts(vec![FieldProblem { path, message }])
}

/// No such company in this project.
#[must_use]
pub fn company_not_found() -> Problem {
    Problem::not_found("Company was not found.")
}

/// Members of a company break their rules, each with a sentence of its own.
#[must_use]
pub fn check_company(errors: Vec<FieldProblem>) -> Problem {
    Problem::invalid("Check the details of this company.", errors)
}

/// Facts about a company break their rules, each with a sentence of its own.
#[must_use]
pub fn check_company_facts(errors: Vec<FieldProblem>) -> Problem {
    Problem::invalid("Check the facts of this company.", errors)
}

/// The refusal for facts that would give a company more than [`FACTS_OF_ONE`]. Then none is written.
#[must_use]
pub fn too_many_company_facts() -> Problem {
    let message = format!("would give this company more than {FACTS_OF_ONE} facts");
    let path = "facts".to_owned();
    check_company_facts(vec![FieldProblem { path, message }])
}

/// A rule breaks a limit, or asks something that does not exist, each with a sentence at its place.
#[must_use]
pub fn check_rule(errors: Vec<FieldProblem>) -> Problem {
    Problem::invalid("Check the rule.", errors)
}

/// A rule asks a field of a part that is off. The field is named as a person reads it.
#[must_use]
pub fn field_not_available(field: &str) -> Problem {
    Problem::conflict(
        "field_not_available",
        format!("This rule asks about {field}, which belongs to a part that is off here."),
    )
}

/// Somebody wants to count, list or fix the people of a rule with a field that can only be asked about people one has in
/// hand. The field is named as a person reads it.
#[must_use]
pub fn field_not_countable(field: &str) -> Problem {
    Problem::conflict(
        "field_not_countable",
        format!(
            "This rule asks about {field}, which can be looked up for one person but not for everybody."
        ),
    )
}

/// A module did not say in time whom one of its own fields holds for. Whoever asked the rule is asked again later: this is
/// never read as "no".
#[must_use]
pub fn field_not_answered(field: &str) -> CallError {
    let sentence = format!("The field {field} could not be asked just now. Try again in a minute.");
    let log = format!("no answer about the field {field}");
    CallError::retry("field_not_answered", log).person(sentence)
}

/// More people than a snapshot holds.
#[must_use]
pub fn too_many_people(count: u32) -> Problem {
    let count = with_commas(count);
    let most = with_commas(MAX_IN_SNAPSHOT);
    let sentence = format!("These are {count} people. One snapshot holds at most {most}.");
    Problem::conflict("too_many_people", sentence)
}

/// No such segment in this project.
#[must_use]
pub fn segment_not_found() -> Problem {
    Problem::not_found("Segment was not found.")
}

/// No such snapshot in this project, or one that is not complete yet.
#[must_use]
pub fn snapshot_not_found() -> Problem {
    Problem::not_found("Snapshot was not found.")
}

/// A number as a person reads it, such as 120,431.
fn with_commas(number: u32) -> String {
    let digits = number.to_string();
    let mut text = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

/// Somebody else than an owner asks for the people of all projects.
#[must_use]
pub fn only_an_owner_sees() -> Problem {
    Problem::forbidden(
        "forbidden",
        "Only an owner sees the people of all projects.",
    )
}

/// The address was erased, and the source is no sign-up.
#[must_use]
pub fn address_erased() -> Problem {
    Problem::conflict(
        "erased",
        "This person asked to be erased. They come back only by signing up themselves.",
    )
}

/// The address was read at a host of source code.
#[must_use]
pub fn address_not_kept() -> Problem {
    Problem::conflict(
        "address_not_kept",
        "Addresses from this place are not kept. Ask the person, or let them sign up.",
    )
}

/// Another person of this project has the address. The one who asks can go to them, so the answer names them.
#[must_use]
pub fn address_taken(name: Option<&str>, contact: ContactId) -> Problem {
    let who = name.unwrap_or("Another person");
    let sentence = format!("{who} has this address here. Merge the two instead.");
    Problem::conflict("address_taken", sentence).with("contact", contact.to_string())
}

/// Somebody is merged with themselves.
#[must_use]
pub fn same_person() -> Problem {
    Problem::conflict("same_person", "This is already one person.")
}

/// No source of the address allows a letter.
#[must_use]
pub fn source_forbids() -> Problem {
    Problem::conflict(
        "source_forbids",
        "The place this address comes from does not allow mail to it.",
    )
}

/// No source of the address is known.
#[must_use]
pub fn no_source() -> Problem {
    Problem::conflict(
        "no_source",
        "Nobody noted where this address comes from. Add the source first.",
    )
}

/// The refusal for tags that would leave somebody with more than [`MAX_TAGS`]. Then nobody gets them.
#[must_use]
pub fn too_many_tags() -> Problem {
    one_detail(
        "add",
        format!("would give somebody more than {MAX_TAGS} tags"),
    )
}

/// The refusal for a merge that would give somebody more than [`MAX_ALSO`](crate::MAX_ALSO) other ids.
#[must_use]
pub fn too_many_ids() -> Problem {
    one_detail("goes", "was merged with too many others already".to_owned())
}

/// The refusal for details with names that would give a project more than [`MAX_CUSTOM`] fields of its own.
#[must_use]
pub fn too_many_fields() -> Problem {
    let message = format!("would give the project more than {MAX_CUSTOM} fields");
    one_detail("profile.custom", message)
}

fn one_detail(path: &str, message: String) -> Problem {
    let path = path.to_owned();
    check_details(vec![FieldProblem { path, message }])
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;

    #[test]
    fn every_refusal_has_its_status_and_its_code() {
        let all = [
            person_not_found(),
            check_details(Vec::new()),
            address_erased(),
            address_not_kept(),
            address_taken(None, ContactId(Uuid::nil())),
            same_person(),
            source_forbids(),
            no_source(),
            too_many_facts(),
            company_not_found(),
            check_company(Vec::new()),
            too_many_company_facts(),
            only_an_owner_sees(),
            check_rule(Vec::new()),
            field_not_available("Last mail"),
            field_not_countable("Last mail"),
            too_many_people(120_431),
            segment_not_found(),
            snapshot_not_found(),
        ];
        let read: Vec<(u16, &str)> = all.iter().map(|one| (one.status, &*one.code)).collect();
        let expected = [
            (404, "not_found"),
            (400, "validation_failed"),
            (409, "erased"),
            (409, "address_not_kept"),
            (409, "address_taken"),
            (409, "same_person"),
            (409, "source_forbids"),
            (409, "no_source"),
            (400, "validation_failed"),
            (404, "not_found"),
            (400, "validation_failed"),
            (400, "validation_failed"),
            (403, "forbidden"),
            (400, "validation_failed"),
            (409, "field_not_available"),
            (409, "field_not_countable"),
            (409, "too_many_people"),
            (404, "not_found"),
            (404, "not_found"),
        ];
        assert_eq!(read, expected);
        let sentence = "Ines Marti has this address here. Merge the two instead.";
        let taken = address_taken(Some("Ines Marti"), ContactId(Uuid::nil()));
        assert_eq!(taken.message, sentence);
        let sentence = "These are 120,431 people. One snapshot holds at most 100,000.";
        assert_eq!(too_many_people(120_431).message, sentence);
    }

    #[test]
    fn a_number_has_a_comma_after_every_three_digits() {
        for (number, text) in [
            (0, "0"),
            (999, "999"),
            (1_000, "1,000"),
            (100_000, "100,000"),
            (4_294_967_295, "4,294,967,295"),
        ] {
            assert_eq!(with_commas(number), text);
        }
    }
}

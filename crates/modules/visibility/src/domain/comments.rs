// SPDX-License-Identifier: Apache-2.0
//! What a comment may hold, and who hears of it.

use std::collections::BTreeSet;

use ever_pinler_core::problem::Problem;
use time::Date;
use time::format_description::well_known::Iso8601;
use uuid::Uuid;

/// The longest comment, in characters.
const LONGEST: usize = 10_000;
/// The most people one comment asks for.
const MOST_PEOPLE: usize = 20;
const BAD_BODY: &str = "Write a comment of 1 to 10,000 characters.";
const BAD_DAY: &str = "Give the due day as YYYY-MM-DD.";
const BAD_PEOPLE: &str = "A comment asks for at most 20 people.";
const NO_MEMBER: &str = "Only somebody who works in this workspace can be asked.";

/// The text of a comment without the spaces around it.
pub(crate) fn body(given: &str) -> Result<String, Problem> {
    let body = given.trim();
    if body.is_empty() || body.chars().count() > LONGEST {
        return Err(Problem::new(422, "invalid_comment", BAD_BODY));
    }
    Ok(body.to_owned())
}

/// The day a comment is due, if one is given.
pub(crate) fn due(given: Option<&str>) -> Result<Option<Date>, Problem> {
    let given = given.map(str::trim).filter(|day| !day.is_empty());
    given
        .map(|day| Date::parse(day, &Iso8601::DATE))
        .transpose()
        .map_err(|_| Problem::new(422, "invalid_day", BAD_DAY))
}

/// Who hears of a comment: everybody it asks for once, and never the one who wrote it. Refused when one of them does not
/// work in the workspace.
pub(crate) fn asked(
    named: &[Uuid],
    assignee: Option<Uuid>,
    writer: Uuid,
    members: &BTreeSet<Uuid>,
) -> Result<BTreeSet<Uuid>, Problem> {
    let mut people: BTreeSet<Uuid> = named.iter().copied().chain(assignee).collect();
    if people.len() > MOST_PEOPLE {
        return Err(Problem::new(422, "too_many_people", BAD_PEOPLE));
    }
    if !people.is_subset(members) {
        return Err(Problem::new(422, "unknown_member", NO_MEMBER));
    }
    people.remove(&writer);
    Ok(people)
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;

    #[test]
    fn a_comment_has_words_and_a_due_day_reads_as_one() {
        assert_eq!(body("  Look at this \n"), Ok("Look at this".to_owned()));
        for bad in ["  ", &"x".repeat(LONGEST + 1)] {
            assert_eq!(
                body(bad).map_err(|bad| bad.code),
                Err("invalid_comment".into())
            );
        }
        assert_eq!(due(Some(" 2026-12-24 ")), Ok(Some(date!(2026 - 12 - 24))));
        assert_eq!((due(None), due(Some(" "))), (Ok(None), Ok(None)));
        let bad = due(Some("tomorrow")).map_err(|bad| bad.code);
        assert_eq!(bad, Err("invalid_day".into()));
    }

    #[test]
    fn everybody_who_is_asked_hears_once_and_the_writer_never() {
        let [writer, one, other, stranger] = [1, 2, 3, 4].map(Uuid::from_u128);
        let members = BTreeSet::from([writer, one, other]);
        let heard = asked(&[one, writer, one], Some(other), writer, &members);
        assert_eq!(heard, Ok(BTreeSet::from([one, other])));
        let refused = asked(&[stranger], None, writer, &members);
        assert_eq!(
            refused.map_err(|bad| bad.code),
            Err("unknown_member".into())
        );
        let many: Vec<Uuid> = (10..31).map(Uuid::from_u128).collect();
        let refused = asked(&many, None, writer, &members);
        assert_eq!(
            refused.map_err(|bad| bad.code),
            Err("too_many_people".into())
        );
    }
}

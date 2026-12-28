// SPDX-License-Identifier: Apache-2.0
//! What the ledger of the port says about the operations of the old API. A module that declares them again is held to it.

use ever_pinler_core::access::{AccessRule, CredentialNeed};
use ever_pinler_core::name::ScopeName;
use serde::Deserialize as _;
use serde_json::Value;

/// One row of the ledger for each operation.
const LEDGER: &str = include_str!("../../../port/operations.csv");

/// One row for each sentence of the old product.
const SENTENCES: &str = include_str!("../../../port/texts.csv");

/// One row for each column of the old database.
const COLUMNS: &str = include_str!("../../../port/columns.csv");

/// Begins the place of an old column that has none, followed by the reason.
const NO_PLACE: &str = "none: ";

/// Everything that is wrong with a list of where the columns of some old tables went. Each column of these tables needs one
/// place, as `table.column`, among the `new` ones, or `none: ` with the reason.
#[must_use]
pub fn misplaced_columns(
    old_tables: &[&str],
    places: &[(&str, &str)],
    new: &[String],
) -> Vec<String> {
    let rows = COLUMNS.lines().skip(1).map(members);
    let of_these = rows.filter(|row| old_tables.contains(&row[0].as_str()));
    let old: Vec<String> = of_these
        .map(|row| format!("{}.{}", row[0], row[1]))
        .collect();
    let mut problems = Vec::new();
    for column in &old {
        if !places.iter().any(|(from, _)| from == column) {
            problems.push(format!("{column} has no place"));
        }
    }
    for (from, to) in places {
        if !old.iter().any(|column| column == from) {
            problems.push(format!("there was no column {from}"));
        }
        let is_there = new.iter().any(|column| column == to);
        let is_explained = to.strip_prefix(NO_PLACE).is_some_and(|why| !why.is_empty());
        if !is_there && !is_explained {
            problems.push(format!("{from} goes to {to}, which is not there"));
        }
    }
    problems
}

/// Stands in a sentence of the ledger where the old code put a value.
const VALUE: &str = "{…}";

/// Whether the old product said this, whatever values it put in.
#[must_use]
pub fn is_old_sentence(text: &str) -> bool {
    let rows = SENTENCES.lines().map(members);
    rows.filter_map(|row| row.into_iter().nth(1))
        .any(|old| says(&old, text))
}

fn says(old: &str, text: &str) -> bool {
    let mut parts = old.split(VALUE);
    let first = parts.next().unwrap_or_default();
    let Some(mut rest) = text.strip_prefix(first) else {
        return false;
    };
    for part in parts {
        let Some(at) = rest.find(part) else {
            return false;
        };
        rest = &rest[at + part.len()..];
    }
    rest.is_empty()
}

/// An operation of the old API.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OldOperation {
    /// Its id.
    pub id: String,
    /// Its method, in capital letters.
    pub method: String,
    /// Its path, with the names of its values in braces.
    pub path: String,
    /// The marks on the route, as the old code wrote them.
    marks: String,
}

/// The operations one part of the port has to bring back, by the number of its spec.
#[must_use]
pub fn old_operations(owner: &str) -> Vec<OldOperation> {
    let rows = LEDGER.lines().map(members);
    let own = rows.filter_map(|row| {
        let [method, path, id, _, marks, _, part, ..] = row.as_slice() else {
            return None;
        };
        (part == owner).then(|| OldOperation {
            id: id.clone(),
            method: method.clone(),
            path: path.clone(),
            marks: marks.clone(),
        })
    });
    own.collect()
}

/// The members of a line. One with a comma stands in quotes, and the ledger has no quotes inside of them.
fn members(line: &str) -> Vec<String> {
    let mut members = vec![String::new()];
    let mut is_quoted = false;
    for letter in line.chars() {
        match letter {
            '"' => is_quoted = !is_quoted,
            ',' if !is_quoted => members.push(String::new()),
            letter => members.last_mut().expect("a member").push(letter),
        }
    }
    members
}

impl OldOperation {
    /// What stands between `before` and the next quote.
    fn after(&self, before: &str) -> Option<&str> {
        let (_, rest) = self.marks.split_once(before)?;
        rest.split('\'').next()
    }

    /// Everything in which a document declares this operation in another way: its id, its marks and the rule for caches.
    fn differences(&self, document: &Value) -> Vec<String> {
        let method = self.method.to_lowercase();
        let declared = &document["paths"][&self.path][method];
        if declared.is_null() {
            return vec!["is not declared".to_owned()];
        }
        let access = AccessRule::deserialize(&declared["x-pinler-policy"]["access"]);
        let access = access.expect("an operation has an access rule");
        let mut found = self.other_marks(&access);
        if declared["operationId"] != self.id.as_str() {
            found.push(format!("is called {}", declared["operationId"]));
        }
        let answers = declared["responses"].as_object().expect("answers");
        let cached = answers.values().map(|answer| {
            let shown = &answer["headers"]["cache-control"]["schema"]["enum"][0];
            shown.as_str()
        });
        let before = self.after("Header('Cache-Control', '");
        for rule in cached.filter(|rule| before.is_some() && *rule != before) {
            found.push(format!("caches as {rule:?} instead of {before:?}"));
        }
        found
    }

    /// The marks an access rule lacks, has too much or has differently. The sentence for the demo is not compared.
    fn other_marks(&self, rule: &AccessRule) -> Vec<String> {
        // The others checked the caller on their own, or nobody did.
        let was_guarded = self.marks.contains("UseGuards(TenantGuard)");
        let is_guarded = rule.credential == CredentialNeed::Required;
        let scope = rule.integration_access.as_ref().map(ScopeName::as_str);
        let account = rule.account_required.as_deref();
        let open_to_viewers = self.marks.contains("OpenToViewers(true)");
        let closed_in_demo = self.marks.contains("DemoUnavailable(");
        let compared = [
            ("the credential", is_guarded == was_guarded),
            ("the scope", scope == self.after("IntegrationAccess('")),
            ("the account", account == self.after("AccountRequired('")),
            ("viewers", rule.open_to_viewers == open_to_viewers),
            (
                "the demo",
                rule.demo_unavailable.is_some() == closed_in_demo,
            ),
        ];
        let wrong = compared.into_iter().filter(|(_, is_same)| !is_same);
        wrong
            .map(|(mark, _)| format!("has another rule for {mark}"))
            .collect()
    }
}

/// Everything in which the API document of a module declares these operations in another way than the old API.
#[must_use]
pub fn differences_to_old(document: &Value, operations: &[OldOperation]) -> Vec<String> {
    let found = operations.iter().flat_map(|old| {
        let differences = old.differences(document).into_iter();
        differences.map(|difference| format!("{}: {difference}", old.id))
    });
    found.collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn one(id: &str) -> OldOperation {
        let mut operations = old_operations("025").into_iter();
        operations.find(|one| one.id == id).expect("in the ledger")
    }

    fn document(path: &str, method: &str, id: &str, access: &AccessRule, cache: &str) -> Value {
        let cache = json!({ "cache-control": { "schema": { "enum": [cache] } } });
        json!({ "paths": { path: { method: {
            "operationId": id,
            "x-pinler-policy": { "access": access },
            "responses": { "200": { "headers": cache } },
        } } } })
    }

    #[test]
    fn a_row_is_read_with_its_marks() {
        assert_eq!(old_operations("025").len(), 37);
        let members = one("listWorkspaceMembers");
        assert_eq!(
            [&members.method, &members.path],
            ["GET", "/v1/workspace/members"]
        );
        let cache = members.after("Header('Cache-Control', '");
        assert_eq!(cache, Some("private, no-store"));
        let same = AccessRule::signed_in().integration(ScopeName::from_static("read"));
        let path = "/v1/workspace/members";
        let same = document(path, "get", &members.id, &same, "private, no-store");
        assert_eq!(differences_to_old(&same, &[members]), Vec::<String>::new());
    }

    #[test]
    fn every_difference_is_found() {
        let members = one("listWorkspaceMembers");
        let wrong = AccessRule::signed_in()
            .account_to("invite")
            .viewers_too()
            .not_in_demo("No.")
            .credential(CredentialNeed::None);
        let path = "/v1/workspace/members";
        let wrong = document(path, "get", "members", &wrong, "no-store");
        let old = [members];
        assert_eq!(differences_to_old(&wrong, &old).len(), 7);
        assert_eq!(
            differences_to_old(&json!({}), &old),
            ["listWorkspaceMembers: is not declared"]
        );
    }

    #[test]
    fn a_sentence_is_known_with_any_value() {
        assert!(is_old_sentence("Project was not found."));
        let full =
            "This workspace already has 50 open invitations. Revoke some before sending more.";
        assert!(is_old_sentence(full));
        assert!(!is_old_sentence("Project was not found"));
        assert!(!is_old_sentence(
            "This workspace already has 50 invitations."
        ));
        assert!(says("{…} UTC", "9:00 UTC") && !says("{…} UTC", "9:00 UTC, noon"));
    }

    #[test]
    fn a_column_without_a_place_is_found() {
        let new = ["identity_rate_windows.key".to_owned()];
        let places = [
            ("auth_rate_limits.id", "none: the key is enough"),
            ("auth_rate_limits.key", "identity_rate_windows.key"),
            ("auth_rate_limits.count", "identity_rate_windows.count"),
            ("auth_rate_limits.sum", "none: "),
        ];
        let found = misplaced_columns(&["auth_rate_limits"], &places, &new);
        let expected = [
            "auth_rate_limits.last_request has no place",
            "auth_rate_limits.count goes to identity_rate_windows.count, which is not there",
            "there was no column auth_rate_limits.sum",
            "auth_rate_limits.sum goes to none: , which is not there",
        ];
        assert_eq!(found, expected);
    }

    #[test]
    fn a_mark_that_is_gone_is_found() {
        let old = [one("inviteToWorkspace"), one("checkProjectOwnership")];
        let bare = AccessRule::signed_in();
        let found: Vec<_> = old.iter().map(|one| one.other_marks(&bare)).collect();
        assert_eq!(found[0], ["has another rule for the account"]);
        assert_eq!(found[1], ["has another rule for the demo"]);
    }
}

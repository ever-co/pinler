// SPDX-License-Identifier: Apache-2.0
//! Whether the statements of a module name the workspace themselves, as every store function does.
//!
//! The row policy is the second guard. It does not bind the role that owns the tables, and where it stands alone
//! Postgres asks it again for every row a statement looks at, which makes a figure over many rows several times slower.

use std::collections::BTreeMap;

use super::{Sent, TestDatabase};
use crate::connection::Db;
use crate::migration::{MigrationSet, TableGuard};

/// Reads the statements sent over some connections. Dropped at the end of a test, it fails the test when one of them
/// asks a table with data of workspaces and does not name the workspace.
#[derive(Debug)]
pub struct NamedWorkspaces {
    sent: Sent,
    tables: Vec<String>,
}

impl TestDatabase {
    /// The connections a module works with, and the reader of what it sends. Keep the reader as long as the test runs.
    pub async fn app_naming_workspaces(&self) -> (Db, NamedWorkspaces) {
        let (app, sent) = self.app_counted().await;
        let tables = self.migrator().sets().iter().flat_map(MigrationSet::tables);
        let tables = tables.filter(|table| table.guard == TableGuard::Workspace);
        let tables = tables.map(|table| table.name.to_string()).collect();
        (app, NamedWorkspaces { sent, tables })
    }
}

impl NamedWorkspaces {
    /// The statements since the last time somebody asked that leave a workspace out, in their order.
    #[must_use]
    pub fn left_out(&self) -> Vec<String> {
        let mut sent = self.sent.take();
        sent.retain(|statement| leaves_out(statement, &self.tables));
        sent
    }
}

impl Drop for NamedWorkspaces {
    fn drop(&mut self) {
        if std::thread::panicking() {
            return;
        }
        let left_out = self.left_out();
        assert!(
            left_out.is_empty(),
            "these statements leave the workspace to the row policy:\n{}",
            left_out.join("\n")
        );
    }
}

const COLUMN: &str = "\"workspace_id\"";

/// Whether a statement asks one of these tables without comparing its workspace. Each time it asks one, that one has to
/// be compared under the name it goes by there. What only adds rows asks nothing.
fn leaves_out(statement: &str, tables: &[String]) -> bool {
    let words: Vec<&str> = statement.split_whitespace().map(bare).collect();
    let mut asked: BTreeMap<&str, usize> = BTreeMap::new();
    for (place, word) in words.iter().enumerate() {
        let name = word.trim_matches('"');
        let is_quoted = name.len() + 2 == word.len();
        let before = place.checked_sub(1).map(|before| words[before]);
        if !is_quoted || matches!(before, Some("INTO" | "AS")) || !tables.iter().any(|t| t == name)
        {
            continue;
        }
        let other = (words.get(place + 1) == Some(&"AS")).then(|| words.get(place + 2));
        let goes_by = other
            .flatten()
            .map_or(name, |other| other.trim_matches('"'));
        *asked.entry(goes_by).or_default() += 1;
    }
    let is_alone = asked.values().sum::<usize>() == 1;
    asked.into_iter().any(|(name, times)| {
        let full = format!("\"{name}\".{COLUMN}");
        let is_it = |word: &str| word == full || (is_alone && word == COLUMN);
        compared(&words, is_it) < times
    })
}

/// How often the conditions of a statement compare a column.
fn compared(words: &[&str], is_it: impl Fn(&str) -> bool) -> usize {
    let conditions = words
        .iter()
        .position(|word| matches!(*word, "ON" | "WHERE"));
    let words = conditions.map_or(&[][..], |start| &words[start..]);
    let places = words.iter().enumerate().filter(|(_, word)| is_it(word));
    places
        .filter(|(place, _)| {
            matches!(words.get(place + 1), Some(&("=" | "IN"))) || words[place - 1] == "="
        })
        .count()
}

/// A word without what stands around it.
fn bare(word: &str) -> &str {
    word.trim_matches(['(', ')', ',', ';'])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of_pins(statement: &str) -> bool {
        leaves_out(statement, &["pins_boards", "pins_notes"].map(str::to_owned))
    }

    #[test]
    fn a_statement_that_names_the_workspace_of_each_table_passes() {
        for statement in [
            r#"SELECT "pins_boards"."id" FROM "pins_boards" WHERE "pins_boards"."workspace_id" = $1"#,
            r#"UPDATE "pins_boards" SET "title" = $1 WHERE "pins_boards"."workspace_id" = $2"#,
            r#"DELETE FROM "pins_boards" WHERE "workspace_id" = $1"#,
            r#"DELETE FROM "pins_boards" WHERE "pins_boards"."workspace_id" IN ($1, $2)"#,
            r#"SELECT 1 FROM "pins_boards" WHERE "pins_boards"."workspace_id" = $1 AND NOT EXISTS (SELECT 1 FROM "pins_boards" AS "older" WHERE "older"."workspace_id" = $2)"#,
            r#"SELECT 1 FROM "pins_notes" INNER JOIN "pins_boards" ON ("pins_notes"."workspace_id" = "pins_boards"."workspace_id") WHERE "pins_notes"."workspace_id" = $1"#,
            r#"INSERT INTO "pins_boards" ("workspace_id", "id") VALUES ($1, $2) ON CONFLICT ("workspace_id", "id") DO NOTHING"#,
            r#"SELECT "host_jobs"."id" FROM "host_jobs""#,
            "SELECT set_config($1, $2, $3)",
        ] {
            assert!(!of_pins(statement), "{statement}");
        }
    }

    #[test]
    fn a_statement_that_leaves_one_of_them_out_is_found() {
        for statement in [
            r#"SELECT "pins_boards"."workspace_id" FROM "pins_boards""#,
            r#"SELECT "pins_boards"."id" FROM "pins_boards" WHERE "pins_boards"."id" = $1"#,
            r#"UPDATE "pins_boards" SET "workspace_id" = $1 WHERE "id" = $2"#,
            r#"SELECT 1 FROM "pins_boards" WHERE "pins_boards"."workspace_id" = $1 AND "id" IN (SELECT "board" FROM "pins_notes")"#,
            r#"SELECT 1 FROM "pins_boards" WHERE "pins_boards"."workspace_id" = $1 AND NOT EXISTS (SELECT 1 FROM "pins_boards" AS "older" WHERE "older"."id" = $2)"#,
            r#"SELECT 1 FROM "pins_boards" WHERE "pins_boards"."workspace_id" = $1 AND "id" IN (SELECT "id" FROM "pins_boards" WHERE "id" = $2)"#,
        ] {
            assert!(of_pins(statement), "{statement}");
        }
    }
}

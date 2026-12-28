// SPDX-License-Identifier: Apache-2.0
//! The refusals of the list of templates, each with its one sentence.

use ever_pinler_core::problem::Problem;
use ever_pinler_module_api::{Card, CardAnswer};
use serde_json::json;

use crate::items::MOST;
use crate::texts::MOST_LANGUAGES;
use crate::versions::MOST_VERSIONS;
use crate::versions::room::Old;

pub(super) fn name_in_use() -> Problem {
    let sentence = "A template with this name is here already. Choose another name.";
    Problem::conflict("name_in_use", sentence)
}

/// There is no room for all that should come to the `live` templates of a project.
pub(super) fn limit_reached(live: u64) -> Problem {
    let sentence = if live < MOST {
        format!("This project has {live} of at most {MOST} templates. Archive some first.")
    } else {
        format!("This project has {live} templates. Archive some first.")
    };
    Problem::conflict("limit_reached", sentence)
}

pub(super) fn has_history() -> Problem {
    let sentence = "This text was approved or sent, so its history stays. Archive it instead.";
    Problem::conflict("has_history", sentence)
}

/// Somebody worked on a template whose making should be taken back.
pub(super) fn changed_since() -> Problem {
    let sentence = "Somebody changed this template since it was made, so it stays. Delete it in the list if nobody needs it.";
    Problem::conflict("changed_since", sentence)
}

/// Nobody waits for a yes to these versions any more, so there is no question to take back.
pub(super) fn not_waiting() -> Problem {
    let sentence = "None of these versions waits for approval any more.";
    Problem::conflict("not_waiting", sentence)
}

pub(super) fn no_text() -> Problem {
    Problem::not_found("This template has no text in this language.")
}

pub(super) fn no_version() -> Problem {
    Problem::not_found("This template has no such version.")
}

pub(super) fn not_approved() -> Problem {
    Problem::conflict("not_approved", "This version is not approved.")
}

/// Somebody kept a half-written text as a version, so that it is not lost.
pub(super) fn version_incomplete() -> Problem {
    let sentence = "This version has gaps. Finish the text and save it as a version first.";
    Problem::conflict("version_incomplete", sentence)
}

/// Something in the text has to be put right before anybody can approve it.
pub(super) fn checks_open(said: &[&str]) -> Problem {
    Problem::conflict(
        "checks_open",
        format!("Fix these first: {}", said.join(" ")),
    )
}

pub(super) fn needs_owner() -> Problem {
    Problem::forbidden(
        "forbidden",
        "Only an owner approves the texts of an audience.",
    )
}

pub(super) fn too_many_languages() -> Problem {
    let sentence = format!("This template has {MOST_LANGUAGES} languages. Discard one first.");
    Problem::conflict("limit_reached", sentence)
}

/// The numbers go on when old versions are removed, so the way on is another template.
pub(super) fn too_many_versions(language: &str) -> Problem {
    let sentence = format!(
        "This template has {MOST_VERSIONS} versions in the language {language}, which is the most. Copy the template and go on in the copy."
    );
    Problem::conflict("limit_reached", sentence)
}

/// The workspace keeps as much as it may. `old` is what can go without a loss for anybody.
pub(super) fn no_room(most: i64, old: Old) -> Problem {
    let way_on = match old.versions {
        0 => "Delete templates that nobody needs, and try again.".to_owned(),
        1 => format!(
            "One old version that nobody approved takes {}. Remove it, and try again.",
            size(old.bytes)
        ),
        many => format!(
            "{many} old versions that nobody approved take {}. Remove them, and try again.",
            size(old.bytes)
        ),
    };
    let sentence = format!(
        "This workspace keeps at most {} of texts and their saved versions, and there is no room for more. {way_on}",
        size(most)
    );
    let old = json!({ "versions": old.versions, "bytes": old.bytes });
    Problem::conflict("no_room", sentence).with("old", old)
}

/// A size as a person reads it, never smaller than it is.
fn size(bytes: i64) -> String {
    const MEGABYTE: i64 = 1_000_000;
    let megabytes = bytes / MEGABYTE + i64::from(bytes % MEGABYTE > 0);
    if megabytes >= 1_000 && megabytes % 1_000 == 0 {
        return format!("{} GB", megabytes / 1_000);
    }
    format!("{megabytes} MB")
}

/// Somebody saved or approved since the number of old versions was read.
pub(super) fn other_old_versions(now: i64) -> Problem {
    let sentence = match now {
        0 => "There are no old versions to remove any more.".to_owned(),
        1 => "There is one old version by now. Look at it again before it goes.".to_owned(),
        many => {
            format!("There are {many} old versions by now. Look at them again before they go.")
        }
    };
    Problem::conflict("changed_since", sentence).with("versions", now)
}

/// A template always has a text in its main language.
pub(super) fn main_language() -> Problem {
    let sentence = "This is the main language of the template. Choose another one first, or delete the template.";
    Problem::conflict("main_language", sentence)
}

/// The text belongs to a record of another part, which has the page to change it.
pub(super) fn belongs_elsewhere(record: Option<&CardAnswer>) -> Problem {
    let Some(CardAnswer::Card(Card { title, address, .. })) = record else {
        let sentence = "This text belongs to another part of Pinler. Change it there.";
        return Problem::conflict("belongs_elsewhere", sentence);
    };
    let sentence = format!("This text belongs to {title}. Change it there.");
    Problem::conflict("belongs_elsewhere", sentence).with("address", address.clone())
}

// SPDX-License-Identifier: Apache-2.0
//! Operations a person agrees to before they happen: they cost money, or nobody can take them back.

use ureq::http::Method;

use super::operation::Operation;

/// Operations that may ask a paid service.
const COST: [&str; 14] = [
    "startRun",
    "runWatch",
    "createSchedule",
    "scheduleWatch",
    "trackBuyerQuestions",
    "writeContentArticle",
    "writeContentArticleTool",
    "writePitch",
    "suggestSubmissionSummary",
    "startVisibilitySetup",
    "suggestVisibilityPrompts",
    "translateVisibilityPrompt",
    "runVisibilityNow",
    "addVisibilityImport",
];

/// Operations after which a project spends every day.
const DAILY: [&str; 6] = [
    "saveVisibilityEngines",
    "resumeVisibility",
    "addVisibilityPrompt",
    "addVisibilityVariant",
    "pasteVisibilityPrompts",
    "updateVisibilityPrompt",
];

/// Operations after which stored answers are read again, by a judge that may cost money.
const READ_AGAIN: [&str; 3] = [
    "saveVisibilityBrand",
    "saveVisibilityCompany",
    "mergeVisibilityCompanies",
];

/// Operations whose effect leaves the workspace or ends something.
const FINAL: [&str; 5] = [
    "sendSubmission",
    "publishContentArticle",
    "unpublishContentArticle",
    "withdrawSubmission",
    "revokeAccountIntegrationKey",
];

/// Why an operation asks first. None: it does not.
pub(crate) fn reason(operation: &Operation) -> Option<&'static str> {
    let is_in = |names: &[&str]| names.contains(&operation.name.as_str());
    if is_in(&COST) {
        return Some("This may ask a paid service and cost money.");
    }
    if is_in(&DAILY) {
        return Some(
            "The engines that are on are asked every day from now on, and each answer costs money.",
        );
    }
    if is_in(&READ_AGAIN) {
        return Some(
            "When a name or the judge changes, every stored answer is read again, and the judge may cost money.",
        );
    }
    if operation.method == Method::DELETE {
        return Some("This removes something, and it cannot be undone.");
    }
    if operation.is_destructive || is_in(&FINAL) {
        return Some("This cannot be undone.");
    }
    None
}

#[cfg(test)]
mod tests {
    use super::super::operation::tests::{new, old};
    use super::*;

    #[test]
    fn every_name_is_an_operation() {
        let (old, new) = (old(), new());
        let paid = COST.iter().chain(&DAILY).chain(&READ_AGAIN);
        for name in paid.chain(&FINAL) {
            let mut operations = old.operations.iter().chain(&new.operations);
            let found = operations.any(|one| one.name == *name);
            assert!(found, "{name} is not in the document");
        }
    }

    #[test]
    fn reading_never_asks() {
        for operation in old().operations.iter().filter(|one| one.reads()) {
            assert_eq!(reason(operation), None, "{}", operation.name);
        }
    }
}

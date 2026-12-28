// SPDX-License-Identifier: Apache-2.0
//! The task an agent gets to fix one issue.

use ever_pinler_audit_rule_api::Rule;

use crate::views::IssueRow;

/// A task in plain sentences: the page, what was found, why it matters, what to do and how to know it is done.
pub(crate) fn prompt(issue: &IssueRow, rule: &Rule) -> String {
    let mut lines = vec![
        format!(
            "Fix this problem of the page {}: {}",
            issue.address, rule.title
        ),
        format!("What the site audit found: {}", issue.evidence),
    ];
    if let Some(part) = &issue.part {
        lines.push(format!("Where on the page: {part}"));
    }
    if !issue.related.is_empty() {
        lines.push(format!(
            "Other pages it concerns: {}",
            issue.related.join(", ")
        ));
    }
    lines.push(format!("Why it matters: {}", rule.why));
    lines.push(format!("How to fix it: {}", rule.fix));
    lines.push(
        "Change only what this problem needs. When it is done, the next crawl of the site no longer reports it."
            .to_owned(),
    );
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use ever_pinler_audit_rule_api::{Group, Reach, Severity};

    use super::*;

    #[test]
    fn the_task_names_the_page_the_finding_and_the_fix() {
        let rule = Rule {
            id: "title-missing".to_owned(),
            group: Group::Titles,
            severity: Severity::Error,
            reach: Reach::Page,
            title: "The page has no title.".to_owned(),
            why: "Search engines show the title.".to_owned(),
            fix: "Write a title.".to_owned(),
        };
        let issue = IssueRow {
            key: "title-missing https://shop.example.com/ ".to_owned(),
            rule: rule.id.clone(),
            group: Some("titles".to_owned()),
            title: Some(rule.title.clone()),
            severity: "error".to_owned(),
            address: "https://shop.example.com/".to_owned(),
            part: None,
            evidence: "No title element.".to_owned(),
            related: vec!["https://shop.example.com/a".to_owned()],
            change: "new".to_owned(),
        };
        let prompt = prompt(&issue, &rule);
        assert!(prompt.starts_with(
            "Fix this problem of the page https://shop.example.com/: The page has no title."
        ));
        assert!(prompt.contains("What the site audit found: No title element."));
        assert!(prompt.contains("Other pages it concerns: https://shop.example.com/a"));
        assert!(prompt.contains("How to fix it: Write a title."));
    }
}

// SPDX-License-Identifier: Apache-2.0
//! A person's yes to one prepared change. It is made from the hash the person approved and the change as it is prepared
//! now, and holds only while both are the same. A method that sends gets through only what this yes covers, word for
//! word. The entry keeps the hash and nothing of this, so another shape of approval can take its place.

use ever_pinler_core::contract::{Answer, read_input};
use ever_pinler_destination_api::Prepared;
use ever_pinler_source_control_api::{EnsureBranch, OpenIssue, OpenPull, Repository, WriteFile};
use serde_json::Value;

/// What a person approved, for one send.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Approval<'a> {
    prepared: &'a Prepared,
    branch: &'a str,
}

impl<'a> Approval<'a> {
    /// The approval of this change, or nothing when the person approved another one.
    pub(crate) fn of(
        approved_hash: Option<&str>,
        prepared: &'a Prepared,
        branch: &'a str,
    ) -> Option<Self> {
        let is_the_same = approved_hash == Some(prepared.hash.as_str());
        is_the_same.then_some(Self { prepared, branch })
    }

    /// Whether the change covers this write. `fork` is the copy of the list the host named for this send: a branch or a
    /// file goes nowhere else. Everything a send does not need is not covered, whatever it is about.
    pub(crate) fn covers(
        &self,
        operation: &str,
        input: &Value,
        fork: Option<&str>,
    ) -> Answer<bool> {
        let change = &self.prepared.change;
        let input = input.clone();
        Ok(match operation {
            "fork" => {
                let asked: Repository = read_input(input)?;
                change.repository.as_ref() == Some(&asked.repository)
            }
            "ensure-branch" => {
                let asked: EnsureBranch = read_input(input)?;
                let base = change.base.as_ref().map(|base| &base.branch);
                fork == Some(asked.repository.as_str())
                    && asked.branch == self.branch
                    && base == Some(&asked.default_branch)
            }
            "write-file" => {
                let asked: WriteFile = read_input(input)?;
                let write = self.prepared.write.as_ref();
                let is_the_file = write.is_some_and(|write| {
                    write.path == asked.path && write.content == asked.content
                });
                let title = change.pull_request.as_ref().map(|text| &text.title);
                is_the_file
                    && fork == Some(asked.repository.as_str())
                    && asked.branch == self.branch
                    && title == Some(&asked.message)
            }
            "open-pull" => {
                let asked: OpenPull = read_input(input)?;
                let text = change.pull_request.as_ref();
                let is_the_text =
                    text.is_some_and(|text| text.title == asked.title && text.body == asked.body);
                let owner = fork.and_then(|fork| fork.split('/').next());
                let head = owner.map(|owner| format!("{owner}:{}", self.branch));
                let base = change.base.as_ref().map(|base| &base.branch);
                is_the_text
                    && change.repository.as_ref() == Some(&asked.repository)
                    && head == Some(asked.head)
                    && base == Some(&asked.base)
            }
            "open-issue" => {
                let asked: OpenIssue = read_input(input)?;
                change.issue.as_ref().is_some_and(|issue| {
                    issue.repository == asked.repository
                        && issue.title == asked.title
                        && issue.body == asked.body
                })
            }
            _ => false,
        })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const FORK: &str = "bench-maker/awesome-example";
    const BRANCH: &str = "pinler/add-pg-bridge-0f1e2d3c";

    fn prepared() -> Prepared {
        let change = json!({
            "destinationId": "github:example-org/awesome-example", "destinationRevision": 1,
            "method": "github-pull-request", "automation": "automatic",
            "repository": "example-org/awesome-example", "base": { "branch": "main", "sha": "1" },
            "pullRequest": { "title": "Add Pg Bridge", "body": "Adds Pg Bridge." },
            "issue": { "repository": "example-org/servers", "title": "Add", "body": "Words.", "form": null },
            "checklist": []
        });
        let prepared = json!({
            "change": change, "problems": [], "duplicates": [], "sections": [], "hash": "approved",
            "write": { "path": "README.md", "content": "new list" }
        });
        serde_json::from_value(prepared).expect("a prepared entry")
    }

    /// The write a send makes, by its operation.
    fn write(operation: &str) -> Value {
        match operation {
            "fork" => json!({ "repository": "example-org/awesome-example" }),
            "ensure-branch" => {
                json!({ "repository": FORK, "branch": BRANCH, "sha": "2", "default_branch": "main" })
            }
            "write-file" => json!({
                "repository": FORK, "path": "README.md", "branch": BRANCH, "content": "new list",
                "message": "Add Pg Bridge", "sha": "3"
            }),
            "open-pull" => json!({
                "repository": "example-org/awesome-example", "title": "Add Pg Bridge",
                "body": "Adds Pg Bridge.", "head": format!("bench-maker:{BRANCH}"), "base": "main",
                "from_fork": true
            }),
            _ => json!({ "repository": "example-org/servers", "title": "Add", "body": "Words." }),
        }
    }

    #[test]
    fn a_yes_to_another_change_is_no_yes() {
        let prepared = prepared();
        assert!(Approval::of(Some("approved"), &prepared, BRANCH).is_some());
        assert!(Approval::of(Some("older"), &prepared, BRANCH).is_none());
        assert!(Approval::of(None, &prepared, BRANCH).is_none());
    }

    const SEND: [&str; 5] = [
        "fork",
        "ensure-branch",
        "write-file",
        "open-pull",
        "open-issue",
    ];

    fn covers(operation: &str, input: &Value, fork: Option<&str>) -> bool {
        let prepared = prepared();
        let approval = Approval::of(Some("approved"), &prepared, BRANCH).expect("the approval");
        let covered = approval.covers(operation, input, fork);
        covered.expect("a readable write")
    }

    /// The write with another value of this member. The change does not cover it.
    fn refuses(operation: &str, member: &str, other: &str) {
        let mut input = write(operation);
        assert!(input[member].is_string(), "{operation} has a {member}");
        input[member] = json!(other);
        assert!(
            !covers(operation, &input, Some(FORK)),
            "{operation} with another {member}"
        );
    }

    #[test]
    fn it_covers_every_write_of_the_approved_send() {
        for operation in SEND {
            assert!(
                covers(operation, &write(operation), Some(FORK)),
                "{operation}"
            );
        }
    }

    #[test]
    fn another_repository_is_not_covered() {
        for operation in SEND {
            refuses(operation, "repository", "example-org/another-list");
            refuses(operation, "repository", "bench-maker/another-list");
        }
        for operation in ["ensure-branch", "write-file", "open-pull"] {
            assert!(
                !covers(operation, &write(operation), None),
                "{operation} before the host named the copy of the list"
            );
        }
    }

    #[test]
    fn another_branch_is_not_covered() {
        refuses("ensure-branch", "branch", "main");
        refuses("ensure-branch", "default_branch", "next");
        refuses("write-file", "branch", "main");
        refuses("open-pull", "head", "bench-maker:main");
        refuses("open-pull", "head", &format!("somebody:{BRANCH}"));
        refuses("open-pull", "base", "next");
    }

    #[test]
    fn another_file_is_not_covered() {
        refuses("write-file", "path", ".github/workflows/build.yml");
    }

    #[test]
    fn another_text_is_not_covered() {
        refuses("write-file", "content", "new list and one line more");
        refuses("write-file", "message", "Another message");
        for operation in ["open-pull", "open-issue"] {
            refuses(operation, "title", "Another title");
            refuses(operation, "body", "Another text");
        }
    }

    #[test]
    fn what_a_send_never_needs_is_not_covered() {
        let about_the_list = write("open-pull");
        for operation in ["delete-file", "rename-pull", "merge-pull", "close-pull", ""] {
            assert!(
                !covers(operation, &about_the_list, Some(FORK)),
                "{operation}"
            );
        }
    }
}

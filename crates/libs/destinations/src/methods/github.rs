// SPDX-License-Identifier: Apache-2.0
//! Lists on GitHub: one file with a line for every product, a file for every entry, or an issue. It reads and writes
//! through `source.control@1`. Every step of a send can run again: it keeps a file it already wrote, and a file somebody
//! else changed meanwhile is left alone.

use std::collections::BTreeMap;

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError, Nothing};
use ever_pinler_core::moment;
use ever_pinler_destination_api::{
    CheckAsked, DestinationMethod, EarlierPull, Handoff, HandoffAsked, Hearing, Method, Pause,
    Receipt, ReceiptAsked, Refused, SendAsked, Serves, Standing, Stands, Step, Target, TargetAsked,
    TargetFile, TargetRead, step,
};
use ever_pinler_source_control_api::{
    BranchIn, EnsureBranch, FileAt, FindIssue, FindPull, Head, MentionState, MentionsOf, OpenIssue,
    OpenPull, PathIn, PullRequestMention, Repository, SourceControl, StoredFile, Thread,
    ThreadComment, ThreadIn, ThreadKind, ThreadRef, ThreadReview, WriteFile,
};
use serde::Serialize;
use serde::de::DeserializeOwned;
use time::format_description::well_known::Rfc3339;
use time::{Duration, OffsetDateTime};

use super::NOT_FOLLOWED;
use crate::handoff::{agent_steps, manual_link, receipt_for};
use crate::links::linked_lists;
use crate::render::{entry_path, entry_values, github_repository};

const NO_PULL: &str = "This entry has no pull request to open.";
const LIST_MOVED: &str =
    "The list changed while the entry was being sent. Pinler tries again shortly.";
const NO_REPOSITORY: &str = "This submission names no repository to check.";

/// The way in of a list on GitHub.
#[derive(Debug, Clone, Copy, Default)]
pub struct GithubMethod;

fn host<I: Serialize, O: DeserializeOwned>(
    hearing: &mut Hearing<'_>,
    operation: &str,
    input: &I,
) -> Result<O, Pause> {
    hearing.call::<dyn SourceControl, I, O>(operation, input)
}

/// The list file as it is now, or for one file per entry, the commit it would branch from and whether the entry's own
/// file is there already.
fn target(asked: &TargetAsked) -> Result<TargetRead, Pause> {
    let mut hearing = Hearing::of(&asked.heard);
    let mut read = TargetRead::default();
    let Some(target) = &asked.playbook.target else {
        return Ok(read);
    };
    match target {
        Target::MarkdownList {
            repository, file, ..
        } => {
            let wanted = PathIn {
                repository: repository.clone(),
                path: file.clone(),
            };
            read.file = host(&mut hearing, "file", &wanted)?;
            let list = read.file.as_ref();
            read.linked_lists =
                list.map_or_else(Vec::new, |list| linked_lists(&list.content, repository));
        }
        Target::FilePerEntry {
            repository, path, ..
        } => {
            let wanted = Repository {
                repository: repository.clone(),
            };
            let head: Option<Head> = host(&mut hearing, "head", &wanted)?;
            read.file = head.map(|head| TargetFile {
                branch: head.branch,
                sha: head.sha,
                content: String::new(),
            });
            let section = asked.section.as_deref().unwrap_or_default();
            let entry = entry_path(path, &entry_values(&asked.product, section));
            if let Some(entry) = entry {
                let wanted = PathIn {
                    repository: repository.clone(),
                    path: entry,
                };
                read.exists = host(&mut hearing, "exists", &wanted)?;
            }
        }
    }
    read.earlier = earlier(&mut hearing, asked, target)?;
    Ok(read)
}

/// Earlier pull requests of the list that name the product's repository, or its name without one. A person sees the rest
/// when the host cannot say.
fn earlier(
    hearing: &mut Hearing<'_>,
    asked: &TargetAsked,
    target: &Target,
) -> Result<Option<Vec<EarlierPull>>, Pause> {
    if asked.playbook.method != Method::GithubPullRequest {
        return Ok(None);
    }
    let repository = github_repository(asked.product.repository_url.as_deref());
    let term = repository.map_or_else(
        || asked.product.name.clone(),
        |found| format!("{}/{}", found.owner, found.repo),
    );
    let wanted = MentionsOf {
        repository: target.repository().to_owned(),
        term,
    };
    let found: Option<Vec<PullRequestMention>> = match host(hearing, "mentions", &wanted) {
        Err(Pause::Failed(_)) => None,
        other => other?,
    };
    Ok(found.map(|found| found.into_iter().map(earlier_pull).collect()))
}

fn earlier_pull(found: PullRequestMention) -> EarlierPull {
    let state = match found.state {
        MentionState::Open => "open",
        MentionState::Closed => "closed",
    };
    EarlierPull {
        url: found.url,
        state: state.to_owned(),
        merged: found.merged,
        title: found.title,
    }
}

fn receipt(kind: &str, found: ThreadRef) -> Receipt {
    Receipt {
        kind: kind.to_owned(),
        url: found.url,
        number: Some(found.number),
    }
}

/// The host keeps whole seconds and its clock is not ours, so an issue is looked for from a minute before the request.
fn a_minute_before(requested_at: &str) -> String {
    let requested = OffsetDateTime::parse(requested_at, &Rfc3339);
    let since = requested.map(|requested| requested - Duration::minutes(1));
    let since = since.ok().and_then(|since| moment::text(since).ok());
    since.unwrap_or_default()
}

/// What the entry already opened on the host, found again after an interrupted send.
fn sent(asked: &SendAsked) -> Result<Option<Receipt>, Pause> {
    let mut hearing = Hearing::of(&asked.heard);
    let change = &asked.change;
    if let (Method::GithubIssue, Some(issue)) = (change.method, &change.issue) {
        let wanted = FindIssue {
            repository: issue.repository.clone(),
            login: asked.login.clone(),
            title: issue.title.clone(),
            since: a_minute_before(&asked.requested_at),
        };
        let found: Option<ThreadRef> = host(&mut hearing, "find-issue", &wanted)?;
        return Ok(found.map(|found| receipt("issue", found)));
    }
    let Some(repository) = &change.repository else {
        return Ok(None);
    };
    let wanted = FindPull {
        repository: repository.clone(),
        head: format!("{}:{}", asked.login, asked.branch),
    };
    let found: Option<ThreadRef> = host(&mut hearing, "find-pull", &wanted)?;
    Ok(found.map(|found| receipt("pull-request", found)))
}

/// Forks the list, writes the approved file on a branch of the fork and opens the pull request, or opens the issue.
fn send(asked: &SendAsked) -> Result<Receipt, Pause> {
    let mut hearing = Hearing::of(&asked.heard);
    let hearing = &mut hearing;
    let change = &asked.change;
    if let (Method::GithubIssue, Some(issue)) = (change.method, &change.issue) {
        let wanted = OpenIssue {
            repository: issue.repository.clone(),
            title: issue.title.clone(),
            body: issue.body.clone(),
        };
        let opened = host(hearing, "open-issue", &wanted)?;
        return Ok(receipt("issue", opened));
    }
    let ready = (
        &change.repository,
        &change.base,
        &change.pull_request,
        &asked.file,
    );
    let (Some(upstream), Some(base), Some(text), Some(file)) = ready else {
        let missing = CallError::permanent("no_pull_request", "the entry names no pull request");
        return Err(missing.person(NO_PULL).into());
    };
    let original = Repository {
        repository: upstream.clone(),
    };
    let fork: Repository = host(hearing, "fork", &original)?;
    let fork = fork.repository;
    let wanted = BranchIn {
        repository: upstream.clone(),
        branch: base.branch.clone(),
    };
    let head: Head = host(hearing, "branch-head", &wanted)?;
    let wanted = EnsureBranch {
        repository: fork.clone(),
        branch: asked.branch.clone(),
        sha: head.sha,
        default_branch: base.branch.clone(),
    };
    let _: Nothing = host(hearing, "ensure-branch", &wanted)?;
    let wanted = FileAt {
        repository: fork.clone(),
        path: file.path.clone(),
        reference: asked.branch.clone(),
    };
    let current: Option<StoredFile> = host(hearing, "read-file", &wanted)?;
    let content = current.as_ref().and_then(|file| file.content.as_deref());
    if content != Some(file.content.as_str()) {
        // The branch must still hold the file the entry was placed in, or the write would drop someone else's change.
        if content != file.original.as_deref() {
            let moved = CallError::retry("list_moved", "the file on the branch is another one");
            return Err(moved.person(LIST_MOVED).into());
        }
        let write = WriteFile {
            repository: fork.clone(),
            path: file.path.clone(),
            branch: asked.branch.clone(),
            content: file.content.clone(),
            message: text.title.clone(),
            sha: current.map(|file| file.sha),
        };
        let _: Nothing = host(hearing, "write-file", &write)?;
    }
    let owner = fork.split('/').next().unwrap_or_default();
    let pull = OpenPull {
        repository: upstream.clone(),
        title: text.title.clone(),
        body: text.body.clone(),
        head: format!("{owner}:{}", asked.branch),
        base: base.branch.clone(),
        from_fork: true,
    };
    let opened = host(hearing, "open-pull", &pull)?;
    Ok(receipt("pull-request", opened))
}

/// Where the pull request or the issue stands.
fn standing(asked: &CheckAsked) -> Result<Standing, Pause> {
    let nothing = |note: &str| Ok(Standing::at(Stands::NotFollowed).note(note));
    let (kind, label) = match asked.receipt.kind.as_str() {
        "pull-request" => (ThreadKind::PullRequest, "pull request"),
        "issue" => (ThreadKind::Issue, "issue"),
        _ => return nothing(NOT_FOLLOWED),
    };
    let Some(number) = asked.receipt.number.filter(|number| *number > 0) else {
        return nothing(NOT_FOLLOWED);
    };
    let repository = match kind {
        ThreadKind::PullRequest => asked.change.repository.as_ref(),
        ThreadKind::Issue => asked.change.issue.as_ref().map(|issue| &issue.repository),
    };
    let Some(repository) = repository.filter(|repository| !repository.is_empty()) else {
        return nothing(NO_REPOSITORY);
    };
    let wanted = ThreadIn {
        repository: repository.clone(),
        kind,
        number,
    };
    let thread: Option<Thread> = host(&mut Hearing::of(&asked.heard), "thread", &wanted)?;
    let Some(thread) = thread else {
        let sentence = format!("GitHub has no {label} at {}.", asked.receipt.url);
        return Ok(Standing::at(Stands::Unknown).note(sentence));
    };
    Ok(outcome(kind, &thread))
}

/// Where a thread leaves its entry.
fn outcome(kind: ThreadKind, thread: &Thread) -> Standing {
    if !thread.open {
        return closed(kind, thread);
    }
    if changes_requested(&thread.reviews) {
        let asked = Standing::at(Stands::NeedsYou).reason("changes-requested");
        return asked.url(&thread.url);
    }
    if let Some(comment) = waiting_comment(thread) {
        let asked = Standing::at(Stands::NeedsYou).reason("comment");
        return asked.url(&comment.url);
    }
    Standing::at(Stands::Waiting).url(&thread.url)
}

fn closed(kind: ThreadKind, thread: &Thread) -> Standing {
    let completed = thread.state_reason.as_deref() == Some("completed");
    let (stands, reason) = match kind {
        ThreadKind::PullRequest if thread.merged => (Stands::Accepted, "merged"),
        ThreadKind::Issue if completed => (Stands::Accepted, "completed"),
        _ => (Stands::Declined, "closed"),
    };
    Standing::at(stands).reason(reason).url(&thread.url)
}

/// A reviewer's latest review is the one that stands.
fn changes_requested(reviews: &[ThreadReview]) -> bool {
    let mut ordered: Vec<&ThreadReview> = reviews.iter().collect();
    ordered.sort_by(|one, other| one.submitted_at.cmp(&other.submitted_at));
    let mut latest: BTreeMap<&str, &str> = BTreeMap::new();
    for review in ordered {
        let decisive = matches!(
            review.state.as_str(),
            "APPROVED" | "CHANGES_REQUESTED" | "DISMISSED"
        );
        if decisive {
            latest.insert(review.login.as_str(), review.state.as_str());
        }
    }
    latest.values().any(|state| *state == "CHANGES_REQUESTED")
}

/// The person owes an answer when the last word from a human is someone else's.
fn waiting_comment(thread: &Thread) -> Option<&ThreadComment> {
    let mut human: Vec<&ThreadComment> = thread
        .comments
        .iter()
        .filter(|comment| !comment.bot)
        .collect();
    human.sort_by(|one, other| one.created_at.cmp(&other.created_at));
    let last = human.last().copied()?;
    let by_author = last.login.to_lowercase() == thread.author.to_lowercase();
    (!by_author).then_some(last)
}

#[async_trait]
impl DestinationMethod for GithubMethod {
    async fn describe(&self, _: &Call, _: Nothing) -> Answer<Serves> {
        let methods = vec![Method::GithubPullRequest, Method::GithubIssue];
        Ok(Serves {
            serves: methods.clone(),
            sends: methods,
        })
    }

    async fn read_target(&self, _: &Call, asked: TargetAsked) -> Answer<Step<TargetRead>> {
        step(target(&asked))
    }

    async fn receipt(&self, _: &Call, asked: ReceiptAsked) -> Answer<Result<Receipt, Refused>> {
        let receipt = receipt_for(&asked.change, &asked.url, asked.site.as_deref());
        Ok(receipt.map_err(|sentence| Refused { sentence }))
    }

    async fn handoff(&self, _: &Call, asked: HandoffAsked) -> Answer<Handoff> {
        Ok(Handoff {
            steps: agent_steps(&asked.change),
            link: manual_link(&asked.change),
        })
    }

    async fn find_sent(&self, _: &Call, asked: SendAsked) -> Answer<Step<Option<Receipt>>> {
        step(sent(&asked))
    }

    async fn send(&self, _: &Call, asked: SendAsked) -> Answer<Step<Receipt>> {
        step(send(&asked))
    }

    async fn check(&self, _: &Call, asked: CheckAsked) -> Answer<Step<Standing>> {
        step(standing(&asked))
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_golden_cases::{GoldenError, cases, check};
    use serde_json::json;

    use super::*;

    #[test]
    fn a_sent_entry_is_accepted_declined_waiting_or_needs_its_author_as_before()
    -> Result<(), GoldenError> {
        check(
            cases!("submissions/thread-outcome"),
            |(kind, thread): (ThreadKind, Thread)| {
                let standing = outcome(kind, &thread);
                let state = match standing.stands {
                    Stands::Accepted => "accepted",
                    Stands::Declined => "declined",
                    Stands::NeedsYou => "needs_you",
                    Stands::Waiting => "sent",
                    other => panic!("a thread leaves its entry as {other:?}"),
                };
                json!({ "state": state, "reason": standing.reason, "url": standing.url })
            },
        )
    }
}

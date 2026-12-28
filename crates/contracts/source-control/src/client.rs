// SPDX-License-Identifier: Apache-2.0
//! What a module calls a source-control host through. It keeps the rules of the old client that do not depend on the
//! host: no path that could leave the repository, no file larger than 5 MB, no failure from the search of earlier
//! pull requests, and a send that finds what an interrupted one opened before it opens anything. One rule is new: it
//! asks who took part only in a repository the connected account may write to.

use std::sync::Arc;

use ever_pinler_core::contract::{Answer, Call, Nothing};

use crate::refusal::{file_too_large, invalid_path};
use crate::{
    Around, AroundPage, DeleteFile, FileAt, FindIssue, FindPull, LARGEST_FILE, MentionsOf,
    OpenIssue, OpenPull, PathIn, PullRequestMention, Repository, SourceControl, StoredFile,
    TargetFile, ThreadRef, WriteFile,
};

/// Refuses a path with an empty segment, `.` or `..`, which the host would resolve outside the repository.
///
/// # Errors
///
/// A permanent `invalid_path` with the old sentence.
pub fn checked_path(path: &str) -> Answer<()> {
    let unsafe_segment = path
        .split('/')
        .any(|segment| matches!(segment, "" | "." | ".."));
    if unsafe_segment {
        return Err(invalid_path());
    }
    Ok(())
}

/// A source-control host a module may call.
#[derive(Clone)]
pub struct SourceClient {
    source: Arc<dyn SourceControl>,
}

impl std::fmt::Debug for SourceClient {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("SourceClient")
            .finish_non_exhaustive()
    }
}

impl SourceClient {
    /// The client of a host.
    #[must_use]
    pub fn new(source: Arc<dyn SourceControl>) -> Self {
        Self { source }
    }

    /// The host, for the operations this client adds no rule to.
    #[must_use]
    pub fn source(&self) -> &dyn SourceControl {
        &*self.source
    }

    /// A file on the default branch, at most 5 MB.
    pub async fn file(&self, call: &Call, request: PathIn) -> Answer<Option<TargetFile>> {
        checked_path(&request.path)?;
        let found = self.source.file(call, request).await?;
        let size = found.as_ref().map_or(0, |file| file.content.len() as u64);
        if size > LARGEST_FILE {
            return Err(file_too_large());
        }
        Ok(found)
    }

    /// Whether a path is there on the default branch.
    pub async fn exists(&self, call: &Call, request: PathIn) -> Answer<bool> {
        checked_path(&request.path)?;
        self.source.exists(call, request).await
    }

    /// Earlier pull requests that name the term, or nothing when the host could not say: a person still sees the rest.
    pub async fn mentions(
        &self,
        call: &Call,
        request: MentionsOf,
    ) -> Option<Vec<PullRequestMention>> {
        let found = self.source.mentions(call, request).await;
        found.ok().flatten()
    }

    /// A file at a branch or a commit, as the connected account reads it.
    pub async fn read_file(&self, call: &Call, request: FileAt) -> Answer<Option<StoredFile>> {
        checked_path(&request.path)?;
        self.source.read_file(call, request).await
    }

    /// Writes a file. When the answer is lost the outcome is unknown: read the file at the next attempt.
    pub async fn write_file(&self, call: &Call, request: WriteFile) -> Answer<Nothing> {
        checked_path(&request.path)?;
        self.source.write_file(call, request).await
    }

    /// Removes a file. When the answer is lost the outcome is unknown: read the file at the next attempt.
    pub async fn delete_file(&self, call: &Call, request: DeleteFile) -> Answer<Nothing> {
        checked_path(&request.path)?;
        self.source.delete_file(call, request).await
    }

    /// A page of the people who took part in a repository of the connected account. Nothing when the account may not
    /// write to it, and then the host is not asked for anybody. Each page looks again, so a right that ends in between
    /// ends the reading.
    pub async fn people_around(&self, call: &Call, request: Around) -> Answer<Option<AroundPage>> {
        let wanted = Repository {
            repository: request.repository.clone(),
        };
        let rights = self.source.repository(call, wanted).await?;
        if !rights.is_some_and(|rights| rights.can_push) {
            return Ok(None);
        }
        self.source.people_around(call, request).await.map(Some)
    }

    /// The pull request of the head, opened when there is none yet. When the answer of the opening is lost the
    /// outcome is unknown, and the next attempt finds what it opened.
    pub async fn send_pull(&self, call: &Call, request: OpenPull) -> Answer<ThreadRef> {
        let wanted = FindPull {
            repository: request.repository.clone(),
            head: request.head.clone(),
        };
        let found = self.source.find_pull(call, wanted).await?;
        if let Some(found) = found {
            return Ok(found);
        }
        self.source.open_pull(call, request).await
    }

    /// The issue this account opened with this title since the moment, opened when there is none yet. When the
    /// answer of the opening is lost the outcome is unknown, and the next attempt finds what it opened.
    pub async fn send_issue(
        &self,
        call: &Call,
        request: OpenIssue,
        login: &str,
        since: &str,
    ) -> Answer<ThreadRef> {
        let wanted = FindIssue {
            repository: request.repository.clone(),
            login: login.to_owned(),
            title: request.title.clone(),
            since: since.to_owned(),
        };
        let found = self.source.find_issue(call, wanted).await?;
        if let Some(found) = found {
            return Ok(found);
        }
        self.source.open_issue(call, request).await
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::contract::Failure;

    use super::*;
    use crate::INVALID_PATH;

    #[test]
    fn a_path_that_could_leave_the_repository_is_refused() {
        for path in [
            "README.md",
            "data/salons.json",
            "a/b/c.md",
            ".github/list.yml",
        ] {
            assert_eq!(checked_path(path), Ok(()), "{path}");
        }
        for path in [
            "",
            "/README.md",
            "data//salons.json",
            "data/",
            "./README.md",
            "data/../../secrets",
            "..",
        ] {
            let refused = checked_path(path).expect_err(path);
            assert_eq!(refused.kind, Failure::Permanent);
            assert_eq!(refused.person.as_deref(), Some(INVALID_PATH));
        }
    }
}

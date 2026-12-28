// SPDX-License-Identifier: Apache-2.0
//! The eight reads. Every one is a GET: preparing a submission never changes anything on GitHub. A repository, a file
//! or a thread GitHub does not have is nothing.

use ever_pinler_core::contract::Answer;
use ever_pinler_plugin_api::outbound::HttpAnswer;
use ever_pinler_source_control_api::{
    Head, LARGEST_FILE, MOST_RELEASES, MentionState, PullRequestMention, Release, RepositoryCounts,
    RepositoryFacts, TargetFile, Thread, ThreadComment, ThreadKind, ThreadReview, checked_path,
    file_too_large,
};
use serde_json::Value;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use crate::wire::{
    ACCEPT, GITHUB, RAW, Wire, decoded, is_set, json, last_page, part, parts, repository, rows,
    text,
};

/// Releases and comments come a hundred to a page.
const PER_PAGE: u64 = 100;
/// Earlier pull requests that name a product, at most.
const MENTIONS: u64 = 5;

impl Wire {
    /// The answer, nothing for a 404, and the old sentence for any other failure. The sentence names the route
    /// without its query.
    async fn found(&self, route: &str) -> Answer<Option<HttpAnswer>> {
        let answer = self.read(route, ACCEPT).await?;
        if answer.status == 404 {
            return Ok(None);
        }
        if !answer.is_success() {
            let what = route.split('?').next().unwrap_or(route);
            return Err(GITHUB.read_failed(what));
        }
        Ok(Some(answer))
    }

    async fn row(&self, route: &str) -> Answer<Option<Value>> {
        let found = self.found(route).await?;
        Ok(found.as_ref().map(json))
    }

    /// The repository as GitHub describes it; nothing when it is not there or not an object.
    async fn described(&self, name: &str) -> Answer<Option<Value>> {
        let Some(route) = repository(name) else {
            return Ok(None);
        };
        let row = self.row(&route).await?;
        Ok(row.filter(Value::is_object))
    }

    /// How many releases there are, and those of the last page, which holds the oldest. Newest come first.
    async fn oldest_releases(&self, route: &str) -> Answer<Option<(u64, Vec<Value>)>> {
        let first_route = format!("{route}/releases?per_page={PER_PAGE}");
        let Some(first) = self.found(&first_route).await? else {
            return Ok(None);
        };
        let newest = rows(json(&first));
        let Some(page) = last_page(first.header("link")) else {
            return Ok(Some((newest.len() as u64, newest)));
        };
        let last = self.row(&format!("{first_route}&page={page}")).await?;
        let oldest = rows(last.unwrap_or_default());
        let count = (page - 1) * PER_PAGE + oldest.len() as u64;
        Ok(Some((count, oldest)))
    }

    pub(crate) async fn facts(&self, name: &str) -> Answer<Option<RepositoryFacts>> {
        let Some(described) = self.described(name).await? else {
            return Ok(None);
        };
        let route = repository(name).unwrap_or_default();
        let releases = self.oldest_releases(&route).await?;
        let oldest = releases.as_ref().map(|(_, oldest)| oldest.as_slice());
        let mut published: Vec<&str> = oldest
            .unwrap_or_default()
            .iter()
            .filter_map(|release| text(release, "published_at"))
            .collect();
        published.sort_unstable();
        let license = &described["license"];
        let spdx = text(license, "spdx_id");
        let license = if spdx == Some("NOASSERTION") {
            text(license, "name")
        } else {
            spdx
        };
        Ok(Some(RepositoryFacts {
            created_at: owned(text(&described, "created_at")),
            stars: described["stargazers_count"].as_u64(),
            forks: described["forks_count"].as_u64(),
            license: owned(license),
            archived: Some(described["archived"] == Value::Bool(true)),
            release_count: releases.as_ref().map(|(count, _)| *count),
            first_release_at: owned(published.first().copied()),
            pushed_at: owned(text(&described, "pushed_at")),
        }))
    }

    /// The numbers a repository is described with, and how many people sent a change.
    pub(crate) async fn counts(&self, name: &str) -> Answer<Option<RepositoryCounts>> {
        let Some(described) = self.described(name).await? else {
            return Ok(None);
        };
        let route = repository(name).unwrap_or_default();
        Ok(Some(RepositoryCounts {
            stars: described["stargazers_count"].as_u64(),
            forks: described["forks_count"].as_u64(),
            open_issues: described["open_issues_count"].as_u64(),
            contributors: self.contributors(&route).await?,
        }))
    }

    /// How many people sent a change: a list with one of them to a page has as many pages as people. Nobody on it is
    /// read, and those GitHub knows by an address only are not asked for.
    /// GitHub refuses to count a very long history, so that number stays unknown.
    async fn contributors(&self, route: &str) -> Answer<Option<u64>> {
        let route = format!("{route}/contributors");
        let first = self.read(&format!("{route}?per_page=1"), ACCEPT).await?;
        if matches!(first.status, 403 | 404) {
            return Ok(None);
        }
        if !first.is_success() {
            return Err(GITHUB.read_failed(&route));
        }
        if let Some(last) = last_page(first.header("link")) {
            return Ok(Some(last));
        }
        // GitHub answers with no text at all for a repository without a commit.
        Ok(Some(rows(json(&first)).len() as u64))
    }

    /// The newest releases. A draft has no day yet, so it is not out.
    pub(crate) async fn releases(&self, name: &str, limit: u32) -> Answer<Option<Vec<Release>>> {
        let Some(route) = repository(name) else {
            return Ok(None);
        };
        let limit = limit.clamp(1, MOST_RELEASES);
        let found = self
            .row(&format!("{route}/releases?per_page={limit}"))
            .await?;
        let Some(found) = found else {
            return Ok(None);
        };
        let mut releases: Vec<Release> = rows(found).iter().filter_map(release).collect();
        releases.sort_by_key(|release| std::cmp::Reverse(release.at));
        Ok(Some(releases))
    }

    /// A file on the default branch with the commit of its version. One that does not come inside the answer is
    /// asked for again as itself.
    pub(crate) async fn file(&self, name: &str, path: &str) -> Answer<Option<TargetFile>> {
        checked_path(path)?;
        let Some(described) = self.described(name).await? else {
            return Ok(None);
        };
        let Some(branch) = text(&described, "default_branch") else {
            return Ok(None);
        };
        let route = repository(name).unwrap_or_default();
        let contents = parts(path).unwrap_or_default();
        let location = format!("{route}/contents/{contents}?ref={}", part(branch));
        let meta = self.row(&location).await?.unwrap_or_default();
        let is_file = meta["type"] == "file";
        let sha = meta["sha"].as_str();
        let Some(sha) = sha.filter(|_| is_file) else {
            return Ok(None);
        };
        let size = meta["size"].as_u64();
        if size.is_some_and(|size| size > LARGEST_FILE) {
            return Err(file_too_large());
        }
        let encoded = meta["content"]
            .as_str()
            .filter(|content| !content.is_empty());
        let inside = encoded.filter(|_| meta["encoding"] == "base64");
        let content = if let Some(content) = inside.and_then(decoded) {
            content
        } else {
            let raw = self.read(&location, RAW).await?;
            if !raw.is_success() {
                return Ok(None);
            }
            raw.text().into_owned()
        };
        Ok(Some(TargetFile {
            branch: branch.to_owned(),
            sha: sha.to_owned(),
            content,
        }))
    }

    /// The commit at the end of the default branch, which a new entry file branches from.
    pub(crate) async fn head(&self, name: &str) -> Answer<Option<Head>> {
        let Some(described) = self.described(name).await? else {
            return Ok(None);
        };
        let Some(branch) = text(&described, "default_branch") else {
            return Ok(None);
        };
        let route = repository(name).unwrap_or_default();
        let row = self
            .row(&format!("{route}/branches/{}", part(branch)))
            .await?;
        let sha = row.as_ref().and_then(|row| text(&row["commit"], "sha"));
        Ok(sha.map(|sha| Head {
            branch: branch.to_owned(),
            sha: sha.to_owned(),
        }))
    }

    pub(crate) async fn exists(&self, name: &str, path: &str) -> Answer<bool> {
        checked_path(path)?;
        let Some(route) = repository(name) else {
            return Ok(false);
        };
        let contents = parts(path).unwrap_or_default();
        let answer = self
            .read(&format!("{route}/contents/{contents}"), ACCEPT)
            .await?;
        if answer.status == 404 {
            return Ok(false);
        }
        if !answer.is_success() {
            return Err(GITHUB.check_failed(path));
        }
        Ok(true)
    }

    /// A pull request or an issue a submission was sent as, with the reviews of a pull request and the latest page
    /// of comments.
    pub(crate) async fn thread(
        &self,
        name: &str,
        kind: ThreadKind,
        number: u64,
    ) -> Answer<Option<Thread>> {
        let Some(route) = repository(name) else {
            return Ok(None);
        };
        let is_pull = kind == ThreadKind::PullRequest;
        let resource = if is_pull { "pulls" } else { "issues" };
        let row = self.row(&format!("{route}/{resource}/{number}")).await?;
        let Some(row) = row.filter(Value::is_object) else {
            return Ok(None);
        };
        let reviews = if is_pull {
            self.reviews(&route, number).await?
        } else {
            Vec::new()
        };
        let comments = self.latest_comments(&route, number).await?;
        Ok(Some(Thread {
            url: or_empty(text(&row, "html_url")),
            open: row["state"] == "open",
            merged: is_set(&row["merged_at"]),
            state_reason: owned(text(&row, "state_reason")),
            author: or_empty(text(&row["user"], "login")),
            reviews,
            comments,
        }))
    }

    async fn reviews(&self, route: &str, number: u64) -> Answer<Vec<ThreadReview>> {
        let route = format!("{route}/pulls/{number}/reviews?per_page={PER_PAGE}");
        let reviews = rows(self.row(&route).await?.unwrap_or_default());
        let review = |review: &Value| ThreadReview {
            login: or_empty(text(&review["user"], "login")),
            state: or_empty(text(review, "state")),
            submitted_at: or_empty(text(review, "submitted_at")),
        };
        Ok(reviews.iter().map(review).collect())
    }

    /// Comments come oldest first, a hundred to a page: the last page holds the latest word.
    async fn latest_comments(&self, route: &str, number: u64) -> Answer<Vec<ThreadComment>> {
        let first_route = format!("{route}/issues/{number}/comments?per_page={PER_PAGE}");
        let Some(first) = self.found(&first_route).await? else {
            return Ok(Vec::new());
        };
        let mut found = json(&first);
        if let Some(page) = last_page(first.header("link")) {
            found = self
                .row(&format!("{first_route}&page={page}"))
                .await?
                .unwrap_or_default();
        }
        let comment = |comment: &Value| {
            let user = &comment["user"];
            let login = or_empty(text(user, "login"));
            ThreadComment {
                bot: user["type"] == "Bot" || login.ends_with("[bot]"),
                login,
                created_at: or_empty(text(comment, "created_at")),
                url: or_empty(text(comment, "html_url")),
            }
        };
        Ok(rows(found).iter().map(comment).collect())
    }

    /// Earlier pull requests that name the term, so a person sees an earlier refusal before trying again. Nothing
    /// when GitHub could not say.
    pub(crate) async fn mentions(&self, name: &str, term: &str) -> Option<Vec<PullRequestMention>> {
        let query = format!("repo:{name} is:pr \"{}\"", term.replace('"', ""));
        let route = format!("/search/issues?per_page={MENTIONS}&q={}", part(&query));
        let found = self.row(&route).await.ok().flatten()?;
        let items = found.get("items").and_then(Value::as_array)?;
        let mention = |item: &Value| PullRequestMention {
            url: or_empty(item["html_url"].as_str()),
            state: if item["state"] == "open" {
                MentionState::Open
            } else {
                MentionState::Closed
            },
            merged: is_set(&item["pull_request"]["merged_at"]),
            title: or_empty(item["title"].as_str()),
        };
        Some(items.iter().map(mention).collect())
    }
}

/// A release as it is told, or nothing without a version, a page or a day.
fn release(row: &Value) -> Option<Release> {
    let version = text(row, "tag_name")?;
    let day = text(row, "published_at")?;
    let title = text(row, "name").map(str::trim);
    let title = title.filter(|title| !title.is_empty() && *title != version);
    Some(Release {
        version: version.to_owned(),
        title: owned(title),
        url: text(row, "html_url")?.to_owned(),
        at: OffsetDateTime::parse(day, &Rfc3339).ok()?,
    })
}

fn owned(value: Option<&str>) -> Option<String> {
    value.map(str::to_owned)
}

fn or_empty(value: Option<&str>) -> String {
    value.unwrap_or_default().to_owned()
}

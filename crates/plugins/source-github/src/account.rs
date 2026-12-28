// SPDX-License-Identifier: Apache-2.0
//! The steps of the connected account. Everything here goes out with the token a person connected, so it shows on
//! GitHub as their own action, and nothing goes out without it. A step GitHub refuses carries the old sentence and the
//! old retry flag; one that can be retried leaves nothing half done.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use ever_pinler_core::contract::{Answer, Nothing};
use ever_pinler_plugin_api::outbound::{HttpAnswer, Method};
use ever_pinler_source_control_api::{
    BranchIn, DeleteFile, EnsureBranch, FileAt, FindIssue, FindPull, Head, Identity, Missing,
    OpenIssue, OpenPull, Permissions, PullIn, PullState, RenamePull, Repository, Step, StoredFile,
    ThreadRef, WriteFile, checked_path,
};
use serde_json::{Value, json};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use crate::wire::{
    GITHUB, Wire, decoded, is_set, json, part, parts, read_failure, repository, rows, text,
};

/// Issues of one account a repeated send looks through.
const ISSUES: u64 = 100;

impl Wire {
    /// The token, or the refusal GitHub gives a call without one.
    fn connected(&self, step: &Step) -> Answer<&str> {
        self.token().ok_or_else(|| GITHUB.refused(401, step))
    }

    /// The address of a repository. One that is not `owner/name` is not there.
    fn route(name: &str, step: &Step) -> Answer<String> {
        repository(name).ok_or_else(|| GITHUB.refused(404, step))
    }

    /// A step: the answer of a success, the old refusal of any other status.
    async fn step(
        &self,
        method: Method,
        route: &str,
        body: Option<&Value>,
        step: &Step,
    ) -> Answer<HttpAnswer> {
        let token = self.connected(step)?;
        let answer = self.call(token, method, route, body).await?;
        if !answer.is_success() {
            return Err(GITHUB.refused(answer.status, step));
        }
        Ok(answer)
    }

    /// The account of the token and its scopes. A refused token is told apart from a host that could not answer.
    pub(crate) async fn identify(&self) -> Answer<Identity> {
        let token = self.token().ok_or_else(|| GITHUB.token_refused())?;
        let sent = self.send(token, Method::Get, "/user", None).await?;
        let answer = sent.map_err(read_failure)?;
        if answer.status == 401 {
            return Err(GITHUB.token_refused());
        }
        if !answer.is_success() {
            return Err(GITHUB.token_check_failed());
        }
        let user = json(&answer);
        let login = text(&user, "login").ok_or_else(|| GITHUB.no_account())?;
        let scopes = answer.header("x-oauth-scopes").unwrap_or_default();
        let scopes = scopes
            .split(',')
            .map(str::trim)
            .filter(|scope| !scope.is_empty());
        Ok(Identity {
            login: login.to_owned(),
            scopes: scopes.map(str::to_owned).collect(),
        })
    }

    /// What the account may do on a repository. Nothing when it is not there or the account cannot see it: GitHub
    /// answers 404 to both.
    pub(crate) async fn permissions(&self, name: &str) -> Answer<Option<Permissions>> {
        let step = Step::Read(name.to_owned());
        let Some(route) = repository(name) else {
            return Ok(None);
        };
        let token = self.connected(&step)?;
        let answer = self.call(token, Method::Get, &route, None).await?;
        if answer.status == 404 {
            return Ok(None);
        }
        if !answer.is_success() {
            return Err(GITHUB.refused(answer.status, &step));
        }
        let row = json(&answer);
        let default_branch = row["default_branch"].as_str();
        let default_branch =
            default_branch.ok_or_else(|| GITHUB.incomplete(Missing::DefaultBranch))?;
        Ok(Some(Permissions {
            default_branch: default_branch.to_owned(),
            can_push: row["permissions"]["push"] == Value::Bool(true),
            private: row["private"] == Value::Bool(true),
        }))
    }

    /// The fork of the account. GitHub gives back the one it has.
    pub(crate) async fn fork(&self, name: &str) -> Answer<Repository> {
        let step = Step::Fork(name.to_owned());
        let route = Self::route(name, &step)?;
        let body = json!({ "default_branch_only": true });
        let forks = format!("{route}/forks");
        let row = json(&self.step(Method::Post, &forks, Some(&body), &step).await?);
        let forked = row["full_name"]
            .as_str()
            .ok_or_else(|| GITHUB.incomplete(Missing::Fork))?;
        Ok(Repository {
            repository: forked.to_owned(),
        })
    }

    pub(crate) async fn branch_head(&self, request: BranchIn) -> Answer<Head> {
        let step = request.step();
        let route = Self::route(&request.repository, &step)?;
        let branch = format!("{route}/branches/{}", part(&request.branch));
        let row = json(&self.step(Method::Get, &branch, None, &step).await?);
        let sha = row["commit"]["sha"].as_str();
        let sha = sha.ok_or_else(|| GITHUB.incomplete(Missing::BranchHead))?;
        Ok(Head {
            branch: request.branch,
            sha: sha.to_owned(),
        })
    }

    /// A branch that is there is kept as it is, so a repeated send writes to the same branch. A fork made long ago
    /// lacks the list's latest commit until it is brought up to date, which happens only when the branch cannot be
    /// made.
    pub(crate) async fn ensure_branch(&self, request: EnsureBranch) -> Answer<Nothing> {
        let step = request.step();
        let route = Self::route(&request.repository, &step)?;
        let named = parts(&request.branch).ok_or_else(|| GITHUB.refused(422, &step))?;
        let token = self.connected(&step)?;
        let refs = format!("{route}/git/refs");
        let body = json!({ "ref": format!("refs/heads/{}", request.branch), "sha": request.sha });
        let mut made = self.call(token, Method::Post, &refs, Some(&body)).await?;
        if made.status == 422 {
            let existing = format!("{route}/git/ref/heads/{named}");
            let found = self.call(token, Method::Get, &existing, None).await?;
            if found.is_success() {
                return Ok(Nothing {});
            }
            let update = json!({ "branch": request.default_branch });
            let merge = format!("{route}/merge-upstream");
            let synced = self
                .call(token, Method::Post, &merge, Some(&update))
                .await?;
            if !synced.is_success() {
                let fork = Step::UpdateFork(request.repository.clone());
                return Err(GITHUB.refused(synced.status, &fork));
            }
            made = self.call(token, Method::Post, &refs, Some(&body)).await?;
        }
        if !made.is_success() {
            return Err(GITHUB.refused(made.status, &step));
        }
        Ok(Nothing {})
    }

    pub(crate) async fn read_file(&self, request: FileAt) -> Answer<Option<StoredFile>> {
        checked_path(&request.path)?;
        let step = request.step();
        let route = Self::route(&request.repository, &step)?;
        let contents = parts(&request.path).unwrap_or_default();
        let at = format!(
            "{route}/contents/{contents}?ref={}",
            part(&request.reference)
        );
        let token = self.connected(&step)?;
        let answer = self.call(token, Method::Get, &at, None).await?;
        if answer.status == 404 {
            return Ok(None);
        }
        if !answer.is_success() {
            return Err(GITHUB.refused(answer.status, &step));
        }
        let row = json(&answer);
        let sha = row["sha"]
            .as_str()
            .ok_or_else(|| GITHUB.incomplete(Missing::File))?;
        let encoded = row["content"]
            .as_str()
            .filter(|_| row["encoding"] == "base64");
        Ok(Some(StoredFile {
            sha: sha.to_owned(),
            content: encoded.and_then(decoded),
        }))
    }

    pub(crate) async fn write_file(&self, request: WriteFile) -> Answer<Nothing> {
        checked_path(&request.path)?;
        let step = request.step();
        let route = Self::route(&request.repository, &step)?;
        let contents = parts(&request.path).unwrap_or_default();
        let mut body = json!({
            "message": request.message,
            "branch": request.branch,
            "content": STANDARD.encode(request.content.as_bytes()),
        });
        if let Some(sha) = request.sha.filter(|sha| !sha.is_empty()) {
            body["sha"] = Value::String(sha);
        }
        let written = format!("{route}/contents/{contents}");
        self.step(Method::Put, &written, Some(&body), &step).await?;
        Ok(Nothing {})
    }

    pub(crate) async fn delete_file(&self, request: DeleteFile) -> Answer<Nothing> {
        checked_path(&request.path)?;
        let step = request.step();
        let route = Self::route(&request.repository, &step)?;
        let contents = parts(&request.path).unwrap_or_default();
        let body =
            json!({ "branch": request.branch, "message": request.message, "sha": request.sha });
        let removed = format!("{route}/contents/{contents}");
        self.step(Method::Delete, &removed, Some(&body), &step)
            .await?;
        Ok(Nothing {})
    }

    /// The newest pull request of a head, open or closed.
    pub(crate) async fn find_pull(&self, request: FindPull) -> Answer<Option<ThreadRef>> {
        let step = request.step();
        let route = Self::route(&request.repository, &step)?;
        let query = format!("state=all&per_page=1&head={}", part(&request.head));
        let pulls = format!("{route}/pulls?{query}");
        let found = rows(json(&self.step(Method::Get, &pulls, None, &step).await?));
        let first = found.into_iter().next().filter(|row| !row.is_null());
        first.as_ref().map(thread).transpose()
    }

    /// A pull request from a fork lets the list's maintainers fix it up. One from a branch of the same repository
    /// needs no such grant.
    pub(crate) async fn open_pull(&self, request: OpenPull) -> Answer<ThreadRef> {
        let step = request.step();
        let route = Self::route(&request.repository, &step)?;
        let mut body = json!({
            "title": request.title,
            "body": request.body,
            "head": request.head,
            "base": request.base,
        });
        if request.from_fork {
            body["maintainer_can_modify"] = Value::Bool(true);
        }
        let pulls = format!("{route}/pulls");
        thread(&json(
            &self.step(Method::Post, &pulls, Some(&body), &step).await?,
        ))
    }

    pub(crate) async fn pull_state(&self, request: PullIn) -> Answer<PullState> {
        let step = request.step();
        let route = Self::route(&request.repository, &step)?;
        let pull = format!("{route}/pulls/{}", request.number);
        let row = json(&self.step(Method::Get, &pull, None, &step).await?);
        Ok(PullState {
            open: row["state"] == "open",
            branch: row["head"]["ref"].as_str().map(str::to_owned),
            base: row["base"]["ref"].as_str().map(str::to_owned),
        })
    }

    pub(crate) async fn rename_pull(&self, request: RenamePull) -> Answer<Nothing> {
        let step = request.step();
        let route = Self::route(&request.repository, &step)?;
        let pull = format!("{route}/pulls/{}", request.number);
        let body = json!({ "title": request.title });
        self.step(Method::Patch, &pull, Some(&body), &step).await?;
        Ok(Nothing {})
    }

    /// The issue this account opened with this title since the moment, among its newest, to find one a repeated send
    /// already opened.
    pub(crate) async fn find_issue(&self, request: FindIssue) -> Answer<Option<ThreadRef>> {
        let step = request.step();
        let route = Self::route(&request.repository, &step)?;
        let query = format!(
            "state=all&per_page={ISSUES}&creator={}",
            part(&request.login)
        );
        let issues = format!("{route}/issues?{query}");
        let found = json(&self.step(Method::Get, &issues, None, &step).await?);
        let Value::Array(found) = found else {
            return Ok(None);
        };
        let Ok(since) = OffsetDateTime::parse(&request.since, &Rfc3339) else {
            return Ok(None);
        };
        let opened = |row: &&Value| {
            let created = row["created_at"].as_str();
            let created = created.and_then(|created| OffsetDateTime::parse(created, &Rfc3339).ok());
            created.is_some_and(|created| created >= since)
        };
        let titled = |row: &&Value| row["title"] == request.title.as_str();
        let issue = |row: &&Value| !is_set(&row["pull_request"]);
        let matched = found.iter().filter(titled).filter(issue).find(opened);
        matched.map(thread).transpose()
    }

    pub(crate) async fn open_issue(&self, request: OpenIssue) -> Answer<ThreadRef> {
        let step = request.step();
        let route = Self::route(&request.repository, &step)?;
        let body = json!({ "title": request.title, "body": request.body });
        let issues = format!("{route}/issues");
        thread(&json(
            &self.step(Method::Post, &issues, Some(&body), &step).await?,
        ))
    }
}

/// The address and number of a pull request or an issue, with its title where GitHub sent one.
fn thread(row: &Value) -> Answer<ThreadRef> {
    let url = row["html_url"].as_str();
    let number = row["number"].as_u64();
    let (Some(url), Some(number)) = (url, number) else {
        return Err(GITHUB.incomplete(Missing::Address));
    };
    Ok(ThreadRef {
        url: url.to_owned(),
        number,
        title: row["title"].as_str().map(str::to_owned),
    })
}

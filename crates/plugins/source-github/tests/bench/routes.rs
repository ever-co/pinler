// SPDX-License-Identifier: Apache-2.0
//! The routes of the made-up API, answered as GitHub answers them.

use std::collections::BTreeMap;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use ever_pinler_plugin_api::outbound::Method;
use serde_json::{Value, json};

use super::{
    Asked, CREATED, LOGIN, ORIGIN, Repo, Row, Said, World, not_found, said, unprocessable,
};

impl World {
    pub(super) fn answer(&mut self, asked: &Asked) -> Said {
        let parts: Vec<&str> = asked.parts.iter().map(String::as_str).collect();
        match parts.as_slice() {
            ["user"] => user(asked),
            ["search", "issues"] => self.search(asked),
            ["repos", owner, name, rest @ ..] => {
                let changes = asked.method != Method::Get;
                if changes && !asked.is_account() {
                    return said(401, json!({ "message": "Bad credentials" }));
                }
                self.in_repository(asked, &format!("{owner}/{name}"), rest)
            }
            _ => panic!("the made-up API has no route {:?}", asked.parts),
        }
    }

    fn in_repository(&mut self, asked: &Asked, name: &str, rest: &[&str]) -> Said {
        if !self.repos.contains_key(name) {
            return not_found();
        }
        match (asked.method, rest) {
            (Method::Get, []) => self.described(asked, name),
            (Method::Get, ["releases"]) => releases(asked, name),
            (Method::Get, ["contributors"]) => contributors(asked, name),
            (Method::Get, ["contents", path @ ..]) => self.file(asked, name, &path.join("/")),
            (Method::Put, ["contents", path @ ..]) => self.write(asked, name, &path.join("/")),
            (Method::Delete, ["contents", path @ ..]) => self.remove(asked, name, &path.join("/")),
            (Method::Get, ["branches", branch]) => self.branch(name, branch),
            (Method::Post, ["forks"]) => self.fork(name),
            (Method::Post, ["git", "refs"]) => self.make_ref(asked, name),
            (Method::Get, ["git", "ref", "heads", branch @ ..]) => {
                self.find_ref(name, &branch.join("/"))
            }
            (Method::Post, ["merge-upstream"]) => self.merge_upstream(asked, name),
            (Method::Get, ["pulls" | "issues"]) => self.list(asked, name, rest[0] == "pulls"),
            (Method::Post, ["pulls"]) => self.open_pull(asked, name),
            (Method::Post, ["issues"]) => self.open_issue(asked, name),
            (Method::Get, ["pulls" | "issues", number]) => {
                self.thread(name, number, rest[0] == "pulls")
            }
            (Method::Patch, ["pulls", number]) => self.rename(asked, name, number),
            (Method::Get, ["pulls", _, "reviews"] | ["issues", _, "comments"]) => {
                said(200, json!([]))
            }
            _ => panic!(
                "the made-up API has no route {:?} {name} {rest:?}",
                asked.method
            ),
        }
    }

    fn repo(&mut self, name: &str) -> &mut Repo {
        self.repos
            .get_mut(name)
            .expect("a repository that is there")
    }

    fn described(&mut self, asked: &Asked, name: &str) -> Said {
        let repo = self.repo(name);
        let owner = name.split('/').next().unwrap_or_default();
        let push = asked.is_account() && owner == LOGIN;
        said(
            200,
            json!({
                "full_name": name,
                "default_branch": repo.default_branch,
                "stargazers_count": 12,
                "forks_count": 3,
                "open_issues_count": 5,
                "license": { "spdx_id": "MIT", "name": "MIT License" },
                "archived": false,
                "created_at": "2020-01-02T00:00:00Z",
                "pushed_at": CREATED,
                "private": false,
                "permissions": { "push": push },
            }),
        )
    }

    /// The commit a branch or a commit names.
    fn commit_at(&mut self, name: &str, reference: Option<&String>) -> Option<String> {
        let repo = self.repo(name);
        let branch = reference
            .cloned()
            .unwrap_or_else(|| repo.default_branch.clone());
        let head = repo.branches.get(&branch).cloned();
        head.or_else(|| self.commits.contains_key(&branch).then_some(branch))
    }

    fn file(&mut self, asked: &Asked, name: &str, path: &str) -> Said {
        let Some(commit) = self.commit_at(name, asked.query.get("ref")) else {
            return not_found();
        };
        let Some((version, text)) = self.commits[&commit].get(path).cloned() else {
            return not_found();
        };
        said(
            200,
            json!({
                "type": "file",
                "path": path,
                "sha": version,
                "size": text.len(),
                "encoding": "base64",
                "content": STANDARD.encode(text.as_bytes()),
            }),
        )
    }

    /// A new commit on a branch with the files changed.
    fn change(
        &mut self,
        name: &str,
        branch: &str,
        files: BTreeMap<String, (String, String)>,
    ) -> String {
        let commit = self.commit(files);
        let repo = self.repo(name);
        repo.known.insert(commit.clone());
        repo.branches.insert(branch.to_owned(), commit.clone());
        commit
    }

    fn write(&mut self, asked: &Asked, name: &str, path: &str) -> Said {
        let branch = asked.body["branch"].as_str().unwrap_or_default().to_owned();
        let Some(commit) = self.repo(name).branches.get(&branch).cloned() else {
            return not_found();
        };
        let mut files = self.commits[&commit].clone();
        let given = asked.body["sha"].as_str();
        if let Some((version, _)) = files.get(path) {
            let Some(given) = given else {
                return unprocessable("\"sha\" wasn't supplied.");
            };
            if given != version {
                return said(409, json!({ "message": "is at another version" }));
            }
        }
        let encoded = asked.body["content"].as_str().unwrap_or_default();
        let text = String::from_utf8(STANDARD.decode(encoded).expect("base64")).expect("text");
        let version = self.version();
        let created = files
            .insert(path.to_owned(), (version.clone(), text))
            .is_none();
        let commit = self.change(name, &branch, files);
        let status = if created { 201 } else { 200 };
        said(
            status,
            json!({ "content": { "sha": version }, "commit": { "sha": commit } }),
        )
    }

    fn remove(&mut self, asked: &Asked, name: &str, path: &str) -> Said {
        let branch = asked.body["branch"].as_str().unwrap_or_default().to_owned();
        let Some(commit) = self.repo(name).branches.get(&branch).cloned() else {
            return not_found();
        };
        let mut files = self.commits[&commit].clone();
        let Some((version, _)) = files.remove(path) else {
            return not_found();
        };
        if asked.body["sha"].as_str() != Some(version.as_str()) {
            return said(409, json!({ "message": "is at another version" }));
        }
        let commit = self.change(name, &branch, files);
        said(200, json!({ "content": null, "commit": { "sha": commit } }))
    }

    fn branch(&mut self, name: &str, branch: &str) -> Said {
        let head = self.repo(name).branches.get(branch).cloned();
        let Some(head) = head else {
            return not_found();
        };
        said(200, json!({ "name": branch, "commit": { "sha": head } }))
    }

    /// The fork of the account, with the default branch only. The one it has comes back.
    fn fork(&mut self, name: &str) -> Said {
        let list = name.split('/').nth(1).unwrap_or_default();
        let forked = format!("{LOGIN}/{list}");
        if !self.repos.contains_key(&forked) {
            let upstream = self.repo(name).clone();
            let main = upstream.default_branch.clone();
            let head = upstream.branches[&main].clone();
            let fork = Repo {
                default_branch: main.clone(),
                known: upstream.known.clone(),
                branches: BTreeMap::from([(main, head)]),
                parent: Some(name.to_owned()),
                threads: Vec::new(),
            };
            self.repos.insert(forked.clone(), fork);
        }
        said(202, json!({ "full_name": forked }))
    }

    fn make_ref(&mut self, asked: &Asked, name: &str) -> Said {
        let full = asked.body["ref"].as_str().unwrap_or_default();
        let branch = full.strip_prefix("refs/heads/").unwrap_or(full).to_owned();
        let sha = asked.body["sha"].as_str().unwrap_or_default().to_owned();
        if self.repo(name).branches.contains_key(&branch) {
            return unprocessable("Reference already exists");
        }
        if !self.repo(name).known.contains(&sha) {
            return unprocessable("Object does not exist");
        }
        self.repo(name).branches.insert(branch, sha.clone());
        said(201, json!({ "ref": full, "object": { "sha": sha } }))
    }

    fn find_ref(&mut self, name: &str, branch: &str) -> Said {
        let head = self.repo(name).branches.get(branch).cloned();
        let Some(head) = head else {
            return not_found();
        };
        said(
            200,
            json!({ "ref": format!("refs/heads/{branch}"), "object": { "sha": head } }),
        )
    }

    fn merge_upstream(&mut self, asked: &Asked, name: &str) -> Said {
        let branch = asked.body["branch"].as_str().unwrap_or_default().to_owned();
        let Some(parent) = self.repo(name).parent.clone() else {
            return unprocessable("This repository is not a fork");
        };
        let upstream = self.repo(&parent).clone();
        let Some(head) = upstream.branches.get(&branch).cloned() else {
            return unprocessable("There is no such branch upstream");
        };
        let fork = self.repo(name);
        fork.known.extend(upstream.known);
        fork.branches.insert(branch, head);
        said(200, json!({ "merge_type": "fast-forward" }))
    }

    /// Pull requests by head, or issues by the account that opened them, pull requests among them. Newest first.
    fn list(&mut self, asked: &Asked, name: &str, pulls: bool) -> Said {
        let per_page: usize = asked
            .query
            .get("per_page")
            .and_then(|page| page.parse().ok())
            .unwrap_or(30);
        let mut threads = self.repo(name).threads.clone();
        threads.reverse();
        let fits = |row: &Row| match (pulls, &row.pull) {
            (true, Some((label, _, _))) => asked.query.get("head").is_none_or(|head| head == label),
            (true, None) => false,
            (false, _) => asked
                .query
                .get("creator")
                .is_none_or(|creator| *creator == row.creator),
        };
        let found = threads.iter().filter(|row| fits(row)).take(per_page);
        let rows: Vec<Value> = found
            .map(|row| described_thread(name, row, !pulls))
            .collect();
        said(200, Value::Array(rows))
    }

    fn open_pull(&mut self, asked: &Asked, name: &str) -> Said {
        let head = asked.body["head"].as_str().unwrap_or_default().to_owned();
        let (owner, branch) = head.split_once(':').unwrap_or((LOGIN, head.as_str()));
        let list = name.split('/').nth(1).unwrap_or_default();
        let from = format!("{owner}/{list}");
        let has_branch = self
            .repos
            .get(&from)
            .is_some_and(|repo| repo.branches.contains_key(branch));
        if !has_branch {
            return unprocessable("The head branch is not there");
        }
        let repo = self.repo(name);
        let open = repo
            .threads
            .iter()
            .any(|row| row.open && row.pull.as_ref().is_some_and(|pull| pull.0 == head));
        if open {
            return unprocessable("A pull request already exists");
        }
        let base = asked.body["base"].as_str().unwrap_or_default().to_owned();
        let row = Row {
            number: repo.threads.len() as u64 + 1,
            title: asked.body["title"].as_str().unwrap_or_default().to_owned(),
            creator: LOGIN.to_owned(),
            open: true,
            pull: Some((head.clone(), branch.to_owned(), base)),
        };
        repo.threads.push(row.clone());
        said(201, described_thread(name, &row, false))
    }

    fn open_issue(&mut self, asked: &Asked, name: &str) -> Said {
        let repo = self.repo(name);
        let row = Row {
            number: repo.threads.len() as u64 + 1,
            title: asked.body["title"].as_str().unwrap_or_default().to_owned(),
            creator: LOGIN.to_owned(),
            open: true,
            pull: None,
        };
        repo.threads.push(row.clone());
        said(201, described_thread(name, &row, false))
    }

    fn thread(&mut self, name: &str, number: &str, pull: bool) -> Said {
        let number: u64 = number.parse().unwrap_or_default();
        let repo = self.repo(name);
        let found = repo
            .threads
            .iter()
            .find(|row| row.number == number && (!pull || row.pull.is_some()));
        found.map_or_else(not_found, |row| {
            said(200, described_thread(name, row, !pull))
        })
    }

    fn rename(&mut self, asked: &Asked, name: &str, number: &str) -> Said {
        let number: u64 = number.parse().unwrap_or_default();
        let title = asked.body["title"].as_str().unwrap_or_default().to_owned();
        let repo = self.repo(name);
        let found = repo
            .threads
            .iter_mut()
            .find(|row| row.number == number && row.pull.is_some());
        let Some(row) = found else {
            return not_found();
        };
        row.title = title;
        let row = row.clone();
        said(200, described_thread(name, &row, false))
    }

    /// Pull requests of a repository whose title holds the quoted term.
    fn search(&mut self, asked: &Asked) -> Said {
        let query = asked.query.get("q").cloned().unwrap_or_default();
        let repository = query
            .strip_prefix("repo:")
            .and_then(|rest| rest.split(' ').next())
            .unwrap_or_default();
        let term = query.split('"').nth(1).unwrap_or_default().to_lowercase();
        let per_page: usize = asked
            .query
            .get("per_page")
            .and_then(|page| page.parse().ok())
            .unwrap_or(30);
        let threads = self
            .repos
            .get(repository)
            .map_or_default(|repo| repo.threads.clone());
        let named = threads
            .iter()
            .filter(|row| row.pull.is_some() && row.title.to_lowercase().contains(&term));
        let items: Vec<Value> = named
            .take(per_page)
            .map(|row| described_thread(repository, row, true))
            .collect();
        said(200, json!({ "total_count": items.len(), "items": items }))
    }
}

/// Two releases and a draft, which only somebody who may write sees. The newest come first.
fn releases(asked: &Asked, name: &str) -> Said {
    let release = |version: &str, title: Value, day: Value| {
        json!({
            "tag_name": version,
            "name": title,
            "html_url": format!("{ORIGIN}/{name}/releases/tag/{version}"),
            "published_at": day,
            "author": { "login": "grace-example" },
            "body": "Thanks to @grace-example.",
        })
    };
    let all = [
        release("v2.1", json!("v2.1"), Value::Null),
        release("v2.0", json!("Autumn"), json!("2026-06-01T00:00:00Z")),
        release("v1.0", Value::Null, json!("2025-01-15T00:00:00Z")),
    ];
    let asked_for: usize = asked.query["per_page"].parse().expect("a number");
    // A draft counts for nobody who may not write, so it takes no place on the page.
    let drafts = usize::from(asked_for > 1);
    let shown = all.into_iter().skip(1 - drafts).take(asked_for + drafts);
    said(200, Value::Array(shown.collect()))
}

/// Forty people sent a change. One of them stands on each page.
fn contributors(asked: &Asked, name: &str) -> Said {
    assert_eq!(asked.query.get("per_page").map(String::as_str), Some("1"));
    let address = format!("https://api.github.com/repos/{name}/contributors?per_page=1");
    let link = format!("<{address}&page=2>; rel=\"next\", <{address}&page=40>; rel=\"last\"");
    Said {
        headers: vec![("link".to_owned(), link)],
        ..said(
            200,
            json!([{ "login": "grace-example", "contributions": 7 }]),
        )
    }
}

/// The account of the connected token, with its scopes.
fn user(asked: &Asked) -> Said {
    if !asked.is_account() {
        return said(401, json!({ "message": "Bad credentials" }));
    }
    Said {
        headers: vec![(
            "x-oauth-scopes".to_owned(),
            "public_repo, read:user".to_owned(),
        )],
        ..said(200, json!({ "login": LOGIN, "type": "User" }))
    }
}

/// A pull request or an issue as GitHub describes it. In a list of issues a pull request says that it is one.
fn described_thread(name: &str, row: &Row, among_issues: bool) -> Value {
    let kind = if row.pull.is_some() { "pull" } else { "issues" };
    let mut described = json!({
        "number": row.number,
        "title": row.title,
        "html_url": format!("{ORIGIN}/{name}/{kind}/{}", row.number),
        "state": if row.open { "open" } else { "closed" },
        "user": { "login": row.creator, "type": "User" },
        "created_at": CREATED,
        "merged_at": null,
    });
    if let Some((label, branch, base)) = &row.pull {
        described["head"] = json!({ "label": label, "ref": branch });
        described["base"] = json!({ "ref": base });
        if among_issues {
            described["pull_request"] = json!({ "merged_at": null });
        }
    }
    described
}

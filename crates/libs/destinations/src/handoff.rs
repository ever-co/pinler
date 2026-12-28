// SPDX-License-Identifier: Apache-2.0
//! What a person or their own agent does with an approved entry, and what the address they bring back counts as.
//!
//! Pinler never sends a form, never signs in and never makes an account: it hands the entry over with the page to send
//! it on. A route for agents is called only with the customer's own key, after the customer confirmed this entry.

pub use ever_pinler_destination_api::Receipt;
use ever_pinler_destination_api::{IssueText, Method, PreparedChange};
use regex::RegexBuilder;
use url::Url;
use url::form_urlencoded::Serializer;

use crate::registry::{MCP_REGISTRY_ORIGIN, mcp_listing_url};
use crate::render::encode_component;

/// Browsers and GitHub refuse very long addresses, so a prefilled link longer than this falls back to the plain page.
const LONGEST_LINK: usize = 8000;

/// A page on GitHub. A file or folder name may hold a space, # or ?, which would end the path of the link early.
fn github(parts: &[&str]) -> String {
    let joined = parts.join("/");
    let segments: Vec<String> = joined.split('/').map(encode_component).collect();
    format!("https://github.com/{}", segments.join("/"))
}

fn prefilled(page: String, query: &[(&str, &str)]) -> String {
    let mut serializer = Serializer::new(String::new());
    for (name, value) in query {
        serializer.append_pair(name, value);
    }
    let link = format!("{page}?{}", serializer.finish());
    if link.len() > LONGEST_LINK {
        return page;
    }
    link
}

fn issue_link(issue: &IssueText) -> String {
    let mut query = vec![
        ("title", issue.title.as_str()),
        ("body", issue.body.as_str()),
    ];
    if let Some(form) = issue.form.as_deref() {
        query.push(("template", form));
    }
    prefilled(github(&[&issue.repository, "issues", "new"]), &query)
}

fn new_file_link(repository: &str, branch: &str, file: &str, content: &str) -> String {
    let (folder, name) = match file.rfind('/') {
        Some(slash) => file.split_at(slash + 1),
        None => ("", file),
    };
    let query = [("filename", name), ("value", content)];
    prefilled(github(&[repository, "new", branch, folder]), &query)
}

/// The page where the person sends the prepared change by hand, with as much of it filled in as GitHub allows.
#[must_use]
pub fn manual_link(change: &PreparedChange) -> Option<String> {
    if let Some(form) = &change.form {
        return Some(form.url.clone());
    }
    if let Some(issue) = &change.issue {
        return Some(issue_link(issue));
    }
    let (repository, file, base) = (
        change.repository.as_deref()?,
        change.file.as_deref()?,
        change.base.as_ref()?,
    );
    if let Some(content) = change.content.as_deref() {
        return Some(new_file_link(repository, &base.branch, file, content));
    }
    Some(github(&[repository, "edit", &base.branch, file]))
}

/// The number in the address of a pull request or an issue of this repository, in any letter case.
fn numbered(url: &str, repository: &str, kind: &str) -> Option<u64> {
    let pattern = format!(
        r"^https://github\.com/{}/{kind}/(\d+)/?$",
        regex::escape(repository)
    );
    let pattern = RegexBuilder::new(&pattern)
        .case_insensitive(true)
        .build()
        .ok()?;
    let found = pattern.captures(url)?;
    found.get(1)?.as_str().parse().ok()
}

fn example(repository: &str, kind: &str) -> String {
    format!("https://github.com/{repository}/{kind}/123")
}

/// The host of an `https` address in lower case, without `www.`.
#[must_use]
pub fn site_host(url: &str) -> Option<String> {
    let address = Url::parse(url).ok()?;
    if address.scheme() != "https" {
        return None;
    }
    let host = address.host_str()?.to_lowercase();
    let host = host.strip_prefix("www.").map(str::to_owned).unwrap_or(host);
    Some(host)
}

/// A page on the destination's own site or one of its subdomains. Pinler reads listing pages only there.
#[must_use]
pub fn on_site(url: &str, site: &str) -> bool {
    let (Some(host), Some(own)) = (site_host(url), site_host(site)) else {
        return false;
    };
    host == own || host.ends_with(&format!(".{own}"))
}

/// The host and path of an `https` address, whatever its query or fragment.
fn page_of(url: &str) -> Option<String> {
    let host = site_host(url)?;
    let address = Url::parse(url).ok()?;
    Some(format!("{host}{}", address.path().trim_end_matches('/')))
}

/// The form's own page, such as its thank-you answer, is a confirmation, even when it sits on the destination's site.
fn on_form_page(change: &PreparedChange, url: &str) -> bool {
    let Some(form) = &change.form else {
        return false;
    };
    let page = page_of(url);
    page.is_some() && page == page_of(&form.url)
}

/// The registry's address of the server, in whichever version of its API the agent read it from.
fn names_server(url: &str, name: &str) -> bool {
    let Ok(address) = Url::parse(url) else {
        return false;
    };
    if address.origin().ascii_serialization() != MCP_REGISTRY_ORIGIN {
        return false;
    }
    let decoded = percent_decoded(address.path()).to_lowercase();
    let server = format!("/servers/{}", name.to_lowercase());
    decoded.ends_with(&server) || decoded.contains(&format!("{server}/"))
}

fn percent_decoded(path: &str) -> String {
    let query = format!("p={}", path.replace('+', "%2B"));
    let mut pairs = url::form_urlencoded::parse(query.as_bytes());
    let first = pairs.next().map(|(_, value)| value.into_owned());
    first.unwrap_or_default()
}

/// What an address a person brought back counts as, or the sentence that says what address to give. A recorded address
/// must be on the destination itself, so one from another repository cannot mark the entry as sent.
///
/// # Errors
///
/// The sentence for an address that is not the destination's.
pub fn receipt_for(
    change: &PreparedChange,
    url: &str,
    site: Option<&str>,
) -> Result<Receipt, String> {
    let thread = |repository: &str, kind: &str, receipt: &str| {
        let Some(number) = numbered(url, repository, kind) else {
            let what = if kind == "pull" {
                "pull request"
            } else {
                "issue"
            };
            let example = example(repository, kind);
            return Err(format!(
                "Give the address of the {what} on {repository}, such as {example}."
            ));
        };
        let url = github(&[repository, kind, &number.to_string()]);
        let kind = receipt.to_owned();
        Ok(Receipt {
            kind,
            url,
            number: Some(number),
        })
    };
    match (
        change.method,
        change.repository.as_deref(),
        change.issue.as_ref(),
    ) {
        (Method::GithubPullRequest, Some(repository), _) => {
            return thread(repository, "pull", "pull-request");
        }
        (Method::GithubIssue, _, Some(issue)) => {
            return thread(&issue.repository, "issues", "issue");
        }
        _ => {}
    }
    if matches!(change.method, Method::WebForm | Method::AgentApi) {
        if !url.starts_with("https://") {
            return Err(
                "Give the https address of the listing or of the confirmation page.".to_owned(),
            );
        }
        let listing = site.is_some_and(|site| on_site(url, site));
        let kind = if listing && !on_form_page(change, url) {
            "listing"
        } else {
            "form"
        };
        return Ok(Receipt {
            kind: kind.to_owned(),
            url: url.to_owned(),
            number: None,
        });
    }
    if let (Method::RegistryApi, Some(registry)) = (change.method, change.registry.as_ref()) {
        let listing = mcp_listing_url(&registry.name);
        if !names_server(url, &registry.name) {
            return Err(format!(
                "Give the registry address of {}, such as {listing}.",
                registry.name
            ));
        }
        return Ok(Receipt {
            kind: "listing".to_owned(),
            url: listing,
            number: None,
        });
    }
    Err(NO_ROUTE.to_owned())
}

/// The sentence for a destination nobody sends to.
pub const NO_ROUTE: &str =
    "This destination is not sent through a pull request, an issue, a form or a registry.";

/// One pull request or issue can be written with another letter case or a last slash, and stays the same receipt.
#[must_use]
pub fn same_receipt(recorded: &Receipt, given: &Receipt) -> bool {
    if recorded.kind != given.kind {
        return false;
    }
    match given.number {
        None => recorded.url == given.url,
        Some(number) => recorded.number == Some(number),
    }
}

fn pull_request_steps(change: &PreparedChange, repository: &str, base: &str) -> Vec<String> {
    let branch = change.branch.as_deref().unwrap_or_default();
    let file = change.file.as_deref().unwrap_or_default();
    let mut steps = vec![
        format!("Fork {repository} with your own GitHub login if you cannot push to it."),
        format!("Create the branch {branch} from {base}."),
    ];
    if change.content.is_some() {
        steps.push(format!(
            "Create the file {file} with exactly the prepared content."
        ));
    } else {
        let line = change
            .line
            .map_or_else(|| "null".to_owned(), |line| line.to_string());
        steps.push(format!(
            "In {file}, insert the prepared entry as line {line}, between the lines shown as before and after. Change nothing else."
        ));
    }
    steps.push(format!(
        "Commit, push and open a pull request against {base} with the prepared title and body."
    ));
    steps.push(format!(
        "If a pull request from {branch} is already open, record that one instead of opening another."
    ));
    steps
}

/// The registry trusts the GitHub login that owns the repository, so the person's agent publishes. Pinler never does.
fn registry_steps(name: &str) -> Vec<String> {
    vec![
        "Install mcp-publisher from the registry's releases if this machine does not have it.".to_owned(),
        format!("In the server's repository, add the ownership marker for {name}: \"mcpName\": \"{name}\" in package.json for npm, a line \"mcp-name: {name}\" in the README for PyPI, or the registry's name label on a container image. Publish that release."),
        "Run mcp-publisher init in the repository, then set name, description, repository and websiteUrl in server.json to the prepared content. Keep the version and packages it filled in from the release.".to_owned(),
        "Run mcp-publisher login github and sign in with the GitHub account that owns the repository, then run mcp-publisher publish.".to_owned(),
        format!("Call record_submission_result with {}.", mcp_listing_url(name)),
    ]
}

/// A route for agents is called with the customer's own key, after the customer confirmed this one entry.
fn agent_steps_of(change: &PreparedChange) -> Vec<String> {
    let Some(agent) = &change.agent else {
        return Vec::new();
    };
    let mut steps = vec![
        "Show the person the prepared entry and ask them to confirm this one submission. Without their yes, stop here.".to_owned(),
    ];
    for route in &agent.routes {
        let address = route.url.as_deref().unwrap_or(route.docs.as_str());
        let draft = if route.draft_only {
            " It makes a draft the person confirms on the site."
        } else {
            ""
        };
        steps.push(format!(
            "Call the {} route at {address} with the person's own key, as {} describes it.{draft}",
            route.kind, route.docs
        ));
    }
    steps
        .push("Call record_submission_result with the listing or confirmation address.".to_owned());
    steps
}

/// What an agent does with the person's own login or key. Pinler never receives either.
#[must_use]
pub fn agent_steps(change: &PreparedChange) -> Vec<String> {
    let record = "Call record_submission_result with the address you got.".to_owned();
    match change.method {
        Method::GithubPullRequest => {
            let (Some(repository), Some(base)) = (change.repository.as_deref(), change.base.as_ref()) else {
                return Vec::new();
            };
            let mut steps = pull_request_steps(change, repository, &base.branch);
            steps.push(record);
            steps
        }
        Method::GithubIssue => change.issue.as_ref().map_or_else(Vec::new, |issue| {
            vec![
                format!("Open an issue on {} with the prepared title and body.", issue.repository),
                record,
            ]
        }),
        Method::WebForm => change.form.as_ref().map_or_else(Vec::new, |form| {
            vec![
                format!("Open {} in the person's own browser and fill it in from the prepared entry and the profile.", form.url),
                "Let the person submit the form.".to_owned(),
                "Call record_submission_result with the listing or confirmation address.".to_owned(),
            ]
        }),
        Method::RegistryApi => change
            .registry
            .as_ref()
            .map_or_else(Vec::new, |registry| registry_steps(&registry.name)),
        Method::AgentApi => agent_steps_of(change),
        Method::None => Vec::new(),
    }
}

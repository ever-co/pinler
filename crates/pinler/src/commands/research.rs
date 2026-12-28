// SPDX-License-Identifier: Apache-2.0
//! `pinler audit`, `pinler rank` and `pinler keywords`: research in one command, followed until it ends.

use serde_json::{Value, json};
use url::Url;

use super::runs::{self, Planned, list, text};
use crate::args::{Audit, Keywords, Rank};
use crate::base::client::{Client, Request};
use crate::base::failure::{Failure, Kind, Outcome};
use crate::base::screen::{Block, Report};
use crate::base::settings::SavedProject;
use crate::base::table::Table;
use crate::base::view::cell;
use crate::session::{Session, projects};

/// The checks that need no key and no project.
const QUICK: [(&str, &str); 3] = [
    ("outline", "/v1/public-tools/outline"),
    ("canonical", "/v1/public-tools/canonical"),
    ("links", "/v1/public-tools/broken-links"),
];
/// How many broken links are named one by one.
const MOST_LINKS: usize = 20;

/// `pinler audit`.
pub(crate) fn audit(session: &Session, wanted: &Audit) -> Outcome {
    let address = page(&wanted.url)?;
    let client = session.client()?;
    if wanted.quick || !client.has_key() {
        return quick(session, client, &address, None);
    }
    let Some(project) = covering(session, client, &address, wanted.project.as_deref())? else {
        let note = "No project of yours covers this site, so this is the quick check of the page. \
                        `pinler projects add` makes one, and an audit of the whole site follows.";
        return quick(session, client, &address, Some(note));
    };
    let provider = runs::provider(client, "audit", wanted.provider.as_deref())?;
    let mut input = json!({ "url": address.as_str() });
    if let Some(pages) = wanted.pages {
        input["maxPages"] = json!(pages);
    }
    if wanted.sitemaps {
        input["discovery"] = json!("sitemaps");
    }
    let planned = Planned {
        project: &project,
        provider: &provider,
        capability: "audit",
        inputs: vec![input.clone()],
    };
    runs::agree(session, client, &planned)?;
    let run = match runs::start(client, &planned, &input) {
        Ok(run) => run,
        Err(failure) if failure.kind == Kind::Refused => {
            let note = "Your key may not start research, so this is the quick check of the page. \
                        A key with Research access audits the whole site.";
            return quick(session, client, &address, Some(note));
        }
        Err(failure) => return Err(failure),
    };
    if wanted.waiting.no_wait {
        return session.show(&started(&run));
    }
    let run = runs::follow(session, client, run, &wanted.waiting)?;
    session.show(&audited(&address, &project, &run))
}

/// The address of the page as a person types it.
fn page(typed: &str) -> Outcome<Url> {
    let has_scheme = typed.contains("://");
    let whole = if has_scheme {
        typed.to_owned()
    } else {
        format!("https://{typed}")
    };
    let address: Url = whole.parse().map_err(|_| wrong_page(typed))?;
    let is_web = matches!(address.scheme(), "http" | "https") && address.host_str().is_some();
    let is_web = is_web && address.username().is_empty() && address.password().is_none();
    if !is_web {
        return Err(wrong_page(typed));
    }
    Ok(address)
}

fn wrong_page(typed: &str) -> Failure {
    Failure::usage(format!("`{typed}` is not the address of a page."))
        .next("Give it as https://example.com/page.")
}

/// The project whose site holds the page: the named one, or the one whose domain covers its host.
fn covering(
    session: &Session,
    client: &Client,
    address: &Url,
    named: Option<&str>,
) -> Outcome<Option<SavedProject>> {
    if named.is_some() {
        return session.project(named).map(Some);
    }
    let host = address.host_str().unwrap_or_default().to_lowercase();
    let host = host.trim_start_matches("www.");
    let covers = |project: &&SavedProject| {
        let domain = project.domain.to_lowercase();
        let domain = domain.trim_start_matches("www.");
        host == domain || host.ends_with(&format!(".{domain}"))
    };
    let found = match projects(client) {
        Ok(all) => all.iter().find(covers).cloned(),
        Err(failure) if failure.kind == Kind::Refused => None,
        Err(failure) => return Err(failure),
    };
    Ok(found)
}

/// The quick check: the free checks of one page.
fn quick(session: &Session, client: &Client, address: &Url, note: Option<&str>) -> Outcome {
    let mut findings = Vec::new();
    let mut checks = serde_json::Map::new();
    let screen = session.screen();
    for (name, path) in QUICK {
        screen.progress(&format!("checking the {name} of {address}"));
        let request = Request::get(path).query("url", address.as_str());
        let answer = client.document(&request);
        let answer = match answer {
            Ok(answer) => answer,
            Err(failure) if failure.kind == Kind::Missing => continue,
            Err(failure) => {
                screen.progress_ends();
                return Err(failure);
            }
        };
        findings.extend(found_by(name, &answer));
        checks.insert(name.to_owned(), answer);
    }
    screen.progress_ends();
    if checks.is_empty() {
        return Err(Failure::new(
            Kind::Missing,
            "This server offers none of the free checks.",
        ));
    }
    let data = json!({
        "url": address.as_str(),
        "mode": "quick",
        "project": null,
        "run": null,
        "findings": findings,
        "checks": checks,
    });
    let mut report = Report::of(data).heading(format!("Quick check of {address}"));
    if let Some(note) = note {
        report = report.line(note);
    }
    session.show(&with_findings(report, &findings))
}

/// What one free check found, in the one form of findings.
fn found_by(check: &str, answer: &Value) -> Vec<Value> {
    let listed = list(answer, "findings").iter().map(|one| {
        json!({
            "severity": text(one, "severity"),
            "title": text(one, "message"),
            "detail": text(one, "code"),
            "url": text(answer, "finalUrl"),
            "check": check,
        })
    });
    let mut findings: Vec<Value> = listed.collect();
    let broken = list(answer, "links")
        .iter()
        .filter(|one| text(one, "outcome") == "broken");
    findings.extend(broken.take(MOST_LINKS).map(|one| {
        let status = one.get("status").map_or_default(cell);
        json!({
            "severity": "error",
            "title": format!("A broken link: {}", text(one, "url")),
            "detail": format!("{status} {}", text(one, "reason")).trim().to_owned(),
            "url": text(one, "url"),
            "check": check,
        })
    }));
    findings
}

/// The audit of a run in the one form of findings.
fn audited(address: &Url, project: &SavedProject, run: &Value) -> Report {
    let observations = list(run, "observations");
    let findings: Vec<Value> = list(run, "recommendations")
        .iter()
        .map(|one| {
            let mut evidence = list(one, "evidence").iter().filter_map(Value::as_u64);
            let first = evidence.find_map(|index| observations.get(usize::try_from(index).ok()?));
            json!({
                "severity": severity(&text(one, "priority")),
                "title": text(one, "title"),
                "detail": text(one, "reason"),
                "url": first.map_or_default(|one| text(one, "url")),
                "check": "audit",
            })
        })
        .collect();
    let data = json!({
        "url": address.as_str(),
        "mode": "run",
        "project": { "id": project.id, "name": project.name, "domain": project.domain },
        "run": run,
        "findings": findings,
    });
    let pages = observations
        .iter()
        .filter(|one| text(one, "kind").contains("page"))
        .count();
    let report = Report::of(data)
        .id(text(run, "id"))
        .heading(format!("Audit of {address}"))
        .facts([
            ("Project", format!("{} ({})", project.name, project.domain)),
            ("Run", text(run, "id")),
            (
                "Seen",
                format!("{} observations, {pages} about pages", observations.len()),
            ),
        ]);
    with_findings(report, &findings)
}

fn severity(priority: &str) -> &'static str {
    match priority {
        "high" => "error",
        "medium" => "warning",
        _ => "info",
    }
}

fn with_findings(report: Report, findings: &[Value]) -> Report {
    let wrong: Vec<&Value> = findings
        .iter()
        .filter(|one| text(one, "severity") != "ok")
        .collect();
    let passed = findings.len() - wrong.len();
    if wrong.is_empty() {
        return report.line(format!("Nothing to fix was found. {passed} checks passed."));
    }
    let mut table = Table::new(&["Severity", "Finding", "Detail"]);
    for one in &wrong {
        table.row([
            text(one, "severity"),
            text(one, "title"),
            text(one, "detail"),
        ]);
    }
    report
        .block(Block::Table(table))
        .block(Block::Gap)
        .line(format!(
            "{} to look at, {passed} checks passed.",
            wrong.len()
        ))
}

/// A run that goes on without the program.
fn started(run: &Value) -> Report {
    let id = text(run, "id");
    Report::of(run.clone()).id(&id).line(format!(
        "The run {id} started. `pinler runs follow {id}` waits for it."
    ))
}

/// `pinler rank`.
pub(crate) fn rank(session: &Session, wanted: &Rank) -> Outcome {
    let found = research(session, "rank", &wanted.keywords, &wanted.research)?;
    let Some(done) = found else {
        return Ok(());
    };
    let mut table = Table::new(&["Keyword", "#Position", "Page", "State"]);
    let mut rows = Vec::new();
    for run in &done {
        let seen = list(run, "observations")
            .iter()
            .find(|one| text(one, "kind") == "rank");
        let Some(seen) = seen else {
            continue;
        };
        let position = seen.get("value").filter(|value| !value.is_null());
        let state = seen
            .pointer("/details/state")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let position_text = position.map_or_else(|| "-".to_owned(), cell);
        table.row([
            text(seen, "label"),
            position_text,
            text(seen, "url"),
            state.to_owned(),
        ]);
        rows.push(json!({
            "keyword": text(seen, "label"),
            "position": position,
            "url": text(seen, "url"),
            "state": state,
            "runId": text(run, "id"),
        }));
    }
    let report = Report::list(rows).block(Block::Table(table));
    session.show(&report)
}

/// `pinler keywords`.
pub(crate) fn keywords(session: &Session, wanted: &Keywords) -> Outcome {
    if wanted.difficulty {
        return difficulty(session, wanted);
    }
    let found = research(session, "keywords", &wanted.seeds, &wanted.research)?;
    let Some(done) = found else {
        return Ok(());
    };
    let mut table = Table::new(&["Keyword", "#Volume", "#Difficulty", "Kind"]);
    let mut rows = Vec::new();
    for run in &done {
        for seen in list(run, "observations") {
            let detail = |name: &str| seen.pointer(&format!("/details/{name}")).cloned();
            let volume = detail("searchVolume").unwrap_or_default();
            let hardness = detail("difficulty").unwrap_or_default();
            table.row([
                text(seen, "label"),
                cell(&volume),
                cell(&hardness),
                text(seen, "kind"),
            ]);
            rows.push(json!({
                "keyword": text(seen, "label"),
                "searchVolume": volume,
                "difficulty": hardness,
                "kind": text(seen, "kind"),
                "runId": text(run, "id"),
            }));
        }
    }
    session.show(&Report::list(rows).block(Block::Table(table)))
}

/// How hard keywords are, from the free check.
fn difficulty(session: &Session, wanted: &Keywords) -> Outcome {
    let client = session.client()?;
    let mut body = json!({ "keywords": wanted.seeds });
    if let Some(market) = &wanted.market {
        body["market"] = json!(market);
    }
    let request = Request::new(
        ureq::http::Method::POST,
        "/v1/public-tools/keyword-difficulty",
    );
    let answer = client.document(&request.with_body(body))?;
    let rows = list(&answer, "keywords").to_vec();
    let mut table = Table::new(&["Keyword", "#Difficulty", "#Volume", "Competition"]);
    for one in &rows {
        let number = |name: &str| one.get(name).map_or_default(cell);
        table.row([
            text(one, "keyword"),
            number("difficulty"),
            number("searchVolume"),
            text(one, "competitionLevel"),
        ]);
    }
    session.show(&Report::list(rows).block(Block::Table(table)))
}

/// Starts one run per text, after the price, and follows them. None: they go on without the program.
fn research(
    session: &Session,
    capability: &str,
    texts: &[String],
    wanted: &crate::args::Research,
) -> Outcome<Option<Vec<Value>>> {
    let client = session.signed_in()?;
    let project = session.project(wanted.project.as_deref())?;
    let provider = runs::provider(client, capability, wanted.provider.as_deref())?;
    let field = provider.field(&["keyword", "query", "seed"]);
    let inputs: Vec<Value> = texts
        .iter()
        .map(|one| json!({ field.as_str(): one }))
        .collect();
    let planned = Planned {
        project: &project,
        provider: &provider,
        capability,
        inputs: inputs.clone(),
    };
    runs::agree(session, client, &planned)?;
    let mut started = Vec::new();
    for input in inputs {
        started.push(runs::start(client, &planned, &input)?);
    }
    if wanted.waiting.no_wait {
        let report = Report::list(started.clone());
        let ids: Vec<String> = started.iter().map(|run| text(run, "id")).collect();
        let report = report.line(format!(
            "Started: {}. `pinler runs follow ID` waits for one.",
            ids.join(", ")
        ));
        session.show(&report)?;
        return Ok(None);
    }
    let mut done = Vec::new();
    for run in started {
        done.push(runs::follow(session, client, run, &wanted.waiting)?);
    }
    Ok(Some(done))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_is_read_the_way_people_type_it() {
        assert_eq!(
            page("example.com").map(String::from).ok().as_deref(),
            Some("https://example.com/")
        );
        assert!(page("mailto:ada@example.com").is_err());
        assert!(page("https://").is_err());
    }

    #[test]
    fn broken_links_and_findings_become_one_list() {
        let answer = json!({
            "finalUrl": "https://example.com/",
            "findings": [{ "severity": "warning", "code": "no-title", "message": "The page has no title." }],
            "links": [
                { "url": "https://example.com/gone", "outcome": "broken", "status": 404, "reason": null },
                { "url": "https://example.com/", "outcome": "ok", "status": 200 },
            ],
        });
        let findings = found_by("links", &answer);
        assert_eq!(findings.len(), 2);
        assert_eq!(
            findings[1]["title"],
            "A broken link: https://example.com/gone"
        );
        assert_eq!(findings[1]["detail"], "404");
    }
}

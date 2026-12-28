// SPDX-License-Identifier: Apache-2.0
//! `pinler projects`: the verbs of the API, and two of its own: `add` from an address, and `use` to choose one.

use serde_json::{Value, json};

use super::runs::text;
use super::verbs::{self, PROJECTS};
use crate::base::client::Request;
use crate::base::failure::{Failure, Kind, Outcome};
use crate::base::screen::Report;
use crate::session::{Origin, Session, project_in};

/// Runs `pinler projects`.
pub(crate) fn run(session: &mut Session, words: &[String]) -> Outcome {
    match words.split_first() {
        Some((first, rest)) if first == "add" => add(session, rest),
        Some((first, rest)) if first == "use" => choose(session, rest),
        _ => verbs::run(session, "projects", PROJECTS, words),
    }
}

/// Makes a project from the address of its site, and chooses it when none was chosen.
fn add(session: &mut Session, words: &[String]) -> Outcome {
    let mut site = None;
    let mut body = serde_json::Map::new();
    let mut words = words.iter();
    while let Some(word) = words.next() {
        let name = match word.as_str() {
            "--name" => "name",
            "--market" => "market",
            "--language" => "language",
            _ if word.starts_with('-') => {
                return Err(
                    Failure::usage(format!("`pinler projects add` takes no {word}."))
                        .next("It takes the site, and --name, --market and --language."),
                );
            }
            _ => {
                site = Some(word.clone());
                continue;
            }
        };
        let value = words
            .next()
            .ok_or_else(|| Failure::usage(format!("{word} needs a value.")))?;
        body.insert(name.to_owned(), json!(value));
    }
    let site = site.ok_or_else(|| {
        Failure::usage("Which site? Such as `pinler projects add https://example.com`.")
    })?;
    let domain = domain(&site)?;
    body.entry("name").or_insert_with(|| json!(domain));
    body.insert("domain".to_owned(), json!(domain));
    let client = session.signed_in()?;
    let request =
        Request::new(ureq::http::Method::POST, "/v1/projects").with_body(Value::Object(body));
    let made = client.document(&request)?;
    let mut report = Report::of(made.clone()).id(text(&made, "id")).line(format!(
        "The project {} for {domain} is made.",
        text(&made, "name")
    ));
    if remember(session, &made, false)? {
        report = report.line("Commands use it from now on.");
    }
    session.show(&report)
}

/// The domain of a site as a person types it.
fn domain(site: &str) -> Outcome<String> {
    let whole = if site.contains("://") {
        site.to_owned()
    } else {
        format!("https://{site}")
    };
    let address: url::Url = whole
        .parse()
        .map_err(|_| Failure::usage(format!("`{site}` is not a site.")))?;
    let host = address.host_str().filter(|host| host.contains('.'));
    let host = host.ok_or_else(|| Failure::usage(format!("`{site}` is not a site.")))?;
    Ok(host.trim_start_matches("www.").to_lowercase())
}

/// Chooses the project that commands use.
fn choose(session: &mut Session, words: &[String]) -> Outcome {
    let named = words.first().filter(|word| !word.starts_with('-'));
    let Some(named) = named else {
        return Err(
            Failure::usage("Which project? Such as `pinler projects use example.com`.")
                .next("`pinler projects list` shows them."),
        );
    };
    let project = session.project(Some(named))?;
    let made = json!({ "id": project.id, "name": project.name, "domain": project.domain });
    remember(session, &made, true)?;
    let report = Report::of(made).id(&project.id).line(format!(
        "Commands now use {} ({}).",
        project.name, project.domain
    ));
    session.show(&report)
}

/// Keeps the project with the sign-in in use. `always`: also when one was chosen before. Gives whether it was kept.
fn remember(session: &mut Session, project: &Value, always: bool) -> Outcome<bool> {
    let name = match session.origin()? {
        Origin::Saved(name, _) => name.to_owned(),
        Origin::Environment | Origin::Nowhere if always => {
            return Err(Failure::new(
                Kind::Refused,
                "A key from the environment has no saved project.",
            )
            .next("Set PINLER_PROJECT, or sign in with `pinler login`."));
        }
        Origin::Environment | Origin::Nowhere => return Ok(false),
    };
    let Some(sign_in) = session.settings.sign_ins.get_mut(&name) else {
        return Ok(false);
    };
    if sign_in.project.is_some() && !always {
        return Ok(false);
    }
    sign_in.project = project_in(project);
    session.save()?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_site_becomes_its_domain() {
        assert_eq!(
            domain("https://www.Example.com/pricing").ok().as_deref(),
            Some("example.com")
        );
        assert_eq!(
            domain("shop.example.com").ok().as_deref(),
            Some("shop.example.com")
        );
        assert!(domain("localhost").is_err());
    }
}

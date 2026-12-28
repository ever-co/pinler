// SPDX-License-Identifier: Apache-2.0
//! The pages of the app that show what a step made or read, so its card leads there.

use serde_json::Value;
use uuid::Uuid;

use crate::turn::part::Link;

/// The section of a project each module's pages stand in, with what its link says.
const SECTIONS: [(&str, &str, &str); 7] = [
    ("research", "runs", "Open run history"),
    ("visibility", "visibility", "Open visibility"),
    ("site-data", "site-data", "Open site data"),
    ("submissions", "submissions", "Open submissions"),
    ("mentions", "mentions", "Open mentions"),
    ("audits", "audit-history", "Open the site audit"),
    ("toolbox", "toolbox", "Open the toolbox"),
];

/// The links of a step that answered: the record it made where the app has a page for it, else the section of its
/// module in the project.
pub(crate) fn links_of(
    (tool, module): (&str, Option<&str>),
    input: &Value,
    answer: Option<&Value>,
    project: Option<Uuid>,
) -> Vec<Link> {
    if tool == "create_project"
        && let Some(made) = answer.and_then(project_made)
    {
        return vec![made];
    }
    let project = input_project(input).or(project);
    let (Some(module), Some(project)) = (module, project) else {
        return Vec::new();
    };
    if module == "toolbox"
        && let Some(run) = answer.and_then(run_of)
    {
        return vec![Link {
            label: "Open the run".to_owned(),
            href: format!("/projects/{project}/toolbox/runs/{run}"),
        }];
    }
    if module == "research"
        && let Some(run) = answer.and_then(research_run_of)
    {
        return vec![Link {
            label: "Open the run".to_owned(),
            href: format!("/projects/{project}/runs/{run}"),
        }];
    }
    let section = SECTIONS.iter().find(|(owner, _, _)| *owner == module);
    section.map_or_else(Vec::new, |(_, path, label)| {
        vec![Link {
            label: (*label).to_owned(),
            href: format!("/projects/{project}/{path}"),
        }]
    })
}

fn project_made(answer: &Value) -> Option<Link> {
    let id = uuid_in(answer, "id")?;
    let name = answer
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("project");
    Some(Link {
        label: format!("Open {name}"),
        href: format!("/projects/{id}/overview"),
    })
}

/// A run of the toolbox names its id and its state.
fn run_of(answer: &Value) -> Option<Uuid> {
    answer.get("state")?;
    uuid_in(answer, "id")
}

/// A research run names its id and its status; a schedule, a brief or a saved check names no status.
fn research_run_of(answer: &Value) -> Option<Uuid> {
    answer.get("status")?;
    uuid_in(answer, "id")
}

fn input_project(input: &Value) -> Option<Uuid> {
    uuid_in(input, "projectId")
}

fn uuid_in(value: &Value, name: &str) -> Option<Uuid> {
    let text = value.get(name)?.as_str()?;
    Uuid::parse_str(text).ok()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const PROJECT: &str = "0190f0a0-0000-7000-8000-000000000001";
    const RUN: &str = "0190f0a0-0000-7000-8000-000000000002";

    fn project() -> Uuid {
        Uuid::parse_str(PROJECT).expect("an id")
    }

    #[test]
    fn a_project_made_leads_to_its_overview() {
        let answer = json!({ "id": PROJECT, "name": "Harbor Cafe" });
        let links = links_of(
            ("create_project", Some("projects")),
            &json!({}),
            Some(&answer),
            None,
        );
        assert_eq!(links[0].label, "Open Harbor Cafe");
        assert_eq!(links[0].href, format!("/projects/{PROJECT}/overview"));
    }

    #[test]
    fn a_run_leads_to_its_page_and_other_steps_to_their_section() {
        let run = json!({ "id": RUN, "state": "done" });
        let links = links_of(
            ("run_tool", Some("toolbox")),
            &json!({}),
            Some(&run),
            Some(project()),
        );
        assert_eq!(
            links[0].href,
            format!("/projects/{PROJECT}/toolbox/runs/{RUN}")
        );
        let input = json!({ "projectId": PROJECT });
        let links = links_of(("list_prompts", Some("visibility")), &input, None, None);
        assert_eq!(links[0].href, format!("/projects/{PROJECT}/visibility"));
        let links = links_of(("approve_pitches", Some("mentions")), &input, None, None);
        assert_eq!(links[0].href, format!("/projects/{PROJECT}/mentions"));
    }

    #[test]
    fn a_research_run_leads_to_its_page_and_other_research_to_the_history() {
        let run = json!({ "id": RUN, "status": "queued" });
        let input = json!({ "projectId": PROJECT });
        let links = links_of(("run_research", Some("research")), &input, Some(&run), None);
        assert_eq!(links[0].label, "Open the run");
        assert_eq!(links[0].href, format!("/projects/{PROJECT}/runs/{RUN}"));
        let schedule = json!({ "id": RUN, "enabled": true });
        let links = links_of(
            ("create_schedule", Some("research")),
            &input,
            Some(&schedule),
            None,
        );
        assert_eq!(links[0].label, "Open run history");
        assert_eq!(links[0].href, format!("/projects/{PROJECT}/runs"));
    }

    #[test]
    fn a_step_without_a_project_or_a_page_has_no_link() {
        let none = links_of(
            ("list_projects", Some("projects")),
            &json!({}),
            None,
            Some(project()),
        );
        assert_eq!(none, Vec::<Link>::new());
        let without = links_of(("list_prompts", Some("visibility")), &json!({}), None, None);
        assert_eq!(without, Vec::<Link>::new());
    }
}

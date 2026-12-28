// SPDX-License-Identifier: Apache-2.0
//! Companies nobody can mean when they put one on the list: a mailbox provider, at which millions of people have their
//! address, and the own one, where a test mail goes to.

use std::collections::BTreeSet;
use std::sync::LazyLock;

use ever_pinler_core::contract::{Answer, Call, Nothing};
use ever_pinler_core::problem::Problem;
use ever_pinler_db::{DbErr, unanswered};
use ever_pinler_delivery_api::{Level, ReadFor};
use ever_pinler_people_api::CompanyDomain;
use ever_pinler_projects_api::{MAX_PAGE, ProjectId, ProjectPage, Projects};
use serde::Deserialize;

use crate::service::SuppressionService;

const FILE: &str = include_str!("../../data/mailbox-providers.yaml");

static PROVIDERS: LazyLock<Result<Providers, String>> =
    LazyLock::new(|| serde_saphyr::from_str(FILE).map_err(|error| error.to_string()));

/// Where millions of people have their mailbox.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Providers {
    domains: BTreeSet<String>,
}

fn whole_provider(domain: &CompanyDomain) -> Problem {
    let domain = domain.as_str();
    let sentence = format!("{domain} belongs to millions of people. Add single addresses.");
    Problem::conflict("whole_provider", sentence)
}

fn own_company() -> Problem {
    let sentence = "This is your own domain. Test mails could not reach you.";
    Problem::conflict("own_company", sentence)
}

/// Whether an entry about a company is about this domain too.
fn holds_for(company: &CompanyDomain, domain: &str) -> bool {
    let above = domain.strip_suffix(company.as_str());
    above.is_some_and(|below| below.is_empty() || below.ends_with('.'))
}

fn is_a_provider(company: &CompanyDomain) -> Result<bool, DbErr> {
    let providers = PROVIDERS.as_ref().map_err(|error| {
        DbErr::Custom(format!(
            "the file of the mailbox providers does not read: {error}"
        ))
    })?;
    let mut domains = providers.domains.iter();
    Ok(domains.any(|domain| holds_for(company, domain)))
}

impl SuppressionService {
    /// Refuses a company nobody can mean. An entry for one project may name the company of another one, whose test mails
    /// it does not stop.
    pub(crate) async fn refuse_wrong_companies(
        &self,
        call: &Call,
        project: ProjectId,
        read: &[(ReadFor, Level)],
    ) -> Answer<Result<(), Problem>> {
        let companies = read.iter().filter_map(|(who, level)| match who {
            ReadFor::Company(domain) => Some((domain, *level)),
            ReadFor::Contact(_) | ReadFor::Address(_) => None,
        });
        let companies: Vec<(&CompanyDomain, Level)> = companies.collect();
        if companies.is_empty() {
            return Ok(Ok(()));
        }
        for (company, _) in &companies {
            if is_a_provider(company).map_err(unanswered)? {
                return Ok(Err(whole_provider(company)));
            }
        }
        let for_all = companies
            .iter()
            .any(|(_, level)| *level == Level::Workspace);
        let sites = self.sites(call, project, for_all).await?;
        let is_own = |(company, level): &(&CompanyDomain, Level)| {
            let sites = sites.iter();
            let mut sites = sites.filter(|(of, _)| *level == Level::Workspace || *of == project);
            sites.any(|(_, site)| holds_for(company, site))
        };
        if companies.iter().any(is_own) {
            return Ok(Err(own_company()));
        }
        Ok(Ok(()))
    }

    /// The site of a project, or of every project of the workspace.
    async fn sites(
        &self,
        call: &Call,
        project: ProjectId,
        of_all: bool,
    ) -> Answer<Vec<(ProjectId, String)>> {
        let projects = self.0.service::<dyn Projects>(&call.scope()?).await;
        let projects = projects.map_err(unanswered)?;
        if !of_all {
            // A project that is gone has no site, and what its people said still counts.
            let found = projects.find(call, project).await?.ok();
            return Ok(found.map(|own| (own.id, own.domain)).into_iter().collect());
        }
        let count = projects.count(call, Nothing {}).await?;
        let mut sites = Vec::new();
        for offset in (0..count).step_by(usize::try_from(MAX_PAGE).unwrap_or(1)) {
            let page = ProjectPage {
                limit: MAX_PAGE,
                offset,
            };
            let some = projects.list(call, page).await?.into_iter();
            sites.extend(some.map(|project| (project.id, project.domain)));
        }
        Ok(sites)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn company(domain: &str) -> CompanyDomain {
        CompanyDomain::read(domain).expect("a domain")
    }

    #[test]
    fn a_company_is_its_domain_and_everything_below_it() {
        let acme = company("acme.example");
        for domain in ["acme.example", "www.acme.example", "a.b.acme.example"] {
            assert!(holds_for(&acme, domain), "{domain}");
        }
        for domain in ["notacme.example", "example", "acme.example.org"] {
            assert!(!holds_for(&acme, domain), "{domain}");
        }
    }

    #[test]
    fn nobody_puts_a_whole_mailbox_provider_on_the_list() {
        for domain in ["gmail.com", "co.uk"] {
            assert!(
                is_a_provider(&company(domain)).expect("the file"),
                "{domain}"
            );
        }
        for domain in ["acme.example", "mail.gmail.com"] {
            let is_one = is_a_provider(&company(domain)).expect("the file");
            assert!(!is_one, "{domain}");
        }
    }
}

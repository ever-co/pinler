// SPDX-License-Identifier: Apache-2.0
//! The service `people.companies@1`: the companies a project knows, and what is known about them.
//!
//! A company belongs to one project. The site tells companies apart, and a company without one is kept by its name until
//! somebody adds its site. A page of a company at a host of source code is no site of its own, so it is refused. Other places
//! that many companies share, such as a social network, are for the caller to know.

use ever_pinler_core::actor::Actor;
use ever_pinler_core::contract;
use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_core::name::DeclName;
use ever_pinler_core::problem::Problem;
use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use url::Url;

use crate::address_rules::{keeps_no_addresses, may_keep_texts};
use crate::check::Wrong;
use crate::company::CompanyDomain;
use crate::contacts::MAX_IDS;
use crate::facts::{Fact, FactId, MAX_NAMES, NewFact, checked_facts};
use crate::field::PersonField;
use crate::profile::NAME_LENGTH;
use crate::refusals::{check_company, check_company_facts};
use crate::source::Source;

/// Names that only a network at home or in an office knows.
const NOT_PUBLIC: [&str; 3] = [".internal", ".local", ".localhost"];

/// What is wrong with a site at which every company has a page.
pub const SHARED_SITE: &str =
    "belongs to many companies. Give the site of this one, or only its name.";

ever_pinler_core::id_type!(
    /// A company of a project. Another project gives the same company another id.
    CompanyId
);

/// A company that is wanted in a project, known there or not.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct FindOrCreateCompany {
    /// The project.
    pub project: ProjectId,
    /// Its own site as somebody wrote it, such as `example.com` or the address of a page there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub site: Option<String>,
    /// Its name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Where it comes from.
    pub source: Source,
    /// Who asks.
    pub actor: Actor,
}

/// The same after the check, in the form that is kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GivenCompany {
    /// Its site.
    pub site: Option<CompanyDomain>,
    /// Its name.
    pub name: Option<String>,
    /// Where it comes from.
    pub source: Source,
}

/// A company as its project knows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Company {
    /// Its id.
    pub id: CompanyId,
    /// Its site.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub site: Option<CompanyDomain>,
    /// Its name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Where it comes from, the oldest first.
    pub sources: Vec<Source>,
    /// Since when the project knows it.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub known_since: OffsetDateTime,
}

/// What `find-or-create` answers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct FoundCompany {
    /// The company.
    pub company: Company,
    /// Whether the project did not know it before.
    pub new_here: bool,
}

/// The question about companies.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ReadCompanies {
    /// The project.
    pub project: ProjectId,
    /// The companies, at most [`MAX_IDS`].
    pub companies: Vec<CompanyId>,
    /// Which facts come with them, at most [`MAX_NAMES`]. None is fine.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub facts: Vec<DeclName>,
}

/// A company that was asked for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ReadCompany {
    /// The id that was asked for. After a merge the company can have another one.
    pub asked: CompanyId,
    /// The company.
    pub company: Company,
    /// The facts that were asked for and still count, by name.
    pub facts: Vec<Fact>,
}

/// Facts about one company.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PutCompanyFacts {
    /// The project.
    pub project: ProjectId,
    /// The company.
    pub company: CompanyId,
    /// The facts, at most [`MAX_FACTS`](crate::MAX_FACTS). Several with one name are told apart by what they are about:
    /// each technology a company uses is one of its own.
    pub facts: Vec<NewFact>,
    /// Who writes them. A module writes only the fields it declared itself.
    pub actor: Actor,
}

/// The site behind a text, which can be the address of a page as well.
fn read_site(text: &str) -> Option<CompanyDomain> {
    let page = Url::parse(text.trim()).ok();
    let host = page.as_ref().and_then(Url::host_str);
    let site = CompanyDomain::read(host.unwrap_or(text)).ok()?;
    let is_public = !NOT_PUBLIC.iter().any(|end| site.as_str().ends_with(end));
    is_public.then_some(site)
}

impl FindOrCreateCompany {
    /// Says everything that is wrong. Whoever implements [`Companies`] asks this first.
    pub fn check(&self) -> Result<GivenCompany, Problem> {
        let mut wrong = Wrong::default();
        let filled = |text: &Option<String>| {
            let text = text.as_deref().unwrap_or_default().trim();
            (!text.is_empty()).then(|| text.to_owned())
        };
        let (site, name) = (filled(&self.site), filled(&self.name));
        if site.is_none() && name.is_none() {
            wrong.add("name", "Give a name or a site.");
        }
        wrong.length("name", name.as_deref().unwrap_or_default(), NAME_LENGTH);
        let read = site.as_deref().and_then(read_site);
        if site.is_some() && read.is_none() {
            wrong.add("site", "must be a public site, such as example.com");
        }
        let is_shared = |site: &CompanyDomain| keeps_no_addresses(site.as_str());
        if read.as_ref().is_some_and(is_shared) {
            wrong.add("site", SHARED_SITE);
        }
        let source = self.source.check(&mut wrong);
        wrong.or_with((), check_company)?;
        may_keep_texts(name.as_deref(), &source)?;
        Ok(GivenCompany {
            site: read,
            name,
            source,
        })
    }
}

impl ReadCompanies {
    /// Refuses more than [`MAX_IDS`] companies or [`MAX_NAMES`] fields. Whoever implements [`Companies`] asks this first.
    pub fn check(&self) -> Answer<()> {
        let (companies, facts) = (self.companies.len(), self.facts.len());
        if companies <= MAX_IDS && facts <= MAX_NAMES {
            return Ok(());
        }
        let log = format!(
            "{companies} companies with {facts} names, and at most {MAX_IDS} with {MAX_NAMES} are taken"
        );
        Err(CallError::permanent("too_many", log))
    }
}

impl PutCompanyFacts {
    /// The same check as for the facts of a person, see [`PutFacts::check`](crate::PutFacts::check).
    pub fn check(&self, declared: &[PersonField]) -> Answer<Result<Vec<NewFact>, Problem>> {
        checked_facts(&self.facts, &self.actor, declared, check_company_facts)
    }
}

contract! {
    /// The companies a project knows.
    pub trait Companies = "people.companies" @ 1, Service {
        /// The company with this site. Without a site it is the one of this name, first the one that has no site; capital
        /// letters make no difference. A company that was known by its name alone gets the site when both are given. What is
        /// known stays, and what is empty is filled.
        fn find_or_create(in transaction, FindOrCreateCompany) -> Result<FoundCompany, Problem> as "find-or-create", resend Safe;
        /// Companies in the order in which they were asked for. Whatever the project does not know is left out.
        fn read(ReadCompanies) -> Vec<ReadCompany> as "read", resend Safe;
        /// Writes facts about one company, all or none, by the rules of [`Facts::put`](crate::Facts::put).
        fn put(in transaction, PutCompanyFacts) -> Result<Vec<FactId>, Problem> as "put", resend Safe;
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::contract::{Contract, Resend};
    use time::macros::datetime;
    use uuid::Uuid;

    use super::*;
    use crate::source::{AllowsMail, Basis, SourceKind};

    fn wanted(site: Option<&str>, name: Option<&str>) -> FindOrCreateCompany {
        FindOrCreateCompany {
            project: ProjectId(Uuid::from_u128(1)),
            site: site.map(str::to_owned),
            name: name.map(str::to_owned),
            source: Source {
                kind: SourceKind::Page,
                place: "a page".to_owned(),
                host: Some("github.com".to_owned()),
                at: datetime!(2026-12-01 09:00 UTC),
                basis: Basis::None,
                allows_mail: AllowsMail::Unknown,
            },
            actor: Actor::LocalOwner,
        }
    }

    #[test]
    fn every_method_says_whether_it_is_asked_again() {
        let operations = <dyn Companies as Contract>::operations();
        let marks: Vec<(&str, Resend, bool)> = operations
            .iter()
            .map(|one| (one.name.as_str(), one.resend, one.in_transaction))
            .collect();
        let expected = [
            ("find-or-create", Resend::Safe, true),
            ("read", Resend::Safe, false),
            ("put", Resend::Safe, true),
        ];
        assert_eq!(marks, expected);
        let name = <dyn Companies as Contract>::CONTRACT.to_string();
        assert_eq!(name, "people.companies@1");
    }

    #[test]
    fn a_site_is_read_from_what_somebody_pastes() {
        for text in [
            "birch.example.com",
            " https://www.Birch.example.com/about?from=mail ",
            "WWW.birch.example.com.",
        ] {
            let given = wanted(Some(text), None).check().expect("a site");
            let site = given.site.expect("a site");
            assert_eq!(site.as_str(), "birch.example.com", "{text}");
        }
        for text in [
            "birch",
            "https://localhost:3000",
            "https://192.0.2.1/about",
            "printer.local",
            "ada@example.com",
            "two words.example.com",
        ] {
            let refused = wanted(Some(text), None).check().expect_err("no site");
            assert_eq!(refused.message, "Check the details of this company.");
            let sentence = "must be a public site, such as example.com";
            assert_eq!(refused.errors[0].message, sentence, "{text}");
        }
    }

    /// Otherwise two companies with a page at one host would become one.
    #[test]
    fn a_page_at_a_host_of_source_code_is_no_site_of_a_company() {
        for host in crate::address_rules::hosts() {
            let page = format!("https://{}/birch-boats", host.host);
            let refused = wanted(Some(&page), Some("Birch Boats")).check();
            let refused = refused.expect_err("a site of many");
            assert_eq!(refused.errors[0].path, "site");
            assert_eq!(refused.errors[0].message, SHARED_SITE, "{page}");
        }
        let own = wanted(Some("https://birch-boats.github.io"), None).check();
        assert!(own.is_ok(), "a site of their own");
    }

    #[test]
    fn a_company_has_a_name_or_a_site() {
        for nothing in [wanted(None, None), wanted(Some(" "), Some(""))] {
            let refused = nothing.check().expect_err("nothing to go by");
            assert_eq!(refused.errors[0].message, "Give a name or a site.");
        }
        let longest = "b".repeat(NAME_LENGTH);
        let is_taken = |name: &str| wanted(None, Some(name)).check().is_ok();
        assert!(is_taken(&longest) && !is_taken(&format!("{longest}b")));
        let by_address = wanted(None, Some("Ada Boats, ada@example.com")).check();
        assert_eq!(by_address.expect_err("a refusal").code, "address_not_kept");
    }

    #[test]
    fn a_site_reads_back_as_it_was_written() {
        let site = CompanyDomain::read("birch.example.com").expect("a site");
        let written = serde_json::to_value(&site).expect("JSON");
        assert_eq!(written, "birch.example.com");
        let back: CompanyDomain = serde_json::from_value(written).expect("a site");
        assert_eq!(back, site);
        assert!(serde_json::from_value::<CompanyDomain>("birch".into()).is_err());
    }

    #[test]
    fn a_question_has_its_limits() {
        let read = |companies: usize, facts: usize| {
            let asked = ReadCompanies {
                project: ProjectId(Uuid::from_u128(1)),
                companies: vec![CompanyId(Uuid::from_u128(2)); companies],
                facts: vec![DeclName::from_static("people.role"); facts],
            };
            asked.check().is_ok()
        };
        assert!(read(MAX_IDS, MAX_NAMES) && read(1, 0));
        assert!(!read(MAX_IDS + 1, 1) && !read(1, MAX_NAMES + 1));
    }
}

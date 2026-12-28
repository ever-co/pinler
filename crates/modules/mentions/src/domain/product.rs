// SPDX-License-Identifier: Apache-2.0
//! What the product of a project is called, and where it lives.

use ever_pinler_projects_api::Project;
use ever_pinler_submissions_api::ProductProfile;
use ever_pinler_text_rules::characters::trim;
use url::Url;

/// What is known of the product: the project, and its profile once a person filled it in.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Product<'a> {
    pub(crate) project_name: &'a str,
    pub(crate) domain: &'a str,
    pub(crate) name: Option<&'a str>,
    pub(crate) website: Option<&'a str>,
    pub(crate) repository: Option<&'a str>,
}

/// What a page has to show to name or link the product.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(serde::Serialize, serde::Deserialize))]
pub(crate) struct ProductTerms {
    pub(crate) name: Option<String>,
    /// Its sites as hosts without `www.`.
    pub(crate) hosts: Vec<String>,
    pub(crate) repository: Option<String>,
}

impl<'a> Product<'a> {
    pub(crate) fn of(project: &'a Project, profile: Option<&'a ProductProfile>) -> Self {
        Self {
            project_name: &project.name,
            domain: &project.domain,
            name: profile.map(|profile| profile.name.as_str()),
            website: profile.and_then(|profile| profile.website_url.as_deref()),
            repository: profile.and_then(|profile| profile.repository_url.as_deref()),
        }
    }

    /// The name of the profile, or the project's.
    pub(crate) fn called(&self) -> &'a str {
        self.name.unwrap_or(self.project_name)
    }

    /// The words that name the product. A question that holds one of them asks about the brand.
    pub(crate) fn brand_terms(&self) -> Vec<String> {
        present([
            self.name.map(str::to_owned),
            Some(self.project_name.to_owned()),
            Some(without_www(self.domain)),
            self.website.and_then(host_of_site),
        ])
    }

    pub(crate) fn terms(&self) -> ProductTerms {
        ProductTerms {
            name: Some(self.called().to_owned()),
            hosts: present([
                Some(without_www(self.domain)),
                self.website.and_then(host_of_site),
            ]),
            repository: self.repository.map(str::to_owned),
        }
    }
}

/// The filled texts of a list without the spaces around them, each once and in their order.
pub(crate) fn present(values: impl IntoIterator<Item = Option<String>>) -> Vec<String> {
    let mut kept: Vec<String> = Vec::new();
    for value in values.into_iter().flatten() {
        let text = trim(&value);
        let known = kept.iter().any(|one| one == text);
        if !text.is_empty() && !known {
            kept.push(text.to_owned());
        }
    }
    kept
}

/// A host in lower case without `www.` in front.
pub(crate) fn without_www(host: &str) -> String {
    let lower = host.to_lowercase();
    lower.strip_prefix("www.").unwrap_or(&lower).to_owned()
}

/// The host of an address as it is written there, `www.` included.
pub(crate) fn host_of(address: &str) -> Option<String> {
    let url = Url::parse(address).ok()?;
    Some(url.host_str().unwrap_or_default().to_owned())
}

/// The host of a site's address without `www.`.
pub(crate) fn host_of_site(address: &str) -> Option<String> {
    let host = without_www(&host_of(address)?);
    (!host.is_empty()).then_some(host)
}

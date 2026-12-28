// SPDX-License-Identifier: Apache-2.0
//! Reads what a person filled in, before anything is paid for. Every field that is wrong gets its own sentence.

use ever_pinler_core::contract::Answer;
use ever_pinler_host_rules::{is_host_name, project_host};
use ever_pinler_research_provider_api::RunRequest;
use ever_pinler_stable_json::number;
use ever_pinler_supplier_evidence::{InputCheck, project_site, project_site_if_any};
use ever_pinler_text_rules::characters::trim;
use ever_pinler_text_rules::length::characters;
use ever_pinler_text_rules::loose;
use serde_json::Value;

use super::offers::{COMPETITOR, DEVICE, DEVICES, KEYWORD, LOCATION, SOURCE, TARGET};
use crate::place::{NO_LANGUAGE, NO_PLACE, place_of};
use crate::wire::Row;

const LONGEST_KEYWORD: usize = 700;
/// The market index knows no longer name of a site.
const LONGEST_SOURCE: usize = 63;
/// The largest number that has no gap to the next one.
const LARGEST_CODE: f64 = 9_007_199_254_740_991.0;

const SAME_SITE: &str = "Choose a different competing domain.";
const NO_SITE: &str = "The domain of this project must be a domain name such as example.com.";

/// The input of one run beside the project it is for.
pub(crate) struct Form<'a> {
    request: &'a RunRequest,
    pub(crate) check: InputCheck<'a>,
}

impl<'a> Form<'a> {
    pub(crate) const fn new(request: &'a RunRequest) -> Self {
        Self {
            request,
            check: InputCheck::new(&request.input),
        }
    }

    /// Ends the check with a sentence for every field that is wrong.
    pub(crate) fn end(self) -> Answer<()> {
        self.check.end()
    }

    pub(crate) fn keyword(&mut self) -> &'a str {
        self.check.text("keyword", KEYWORD, LONGEST_KEYWORD)
    }

    pub(crate) fn device(&mut self) -> &'static str {
        self.check.choice_or_first("device", DEVICE, &DEVICES)
    }

    /// Refuses a run whose answer is read against the site of the project when that project names none. Without this the
    /// supplier would be paid for an answer nobody can read.
    pub(crate) fn needs_the_project(&mut self) {
        self.needs(project_site(&self.request.project.domain).is_ok());
    }

    /// Refuses a wrong site of the project. A project without one still learns what a model answers.
    pub(crate) fn may_name_the_project(&mut self) {
        self.needs(project_site_if_any(&self.request.project.domain).is_ok());
    }

    fn needs(&mut self, right_site: bool) {
        if !right_site {
            self.check.refuse(NO_SITE);
        }
    }

    /// The site that was filled in, else the one of the project.
    pub(crate) fn target(&mut self) -> String {
        match self.check.value("target") {
            None | Some(Value::Null) => self.project(),
            Some(given) => self.site(Some(given), TARGET),
        }
    }

    /// The site to look for in the market index: the one that was filled in, else the one of the project.
    pub(crate) fn source(&mut self) -> String {
        let site = match self.check.value("target").map(Value::as_str) {
            None => self.project(),
            Some(None) => {
                self.check.refuse(format!("{SOURCE}: enter a text."));
                String::new()
            }
            Some(Some(written)) => {
                let written = trim(written).to_lowercase();
                let site = written.strip_prefix("www.").unwrap_or(&written);
                if !is_host_name(site) {
                    self.check.refuse(no_site(SOURCE));
                }
                site.to_owned()
            }
        };
        if characters(&site) > LONGEST_SOURCE {
            let sentence = format!("{SOURCE}: use at most {LONGEST_SOURCE} characters.");
            self.check.refuse(sentence);
        }
        site
    }

    /// The other site and the one of the project, which are not the same.
    pub(crate) fn both_sites(&mut self) -> (String, String) {
        let competitor = self.site(self.check.value("competitor"), COMPETITOR);
        let project = self.project();
        if competitor == project && !project.is_empty() {
            self.check.refuse(SAME_SITE);
        }
        (competitor, project)
    }

    /// Adds the place and the language of the search to a question.
    pub(crate) fn in_market(&mut self, mut question: Row) -> Row {
        let (member, place) = match self.check.value("locationCode") {
            Some(code) => ("location_code", self.location_code(code)),
            None => ("location_name", self.market()),
        };
        let language = self.request.project.language.as_str();
        if trim(language).is_empty() {
            self.check.refuse(NO_LANGUAGE);
        }
        question.insert(member.to_owned(), place);
        question.insert("language_code".to_owned(), Value::from(language));
        question
    }

    fn market(&mut self) -> Value {
        let place = place_of(&self.request.project.market);
        if place.is_none() {
            self.check.refuse(NO_PLACE);
        }
        Value::from(place)
    }

    /// A number or its text, as a form sends it.
    fn location_code(&mut self, given: &Value) -> Value {
        let code = loose::number(&loose::text(given)).filter(|code| code.is_finite());
        let problem = match code {
            None => "enter a number.",
            Some(code) if code.fract() != 0.0 => "enter a whole number.",
            Some(code) if code <= 0.0 => "enter more than 0.",
            Some(code) if code > LARGEST_CODE => "enter 9007199254740991 or less.",
            Some(code) => return number(code),
        };
        self.check.refuse(format!("{LOCATION}: {problem}"));
        Value::Null
    }

    fn site(&mut self, given: Option<&Value>, label: &str) -> String {
        let site = given.and_then(Value::as_str).and_then(site_of);
        site.unwrap_or_else(|| {
            self.check.refuse(no_site(label));
            String::new()
        })
    }

    fn project(&mut self) -> String {
        let host = project_host(&self.request.project.domain).ok();
        host.as_deref().and_then(site_of).unwrap_or_else(|| {
            self.check.refuse(NO_SITE);
            String::new()
        })
    }
}

fn no_site(label: &str) -> String {
    format!("{label}: enter a domain name such as example.com.")
}

/// A site as the supplier lists it: in small letters, without `www.` and without the dot a full name may end with.
fn site_of(host: &str) -> Option<String> {
    let host = is_host_name(host).then(|| host.to_ascii_lowercase())?;
    let bare = host.strip_prefix("www.").unwrap_or(&host);
    let bare = bare.strip_suffix('.').unwrap_or(bare);
    (!bare.is_empty()).then(|| bare.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_site_is_a_host_name_without_its_www() {
        for (given, site) in [
            ("example.com", "example.com"),
            ("WWW.Other.Example", "other.example"),
            ("www.www.example.com", "www.example.com"),
            ("localhost", "localhost"),
            ("www.example.com.", "example.com"),
            ("xn--bcher-kva.example", "xn--bcher-kva.example"),
        ] {
            assert_eq!(site_of(given).as_deref(), Some(site), "{given}");
        }
    }

    #[test]
    fn an_address_or_half_a_name_is_no_site() {
        for given in ["", "https://example.com", "example.com/a", ".", "www."] {
            assert_eq!(site_of(given), None, "{given}");
        }
    }
}

// SPDX-License-Identifier: Apache-2.0
//! What the index of Google knows of one page. A refusal keeps the sentences the old app had, and says whether asking
//! again later can help.

use ever_pinler_core::contract::Answer;
use ever_pinler_plugin_api::outbound::{HttpRequest, Method, Reason};
use ever_pinler_site_source_api::{InspectAsk, Inspection, InspectionRefused};
use ever_pinler_supplier_evidence::values::{object, text};
use serde_json::{Value, json};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use url::Url;

use super::GoogleSource;
use super::session::NoAnswer;
use super::words::About;
use crate::INSPECTION_HOST;
use crate::property::SearchProperty;
use crate::wire::{Failed, Refused, Row, Why, address};

/// The longest wait for one inspection.
const INSPECTION_MS: u64 = 30_000;
/// The one host a report may be at.
const REPORT_HOST: &str = "search.google.com";
const NO_VERDICT: &str = "VERDICT_UNSPECIFIED";
/// The verdict of a page that is in the index.
const INDEXED: &str = "PASS";

const NOT_REACHED: &str = "Search Console could not be reached.";
const NOT_IN_TIME: &str = "Search Console did not answer within 30 seconds.";
const UNREADABLE: &str = "Search Console sent an answer Pinler could not read.";

const fn refused(sentence: String, retry: bool) -> InspectionRefused {
    InspectionRefused { sentence, retry }
}

/// The report opens Search Console itself, so an address of any other place is dropped before it reaches a page.
fn report_link(value: Option<&Value>) -> Option<String> {
    let link = Url::parse(text(value)).ok()?;
    let is_report = link.scheme() == "https" && link.host_str() == Some(REPORT_HOST);
    is_report.then(|| link.into())
}

fn inspection(answer: &Row) -> Inspection {
    let result = object(answer.get("inspectionResult"));
    let status = object(result.get("indexStatusResult"));
    let verdict = match text(status.get("verdict")) {
        "" => NO_VERDICT,
        verdict => verdict,
    };
    let coverage = text(status.get("coverageState"));
    let crawled = text(status.get("lastCrawlTime"));
    Inspection {
        indexed: verdict == INDEXED,
        verdict: verdict.to_owned(),
        coverage: (!coverage.is_empty()).then(|| coverage.to_owned()),
        last_crawl_at: OffsetDateTime::parse(crawled, &Rfc3339).ok(),
        report_link: report_link(result.get("inspectionResultLink")),
    }
}

/// What a person reads when Google does not say what it knows of a page.
fn refusal(property: &str, failed: &Failed) -> InspectionRefused {
    let Refused { status, why, .. } = match failed {
        Failed::NotAnswered(error) => {
            let is_late = matches!(error.reason, Reason::TimedOut | Reason::ConnectionTimedOut);
            let sentence = if is_late { NOT_IN_TIME } else { NOT_REACHED };
            return refused(sentence.to_owned(), true);
        }
        Failed::Unreadable(_) => return refused(UNREADABLE.to_owned(), true),
        Failed::Refused(refused) => *refused,
    };
    match why {
        Why::NotAllowed => refused(crate::Google::SearchConsole.cannot_read(property), false),
        Why::Limit => refused(
            format!("Search Console reached its inspection limit for {property} for now."),
            true,
        ),
        Why::Wrong if status == 400 => refused(
            format!("Search Console did not accept this address for {property}."),
            false,
        ),
        Why::SignIn | Why::Busy | Why::Wrong => {
            refused(format!("Search Console answered {status}."), true)
        }
    }
}

impl GoogleSource {
    pub(super) async fn inspection(
        &self,
        ask: &InspectAsk,
    ) -> Answer<Result<Inspection, InspectionRefused>> {
        let InspectAsk {
            property,
            address: page,
        } = ask;
        let covers = SearchProperty::read(property);
        let page_in = Url::parse(page).ok().filter(|page| {
            covers
                .as_ref()
                .is_some_and(|property| property.contains(page))
        });
        let Some(page_in) = page_in else {
            let sentence =
                format!("The connected Search Console property {property} does not cover {page}.");
            return Ok(Err(refused(sentence, false)));
        };
        let url = format!("https://{INSPECTION_HOST}/v1/urlInspection/index:inspect");
        let body = json!({ "inspectionUrl": page_in.as_str(), "siteUrl": property });
        let request = HttpRequest::new(Method::Post, address(&url)?).json(&body);
        match self.session.ask(request, INSPECTION_MS).await {
            Ok(answer) => Ok(Ok(inspection(&answer))),
            Err(NoAnswer::Failed(failed)) => Ok(Err(refusal(property, &failed))),
            Err(NoAnswer::NotRenewed(_)) => {
                let sentence = self.google().not_renewed().to_owned();
                Ok(Err(refused(sentence, true)))
            }
            Err(no) => Err(no.into_call(self.google(), About::Property(property))),
        }
    }
}

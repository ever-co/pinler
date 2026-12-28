// SPDX-License-Identifier: Apache-2.0
//! One search, sent once.
//!
//! The supplier counts a search when it arrives, whether its answer comes back or not. So nothing here sends one twice.
//! The answer names the search in a header before its body arrives. With that name the finished search can be read from
//! the supplier's archive as often as it takes, for nothing: when the supplier is still working on it, when the body
//! broke off, and when the supplier failed after it had taken the search.

use std::time::Duration;

use ever_pinler_core::contract::{Answer, CallError, Failure};
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::outbound::{HttpAnswer, HttpRequest, Outbound};
use ever_pinler_research_provider_api::LONGEST_ANSWER;
use ever_pinler_supplier_evidence::values::{is_set, object, text};
use ever_pinler_supplier_evidence::{
    Details, KEY_CHECK_TIMEOUT_MS, already_paid, failed, json_object, limits, names_an_error,
    read_object, receipt_time,
};
use serde_json::{Map, Value};
use tokio::time::{Instant, sleep};
use url::Url;

use crate::KEY_FIELD;

const SEARCH: &str = "https://serpapi.com/search.json";
const ARCHIVE: &str = "https://serpapi.com/searches/";
const ACCOUNT: &str = "https://serpapi.com/account.json";
/// The header that names the search.
const RECEIPT: &str = "serpapi-search-id";
/// A search with less time than this is not sent, because its answer would come too late and be paid for.
const SHORTEST_SEARCH: Duration = Duration::from_secs(30);
/// How long the archive is asked for a search in all, and the pause before it is asked again. A search ends this much
/// before the run does, so the archive can still be asked for it.
const ARCHIVE_TIME: Duration = Duration::from_secs(60);
const ARCHIVE_PAUSE: Duration = Duration::from_secs(2);

/// The parameters of a search, without the key.
pub(crate) type Parameters = Vec<(&'static str, String)>;

/// The moment a run ends at the latest, which all its searches share.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Deadline(Instant);

impl Deadline {
    /// The end of a run that begins now.
    pub(crate) fn from_now() -> Self {
        Self(Instant::now() + LONGEST_ANSWER)
    }

    /// How long a search may take that is sent now. Five minutes for the first one: a search without the supplier's
    /// cache is collected while the call waits.
    fn time_for_a_search(self) -> Answer<Duration> {
        let left = self.0.saturating_duration_since(Instant::now());
        let time = left.saturating_sub(ARCHIVE_TIME);
        if time < SHORTEST_SEARCH {
            let log = "There was no time left for another search.";
            return Err(CallError::permanent("out_of_time", log));
        }
        Ok(time)
    }
}

/// A finished search.
#[derive(Debug)]
pub(crate) struct Found {
    /// What the supplier answered.
    pub(crate) data: Map<String, Value>,
    /// How often the archive was asked for it.
    pub(crate) archive_reads: u64,
}

impl Found {
    /// What the supplier says about the search itself.
    pub(crate) fn metadata(&self) -> &Map<String, Value> {
        object(self.data.get("search_metadata"))
    }

    pub(crate) fn receipt(&self) -> Receipt {
        let metadata = self.metadata();
        let id = text(metadata.get("id"));
        Receipt {
            search_id: (!id.is_empty()).then(|| id.to_owned()),
            observed_at: receipt_time(metadata),
            archive_reads: self.archive_reads,
        }
    }
}

/// Which search it was, and when the supplier made it.
#[derive(Debug, Clone)]
pub(crate) struct Receipt {
    pub(crate) search_id: Option<String>,
    pub(crate) observed_at: Option<String>,
    pub(crate) archive_reads: u64,
}

impl Receipt {
    pub(crate) fn details(&self) -> Details {
        Details::new()
            .known("searchId", self.search_id.clone())
            .known("observedAt", self.observed_at.clone())
            .with("archiveReads", self.archive_reads)
    }
}

/// Sends a search, and waits for its answer.
pub(crate) async fn submit(
    host: &HostHandle,
    parameters: &Parameters,
    deadline: Deadline,
) -> Answer<Found> {
    let key = host.secret(KEY_FIELD)?.reveal();
    let http = host.http()?;
    let time = deadline.time_for_a_search()?;
    let first = Sent::new(http.as_ref(), address(SEARCH, parameters, key)?, time).await?;
    let id = match first {
        Sent::Finished(data) => {
            return Ok(Found {
                data,
                archive_reads: 0,
            });
        }
        Sent::Waiting(id) => id,
    };
    let archived = format!("{ARCHIVE}{id}.json");
    let archived = address(&archived, &Vec::new(), key)?;
    let found = from_archive(http.as_ref(), &id, &archived).await;
    found.map_err(already_paid)
}

/// The same, for a search that must have succeeded. It may have found nothing.
pub(crate) async fn completed(
    host: &HostHandle,
    parameters: &Parameters,
    deadline: Deadline,
) -> Answer<Found> {
    let found = submit(host, parameters, deadline).await?;
    if names_an_error(&found.data) || text(found.metadata().get("status")) == "Error" {
        let log = "The search supplier could not complete the query. Check account quota and market availability.";
        return Err(CallError::permanent("search_failed", log));
    }
    Ok(found)
}

/// Asks for the state of the account, which costs no search. Only a key the supplier knows gets an answer.
pub(crate) async fn account(host: &HostHandle) -> Answer<Map<String, Value>> {
    let key = host.secret(KEY_FIELD)?.reveal();
    let request = HttpRequest::get(address(ACCOUNT, &Vec::new(), key)?);
    let http = host.http()?.as_ref();
    json_object(http, "SerpApi", request, KEY_CHECK_TIMEOUT_MS).await
}

/// The key is a parameter, so an address is never written to a log.
fn address(base: &str, parameters: &Parameters, key: &str) -> Answer<Url> {
    let url = Url::parse(base);
    let mut url =
        url.map_err(|error| CallError::permanent("invalid_address", error.to_string()))?;
    url.query_pairs_mut()
        .extend_pairs(parameters)
        .append_pair("api_key", key);
    Ok(url)
}

/// What came back at once.
enum Sent {
    /// The finished search.
    Finished(Map<String, Value>),
    /// Only its name.
    Waiting(String),
}

impl Sent {
    async fn new(http: &dyn Outbound, url: Url, time: Duration) -> Answer<Self> {
        let request = HttpRequest::get(url).options(limits(milliseconds(time)));
        let answer = http.open(request).await?;
        let status = answer.status;
        let named = answer.header(RECEIPT).filter(|id| is_receipt(id));
        let named = named.map(str::to_owned);
        if !(200..300).contains(&status) {
            let log = format!("Search supplier returned HTTP {status}.");
            let refused = failed(status, answer.header("retry-after"), log);
            return named
                .filter(|_| status == 408 || status >= 500)
                .map(Self::Waiting)
                .ok_or(refused);
        }
        let read = match answer.collect().await {
            Ok(answer) => read_object("Search supplier", &answer.body.0),
            Err(error) => Err(error.into()),
        };
        match (read, named) {
            (Ok(data), named) => Self::read(data, named),
            (Err(_), Some(named)) => Ok(Self::Waiting(named)),
            (Err(error), None) => Err(CallError {
                log: "Search supplier returned an unreadable response.".to_owned(),
                ..error
            }),
        }
    }

    /// `named` is the name of the search in the header, which counts more than the one in the body.
    fn read(mut data: Map<String, Value>, named: Option<String>) -> Answer<Self> {
        let mut metadata = object(data.get("search_metadata")).clone();
        if let Some(named) = named {
            let id = metadata.get("id");
            if is_set(id) && text(id) != named {
                let log = "Search supplier returned conflicting receipts.";
                return Err(CallError::permanent("wrong_receipt", log));
            }
            metadata.insert("id".to_owned(), named.into());
            data.insert("search_metadata".to_owned(), metadata.clone().into());
        }
        if !is_pending(&metadata) {
            return Ok(Self::Finished(data));
        }
        let id = text(metadata.get("id"));
        if !is_receipt(id) {
            let log = "The pending search returned no valid archive receipt.";
            return Err(CallError::permanent("no_receipt", log));
        }
        Ok(Self::Waiting(id.to_owned()))
    }
}

/// Reads a search that was sent from the archive, until it is finished. Reading costs nothing, so an archive that is busy
/// or out of reach is asked again as well.
async fn from_archive(http: &dyn Outbound, id: &str, url: &Url) -> Answer<Found> {
    let end = Instant::now() + ARCHIVE_TIME;
    let mut archive_reads = 0;
    loop {
        let left = end.saturating_duration_since(Instant::now());
        let request = HttpRequest::get(url.clone()).options(limits(milliseconds(left)));
        archive_reads += 1;
        let read = match http.send(request).await {
            Ok(answer) => archived(&answer, id)?,
            Err(error) => Archived::not_yet(error.into())?,
        };
        let why = match read {
            Archived::Finished(data) => {
                return Ok(Found {
                    data,
                    archive_reads,
                });
            }
            Archived::NotYet(why) => why,
        };
        if end.saturating_duration_since(Instant::now()) <= ARCHIVE_PAUSE {
            return Err(why);
        }
        sleep(ARCHIVE_PAUSE).await;
    }
}

/// What the archive has of a search.
enum Archived {
    Finished(Map<String, Value>),
    /// Nothing yet, and what a run ends with that stops here.
    NotYet(CallError),
}

impl Archived {
    /// A failure that may be over at the next look, else the failure itself.
    fn not_yet(error: CallError) -> Answer<Self> {
        if error.kind == Failure::Retry {
            Ok(Self::NotYet(error))
        } else {
            Err(error)
        }
    }
}

fn archived(answer: &HttpAnswer, id: &str) -> Answer<Archived> {
    let status = answer.status;
    if !answer.is_success() {
        let log = format!("Search archive returned HTTP {status}.");
        if status == 408 || status >= 500 {
            return Ok(Archived::NotYet(CallError::permanent("not_archived", log)));
        }
        return Archived::not_yet(failed(status, None, log));
    }
    let data = read_object("Search archive", &answer.body.0)?;
    let metadata = object(data.get("search_metadata"));
    if text(metadata.get("id")) != id {
        let log = "Search archive returned a different receipt.";
        return Err(CallError::permanent("wrong_receipt", log));
    }
    if is_pending(metadata) {
        let log = "The search was not finished in time.";
        return Ok(Archived::NotYet(CallError::answer_lost(log)));
    }
    Ok(Archived::Finished(data))
}

fn is_pending(metadata: &Map<String, Value>) -> bool {
    matches!(text(metadata.get("status")), "Queued" | "Processing")
}

/// Whether a text is the name of a search. It becomes a part of an address.
fn is_receipt(id: &str) -> bool {
    id.len() == 24 && id.bytes().all(|sign| sign.is_ascii_hexdigit())
}

fn milliseconds(time: Duration) -> u64 {
    u64::try_from(time.as_millis()).unwrap_or(u64::MAX)
}

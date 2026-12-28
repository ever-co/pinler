// SPDX-License-Identifier: Apache-2.0
//! The document of a server, kept on the computer so that not every command loads it again.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest as _, Sha256};
use url::Url;

use super::operation::Document;
use crate::base::answer::{Answer, Body, Sender, refusal};
use crate::base::client::{Client, Request};
use crate::base::failure::{Failure, Kind, Outcome};
use crate::base::files::{self, Readers};

/// Where servers serve the document. The old one knows the first place only.
const PLACES: [&str; 2] = ["/openapi.yaml", "/openapi.json"];
/// A copy younger than this is used without asking the server.
const FRESH: Duration = Duration::from_secs(3600);

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Copy {
    place: String,
    tag: Option<String>,
    document: Value,
}

/// The document of the server behind `client`. `anew` asks the server whatever the age of the copy.
pub(crate) fn document(client: &Client, cache: &Path, anew: bool) -> Outcome<Document> {
    let path = path(cache, client.server());
    let copy = load(&path);
    if let Some(copy) = copy.as_ref().filter(|_| !anew && is_fresh(&path))
        && let Some(document) = Document::read(&copy.document)
    {
        return Ok(document);
    }
    match fetch(client, copy.as_ref()) {
        Ok(Some(new)) => {
            let document = Document::read(&new.document).ok_or_else(no_document)?;
            keep(&path, &new);
            Ok(document)
        }
        Ok(None) => {
            let copy = copy.ok_or_else(no_document)?;
            keep(&path, &copy);
            Document::read(&copy.document).ok_or_else(no_document)
        }
        // Without the server an older copy still explains the operations.
        Err(failure) => copy
            .and_then(|copy| Document::read(&copy.document))
            .ok_or(failure),
    }
}

fn path(cache: &Path, server: &Url) -> PathBuf {
    let digest = Sha256::digest(server.as_str());
    let digits: Vec<String> = digest[..8]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    cache.join(format!("api-{}.json", digits.concat()))
}

fn load(path: &Path) -> Option<Copy> {
    let text = fs::read_to_string(path).ok()?;
    serde_json::from_str(&text).ok()
}

fn is_fresh(path: &Path) -> bool {
    let written = fs::metadata(path).and_then(|known| known.modified());
    let age = written.ok().and_then(|written| written.elapsed().ok());
    age.is_some_and(|age| age < FRESH)
}

/// A copy that cannot be kept is loaded again next time, so nobody is told.
fn keep(path: &Path, copy: &Copy) {
    let text = serde_json::to_string(copy).unwrap_or_default();
    let _ = files::write(path, &text, Readers::Usual);
}

/// The document from the server. None: the copy is still the newest.
fn fetch(client: &Client, copy: Option<&Copy>) -> Outcome<Option<Copy>> {
    let places = copy.map(|copy| copy.place.as_str()).into_iter();
    let places = places.chain(PLACES);
    for place in places {
        let mut request = Request::get(place);
        let tag = copy.filter(|copy| copy.place == place);
        if let Some(tag) = tag.and_then(|copy| copy.tag.as_ref()) {
            request = request.header("If-None-Match", tag);
        }
        let answer = client.ask(&request)?;
        match answer.status {
            304 => return Ok(None),
            404 => {}
            200 => return read(place, answer).map(Some),
            _ => return Err(refusal(&answer, Sender::Key)),
        }
    }
    Err(no_document())
}

fn read(place: &str, answer: Answer) -> Outcome<Copy> {
    let tag = answer.header("etag").map(str::to_owned);
    let document = match answer.body {
        Body::Json(document) => Some(document),
        Body::Text(text) => serde_saphyr::from_str(&text).ok(),
        Body::Broken | Body::Empty => None,
    };
    let document = document.filter(|document| document.get("paths").is_some());
    Ok(Copy {
        place: place.to_owned(),
        tag,
        document: document.ok_or_else(no_document)?,
    })
}

fn no_document() -> Failure {
    Failure::new(
        Kind::Server,
        "The server gives no API document, so its operations are not known.",
    )
    .next("Check the address of the server with `pinler whoami`.")
}

// SPDX-License-Identifier: Apache-2.0
//! The built web app, as files in a folder.

use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use axum::Router;
use axum::extract::{Request, State};
use axum::http::{HeaderValue, Method, Uri, header};
use axum::middleware::{Next, from_fn, from_fn_with_state};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::any;
use ever_pinler_http::{Nonce, no_operation};
use percent_encoding::percent_decode_str;
use tower_http::services::ServeDir;

use crate::boot::Told;
use crate::door::Shared;
use crate::entry::EntryPage;

/// The source of the program as one file, put beside the app when an image is built.
const SOURCE: &str = "source/ever-pinler-source.tar.gz";
/// Files under this address have their content in their name.
const NAMED_BY_CONTENT: &str = "/assets/";
/// The entry page by the name of its file. The file alone has neither the boot document nor the nonce its scripts need.
const ENTRY: &str = "/index.html";
const ENTRY_FILE: &str = "index.html";
const KEEP: HeaderValue = HeaderValue::from_static("public, max-age=31536000, immutable");
const NEVER_KEEP: HeaderValue = HeaderValue::from_static("no-store");
const ASK_AGAIN: HeaderValue = HeaderValue::from_static("no-cache");

/// The folder is not a built web app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoApp(pub PathBuf);

impl std::fmt::Display for NoApp {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{} has no index.html", self.0.display())
    }
}

impl std::error::Error for NoApp {}

/// The files of the web app.
#[derive(Debug, Clone)]
pub struct AppFiles {
    folder: PathBuf,
    entry: EntryPage,
}

/// What the entry page is made of, again for every answer.
#[derive(Debug, Clone)]
struct Entry {
    page: Arc<EntryPage>,
    shared: Arc<Shared>,
}

impl AppFiles {
    /// The app built into `folder`.
    pub fn open(folder: &Path) -> Result<Self, NoApp> {
        let entry = std::fs::read_to_string(folder.join("index.html"));
        let entry = entry.map_err(|_| NoApp(folder.to_owned()))?;
        Ok(Self {
            folder: folder.to_owned(),
            entry: EntryPage::new(&entry),
        })
    }

    /// Whether the source of the program can be had here, as its licence wants it.
    pub(crate) fn offer_source(&self) -> bool {
        self.folder.join(SOURCE).is_file()
    }

    /// Answers every address: a file with its content, an address of the app with the entry page, and what can be
    /// neither with 404.
    pub(crate) fn into_router(self, shared: &Arc<Shared>) -> Router {
        let spellings = Arc::new(Spellings::of(&self.folder));
        let entry = any(entry_page).with_state(Entry {
            page: Arc::new(self.entry),
            shared: shared.clone(),
        });
        let files = ServeDir::new(&self.folder)
            .append_index_html_on_directories(false)
            .precompressed_br()
            .precompressed_gzip()
            .call_fallback_on_method_not_allowed(true)
            .fallback(entry.clone());
        let served = Router::new()
            .route(ENTRY, entry)
            .fallback_service(files)
            .layer(from_fn(say_how_long_to_keep));
        Router::new()
            .fallback_service(served)
            .layer(from_fn_with_state(spellings, entry_by_any_spelling))
    }
}

/// What opens the entry file in the folder of the app, under any name.
struct Spellings {
    folder: PathBuf,
    /// The entry file as the file system names it.
    entry: Option<PathBuf>,
}

impl Spellings {
    fn of(folder: &Path) -> Self {
        Self {
            folder: folder.to_owned(),
            entry: std::fs::canonicalize(folder.join(ENTRY_FILE)).ok(),
        }
    }

    /// Whether the file server would open the entry file for this path, other than by its own name. A file system
    /// may open it by a name that looks nothing like it, such as a short name or the name of its data stream on
    /// Windows, so any other name is compared by the file it opens.
    fn open_the_entry(&self, path: &str) -> bool {
        if path == ENTRY {
            return false;
        }
        let Some(name) = only_name(path) else {
            return false;
        };
        if name == ENTRY_FILE {
            return true;
        }
        let opened = std::fs::canonicalize(self.folder.join(name));
        matches!((opened, &self.entry), (Ok(opened), Some(entry)) if opened == *entry)
    }
}

/// Sends another spelling of the entry file to the entry page before the files are routed. The file server decodes a
/// path and skips its empty and `.` parts.
async fn entry_by_any_spelling(
    State(spellings): State<Arc<Spellings>>,
    mut request: Request,
    next: Next,
) -> Response {
    if spellings.open_the_entry(request.uri().path()) {
        *request.uri_mut() = Uri::from_static(ENTRY);
    }
    next.run(request).await
}

/// The one name a path holds, read as the file server reads it: decoded, without empty and `.` parts.
fn only_name(path: &str) -> Option<String> {
    let decoded = percent_decode_str(path.trim_start_matches('/'));
    let decoded = decoded.decode_utf8().ok()?;
    let parts = Path::new(&*decoded).components();
    let mut named = parts.filter(|part| *part != Component::CurDir);
    let Some(Component::Normal(name)) = named.next() else {
        return None;
    };
    if named.next().is_some() {
        return None;
    }
    name.to_str().map(str::to_owned)
}

/// The app has its own page for an address it does not know, so every address that is not a file gets the entry page.
/// It says who is signed in, so no copy of it is kept.
async fn entry_page(State(entry): State<Entry>, nonce: Nonce, request: Request) -> Response {
    let reads = matches!(*request.method(), Method::GET | Method::HEAD);
    if !reads || is_file(request.uri().path()) {
        return no_operation(request).await.into_response();
    }
    let (parts, _) = request.into_parts();
    let Entry { page, shared } = entry;
    let told = shared.boot.read(&parts, shared.source_offer).await;
    let told = told.inspect_err(|error| tracing::warn!(?error, "a page without its boot document"));
    let told = told.ok();
    let page = page.with(told.as_ref().map(|told| &told.boot), &nonce);
    let forgotten = told.as_ref().map(Told::forgotten);
    let kept = [(header::CACHE_CONTROL, NEVER_KEEP)];
    (forgotten, kept, Html(page)).into_response()
}

/// Whether the last part of a path looks like the name of a file. A missing one must not answer with a page; the entry
/// page by its own name is the page.
fn is_file(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or_default();
    let names_a_file = path.starts_with(NAMED_BY_CONTENT) || name.contains('.');
    names_a_file && path != ENTRY
}

async fn say_how_long_to_keep(request: Request, next: Next) -> Response {
    let named_by_content = request.uri().path().starts_with(NAMED_BY_CONTENT);
    let mut answer = next.run(request).await;
    let keep = named_by_content && !answer.status().is_client_error();
    let rule = if keep { KEEP } else { ASK_AGAIN };
    let headers = answer.headers_mut();
    headers.entry(header::CACHE_CONTROL).or_insert(rule);
    answer
}

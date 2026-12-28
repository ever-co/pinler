// SPDX-License-Identifier: Apache-2.0
//! The pages a site lists in its sitemaps, with what could not be read and why.

use std::collections::{HashSet, VecDeque};

use ever_pinler_crawler::sitemap::{self, ListKind, Unreadable};
use url::Url;

use crate::address::{check_scope, led_to, without_fragment};
use crate::{Answer, Failure, Longest, Site, Wanted};

const LONGEST_LOCATION: usize = 2048;

const NOT_A_SITEMAP: &str = "The response is not a supported, well-formed XML sitemap.";
const NOTHING_IN_IT: &str = "The sitemap did not contain a urlset or sitemapindex.";

/// The sentences about what a search left out.
pub mod note {
    /// An entry names no address of the site.
    pub const SKIPPED: &str =
        "One or more sitemap locations were invalid or outside the project scope.";
    /// A file was not read.
    pub const UNAVAILABLE: &str = "One or more sitemap documents were unavailable.";
    /// The robots file was not read, so nobody knows which sitemaps it names.
    pub const NO_DECLARATIONS: &str =
        "Unable to read sitemap declarations or establish crawl permissions from robots.txt.";
    /// The robots file names more sitemaps than are looked at.
    pub const MANY_DECLARED: &str = "Robots sitemap declaration limit reached.";
    /// There are more files than are read.
    pub const MANY_DOCUMENTS: &str = "Sitemap document limit reached.";
    /// The files have more entries than are looked at.
    pub const MANY_ENTRIES: &str = "Sitemap entry limit reached.";
    /// An index names another one deeper than a search goes.
    pub const TOO_DEEP: &str = "Sitemap index depth limit reached.";
}

/// How far a search goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// How many files are read.
    pub documents: usize,
    /// How deep an index may name other indexes.
    pub index_depth: u8,
    /// How many entries of all files together are looked at.
    pub entries: usize,
    /// How many sitemaps of a robots file are looked at.
    pub declarations: usize,
    /// The most bytes of one file.
    pub bytes: usize,
}

impl Limits {
    /// The search for the pages an article can link to.
    pub const LINK_HUB: Self = Self::of_an_audit(100);

    /// The search of an audit of so many pages.
    #[must_use]
    pub const fn of_an_audit(pages: usize) -> Self {
        Self {
            documents: 8,
            index_depth: 2,
            entries: 100,
            declarations: 100,
            bytes: if pages > 20 { 4_000_000 } else { 512_000 },
        }
    }
}

/// Where the sitemaps of a site were found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// Somebody named the file.
    Given,
    /// The robots file names them, or could not be read.
    RobotsFile,
    /// At the usual address.
    UsualAddress,
}

impl Source {
    /// Its word in a result.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Given => "configured",
            Self::RobotsFile => "robots.txt",
            Self::UsualAddress => "conventional",
        }
    }
}

/// Who named a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NamedBy {
    /// The place the search began at.
    Start(Source),
    /// The index at this address.
    Index(Url),
}

/// What became of a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// It is a list.
    Listed {
        /// What its entries are.
        kind: ListKind,
        /// How many it has. A file of more than 50,000, the most the standard allows, has that many here.
        entries: usize,
        /// How many were looked at.
        considered: usize,
    },
    /// Another address led to the same file before.
    AlreadyRead,
    /// It was not read.
    Unavailable(Failure),
}

/// A file the search asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileRead {
    /// Its address.
    pub url: Url,
    /// Who named it.
    pub named_by: NamedBy,
    /// How many indexes lie between it and the start.
    pub depth: u8,
    /// The address that answered, and its status.
    pub answered: Option<(Url, u16)>,
    /// What became of it.
    pub outcome: Outcome,
}

/// A page a sitemap lists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedPage {
    /// Its address, without the part after `#`.
    pub url: Url,
    /// The first file that lists it.
    pub list: Url,
}

/// What a search found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// Where the sitemaps were found.
    pub source: Source,
    /// How many sitemaps the robots file names. None: it was not asked, or could not be read.
    pub declared: Option<usize>,
    /// The files, in the order they were read.
    pub files: Vec<FileRead>,
    /// The pages, each once, in the order they were found.
    pub pages: Vec<ListedPage>,
    /// How many files were read to their end.
    pub read: usize,
    /// How many entries were looked at.
    pub considered: usize,
    /// How many entries and declarations name no address of the site.
    pub skipped: usize,
    /// What a person should know about the list, each sentence once.
    pub notes: Vec<&'static str>,
}

impl Found {
    /// Whether the list is all the site has: it holds pages, and no limit and no file that could not be read cut it
    /// short. A page a complete list does not name is no longer in the sitemaps.
    #[must_use]
    pub fn is_complete(&self) -> bool {
        !self.pages.is_empty() && self.notes.iter().all(|one| *one == note::SKIPPED)
    }
}

/// Lists the pages in a sitemap somebody named, else in those the robots file of the start names, else in the one at
/// the usual address. A file that cannot be read is told in the answer.
pub async fn discover(
    site: &mut Site<'_>,
    start: &Url,
    given: Option<&Url>,
    limits: Limits,
) -> Found {
    let mut search = Search {
        site,
        limits,
        waiting: VecDeque::new(),
        known: HashSet::new(),
        done: HashSet::new(),
        listed: HashSet::new(),
        found: Found {
            source: Source::RobotsFile,
            declared: None,
            files: Vec::new(),
            pages: Vec::new(),
            read: 0,
            considered: 0,
            skipped: 0,
            notes: Vec::new(),
        },
    };
    search.begin(start, given).await;
    while let Some(file) = search.waiting.pop_front() {
        search.read(file).await;
        if search.found.considered >= limits.entries && !search.waiting.is_empty() {
            search.note(note::MANY_ENTRIES);
            break;
        }
    }
    search.found
}

struct File {
    url: Url,
    named_by: NamedBy,
    depth: u8,
}

struct Search<'a, 'b> {
    site: &'a mut Site<'b>,
    limits: Limits,
    waiting: VecDeque<File>,
    /// Every file that was put into the row.
    known: HashSet<Url>,
    /// Every file that was read, by the address that answered.
    done: HashSet<Url>,
    /// Every page that was found.
    listed: HashSet<Url>,
    found: Found,
}

impl Search<'_, '_> {
    fn note(&mut self, note: &'static str) {
        if !self.found.notes.contains(&note) {
            self.found.notes.push(note);
        }
    }

    async fn begin(&mut self, start: &Url, given: Option<&Url>) {
        if let Some(given) = given {
            self.begin_at(Source::Given, given.clone());
            return;
        }
        let mut home = without_fragment(start.clone());
        home.set_query(None);
        home.set_path("/");
        let Ok(declared) = self.site.declared_sitemaps(&home).await else {
            self.note(note::NO_DECLARATIONS);
            return;
        };
        self.found.declared = Some(declared.len());
        if declared.is_empty() {
            home.set_path("/sitemap.xml");
            self.begin_at(Source::UsualAddress, home);
            return;
        }
        if declared.len() > self.limits.declarations {
            self.note(note::MANY_DECLARED);
        }
        for address in declared.iter().take(self.limits.declarations) {
            if let Some(url) = self.location(Some(address)) {
                self.begin_at(Source::RobotsFile, url);
            }
        }
    }

    fn begin_at(&mut self, source: Source, url: Url) {
        self.found.source = source;
        self.add(File {
            url,
            named_by: NamedBy::Start(source),
            depth: 0,
        });
    }

    fn add(&mut self, file: File) {
        if self.known.contains(&file.url) {
            return;
        }
        if file.depth > self.limits.index_depth {
            self.note(note::TOO_DEEP);
            return;
        }
        if self.known.len() >= self.limits.documents {
            self.note(note::MANY_DOCUMENTS);
            return;
        }
        self.known.insert(file.url.clone());
        self.waiting.push_back(file);
    }

    /// The address an entry names. One that is none, or that belongs to another site, is counted.
    fn location(&mut self, address: Option<&str>) -> Option<Url> {
        let short = address.filter(|address| address.len() <= LONGEST_LOCATION);
        let url = short.and_then(|address| Url::parse(address).ok());
        let url = url.and_then(|url| led_to(url.as_str(), &url).ok());
        let own = url.filter(|url| check_scope(url, self.site.name()).is_ok());
        if own.is_none() {
            self.found.skipped += 1;
            self.note(note::SKIPPED);
        }
        own.map(without_fragment)
    }

    /// Reads a file and takes its addresses.
    async fn read(&mut self, file: File) {
        if self.done.contains(&file.url) {
            return;
        }
        let wanted = Wanted {
            accept: "application/xml,text/xml;q=0.9,*/*;q=0.1",
            body: Some(Longest {
                bytes: self.limits.bytes,
                sentence: "Sitemap exceeds the XML byte limit.",
            }),
        };
        let mut answered = None;
        let outcome = match self.site.read(&file.url, wanted).await {
            Ok(mut answer) => {
                answer.url = without_fragment(answer.url);
                answered = Some((answer.url.clone(), answer.status));
                self.take(&answer, file.depth)
            }
            Err(failure) => Err(failure),
        };
        let outcome = outcome.unwrap_or_else(|failure| {
            self.note(note::UNAVAILABLE);
            Outcome::Unavailable(failure)
        });
        self.found.files.push(FileRead {
            url: file.url,
            named_by: file.named_by,
            depth: file.depth,
            answered,
            outcome,
        });
    }

    fn take(&mut self, answer: &Answer, depth: u8) -> Result<Outcome, Failure> {
        if !answer.is_success() {
            let sentence = format!("Sitemap returned HTTP {}.", answer.status);
            return Err(Failure::said(sentence));
        }
        if self.done.contains(&answer.url) {
            return Ok(Outcome::AlreadyRead);
        }
        let left = self.limits.entries - self.found.considered;
        let List {
            kind,
            entries,
            addresses,
        } = List::read(&answer.body, left)?;
        self.done.insert(answer.url.clone());
        self.found.read += 1;
        let considered = addresses.len();
        self.found.considered += considered;
        if entries > considered {
            self.note(note::MANY_ENTRIES);
        }
        for address in addresses {
            let Some(url) = self.location(address.as_deref()) else {
                continue;
            };
            match kind {
                ListKind::Lists => self.add(File {
                    url,
                    named_by: NamedBy::Index(answer.url.clone()),
                    depth: depth + 1,
                }),
                ListKind::Pages if self.listed.insert(url.clone()) => {
                    let list = answer.url.clone();
                    self.found.pages.push(ListedPage { url, list });
                }
                ListKind::Pages => {}
            }
        }
        Ok(Outcome::Listed {
            kind,
            entries,
            considered,
        })
    }
}

/// The entries of one file.
struct List {
    kind: ListKind,
    entries: usize,
    /// The first ones. None: the entry names no address.
    addresses: Vec<Option<String>>,
}

impl List {
    fn read(body: &[u8], most: usize) -> Result<Self, Failure> {
        // A byte in another encoding spoils its own letter and not the list.
        let text = String::from_utf8_lossy(body);
        let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
        let text = text.trim_ascii_start().as_bytes();
        if text.is_empty() {
            return Err(Failure::said(NOTHING_IN_IT));
        }
        // The shared reader takes packed files and plain lists too. A search never did.
        if !text.starts_with(b"<") {
            return Err(Failure::said(NOT_A_SITEMAP));
        }
        let (mut entries, mut addresses, mut kind) = (0, Vec::new(), None);
        let read = sitemap::read(text, &mut |of, entry| {
            kind = Some(of);
            entries += 1;
            if addresses.len() < most {
                addresses.push(entry.address);
            }
        });
        // A file with more entries than the standard allows is read up to there.
        let kind = match read {
            Err(Unreadable::TooManyEntries) => kind.ok_or(Unreadable::TooManyEntries),
            read => read,
        };
        Ok(Self {
            kind: kind.map_err(|error| Failure::said(error.to_string()))?,
            entries,
            addresses,
        })
    }
}

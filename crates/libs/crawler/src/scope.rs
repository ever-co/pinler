// SPDX-License-Identifier: Apache-2.0
//! Which addresses belong to a crawl. Nothing else is ever opened.

use ever_pinler_plugin_api::outbound::AllowedHost;
use serde::{Deserialize, Serialize};
use url::Url;

use crate::address::{LONGEST_ADDRESS, path_and_query};
use crate::pattern::{Pattern, comparable};

/// What a crawl may read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Scope {
    /// The host of the site in lower case, without `www.`.
    host: String,
    /// Whether every name below the host belongs to the site too.
    #[serde(default)]
    with_names_below: bool,
    /// The folder the crawl stays in, such as `/blog/`.
    #[serde(default)]
    folder: Option<String>,
    /// Only paths that fit one of these. None: every path.
    #[serde(default)]
    include: Vec<Pattern>,
    /// Never a path that fits one of these.
    #[serde(default)]
    exclude: Vec<Pattern>,
}

/// Why an address does not belong to a crawl.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outside {
    /// It belongs to another site, or uses a port that is none of the web.
    OtherSite,
    /// It lies beside the folder the crawl stays in.
    OtherFolder,
    /// It fits none of the paths to include.
    NotIncluded,
    /// It fits a path to leave out.
    Excluded,
    /// It is longer than a crawl reads.
    TooLong,
}

impl Scope {
    /// Every page of one host. `www.` in front counts as the same site, whichever way it was written.
    #[must_use]
    pub fn of_host(host: &str) -> Self {
        Self {
            host: bare(host).to_owned(),
            with_names_below: false,
            folder: None,
            include: Vec::new(),
            exclude: Vec::new(),
        }
    }

    /// With every name below the host, such as `docs.example.com` for `example.com`.
    #[must_use]
    pub fn with_names_below(mut self, wanted: bool) -> Self {
        self.with_names_below = wanted;
        self
    }

    /// Only the pages of one folder. `/blog` and `/blog/` are the same one.
    #[must_use]
    pub fn in_folder(mut self, folder: &str) -> Self {
        let name = folder.trim().trim_matches('/');
        self.folder = (!name.is_empty()).then(|| comparable(&format!("/{name}/")));
        self
    }

    /// Only paths that fit one of these patterns.
    #[must_use]
    pub fn including<T: AsRef<str>>(mut self, patterns: &[T]) -> Self {
        self.include = read_all(patterns);
        self
    }

    /// No path that fits one of these patterns.
    #[must_use]
    pub fn excluding<T: AsRef<str>>(mut self, patterns: &[T]) -> Self {
        self.exclude = read_all(patterns);
        self
    }

    /// Whether an address belongs to the site, whatever its path.
    #[must_use]
    pub fn is_on_site(&self, url: &Url) -> bool {
        let is_web = matches!(url.scheme(), "http" | "https");
        let is_web_port = matches!(url.port(), None | Some(80 | 443));
        let host = url.host_str().unwrap_or_default();
        is_web && is_web_port && self.has_host(host)
    }

    fn has_host(&self, host: &str) -> bool {
        let host = host.to_ascii_lowercase();
        let bare = bare(&host);
        let is_below = || {
            let start = bare.strip_suffix(self.host.as_str());
            start.is_some_and(|start| start.ends_with('.'))
        };
        bare == self.host || (self.with_names_below && is_below())
    }

    /// Why an address does not belong to the crawl. None: it does.
    #[must_use]
    pub fn leaves_out(&self, url: &Url) -> Option<Outside> {
        if !self.is_on_site(url) {
            return Some(Outside::OtherSite);
        }
        if url.as_str().len() > LONGEST_ADDRESS {
            return Some(Outside::TooLong);
        }
        let path = comparable(&path_and_query(url));
        if !self.is_in_folder(&path) {
            return Some(Outside::OtherFolder);
        }
        if fits_one(&self.exclude, &path) {
            return Some(Outside::Excluded);
        }
        if !self.include.is_empty() && !fits_one(&self.include, &path) {
            return Some(Outside::NotIncluded);
        }
        None
    }

    fn is_in_folder(&self, path: &str) -> bool {
        let Some(folder) = &self.folder else {
            return true;
        };
        let itself = folder.trim_end_matches('/');
        let after = path.strip_prefix(itself);
        path.starts_with(folder.as_str())
            || after.is_some_and(|rest| rest.is_empty() || rest.starts_with('?'))
    }

    /// The hosts the guarded client may reach for this crawl, so a redirect cannot leave the site either.
    #[must_use]
    pub fn allowed_hosts(&self) -> Vec<AllowedHost> {
        let host = |name: String, below| AllowedHost {
            name,
            below,
            by_operator: false,
        };
        if self.with_names_below {
            return vec![host(self.host.clone(), true)];
        }
        let with_www = format!("www.{}", self.host);
        vec![host(self.host.clone(), false), host(with_www, false)]
    }
}

fn read_all<T: AsRef<str>>(patterns: &[T]) -> Vec<Pattern> {
    let written = patterns.iter().map(|pattern| pattern.as_ref().trim());
    let filled = written.filter(|pattern| !pattern.is_empty());
    filled.map(Pattern::new).collect()
}

fn fits_one(patterns: &[Pattern], path: &str) -> bool {
    patterns.iter().any(|pattern| pattern.fits_comparable(path))
}

fn bare(host: &str) -> &str {
    host.strip_prefix("www.").unwrap_or(host)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn why(scope: &Scope, address: &str) -> Option<Outside> {
        scope.leaves_out(&Url::parse(address).expect("an address"))
    }

    #[test]
    fn a_site_is_its_host_with_and_without_www() {
        let site = Scope::of_host("www.example.com");
        assert_eq!(why(&site, "https://example.com/a"), None);
        assert_eq!(why(&site, "http://WWW.example.com/"), None);
        assert_eq!(why(&site, "https://example.com:443/"), None);
        for other in [
            "https://docs.example.com/",
            "https://badexample.com/",
            "https://example.com.test/",
            "https://example.com:8443/",
        ] {
            assert_eq!(why(&site, other), Some(Outside::OtherSite), "{other}");
        }
    }

    #[test]
    fn names_below_the_host_belong_to_it_when_asked_for() {
        let site = Scope::of_host("example.com").with_names_below(true);
        assert_eq!(why(&site, "https://docs.example.com/"), None);
        assert_eq!(
            why(&site, "https://badexample.com/"),
            Some(Outside::OtherSite)
        );
    }

    #[test]
    fn a_folder_holds_its_own_page_and_those_below() {
        let blog = Scope::of_host("example.com").in_folder("blog");
        assert_eq!(why(&blog, "https://example.com/blog"), None);
        assert_eq!(why(&blog, "https://example.com/blog?page=2"), None);
        assert_eq!(why(&blog, "https://example.com/blog/a"), None);
        assert_eq!(
            why(&blog, "https://example.com/blogger"),
            Some(Outside::OtherFolder)
        );
        assert_eq!(
            why(&blog, "https://example.com/"),
            Some(Outside::OtherFolder)
        );
    }

    #[test]
    fn a_path_to_leave_out_wins_over_one_to_include() {
        let site = Scope::of_host("example.com")
            .including(&["/shop/*", " "])
            .excluding(&["*?sort=", "/shop/old$"]);
        assert_eq!(why(&site, "https://example.com/shop/a"), None);
        assert_eq!(
            why(&site, "https://example.com/shop/a?sort=price"),
            Some(Outside::Excluded)
        );
        assert_eq!(
            why(&site, "https://example.com/shop/old"),
            Some(Outside::Excluded)
        );
        assert_eq!(
            why(&site, "https://example.com/about"),
            Some(Outside::NotIncluded)
        );
    }

    #[test]
    fn the_client_is_told_the_same_hosts() {
        let hosts = Scope::of_host("example.com").allowed_hosts();
        let covers = |host| hosts.iter().any(|allowed| allowed.covers(host));
        assert!(covers("example.com") && covers("www.example.com"));
        assert!(!covers("docs.example.com"));
        let wide = Scope::of_host("example.com").with_names_below(true);
        assert!(wide.allowed_hosts()[0].covers("docs.example.com"));
    }

    #[test]
    fn a_scope_survives_json() {
        let site = Scope::of_host("example.com")
            .in_folder("/blog/")
            .excluding(&["/blog/tag/*"]);
        let text = serde_json::to_string(&site).expect("a scope");
        let back: Scope = serde_json::from_str(&text).expect("the same scope");
        assert_eq!(back, site);
    }
}

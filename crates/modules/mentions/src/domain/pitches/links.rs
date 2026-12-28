// SPDX-License-Identifier: Apache-2.0
//! The sites a pitch links.

use ever_pinler_host_rules::belongs_to_site;
use ever_pinler_text_rules::passages::links_in_text;
use url::Url;

/// The sites a text links, by whose they are.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct LinkedSites {
    /// It links one of the project's own sites.
    pub(crate) own: bool,
    /// The first site it links that is neither the project's nor the one of the page.
    pub(crate) elsewhere: Option<String>,
}

/// Whose sites a text links: the project's own ones, the site of the page, or others.
pub(crate) fn linked_sites(text: &str, own_hosts: &[String], page_host: &str) -> LinkedSites {
    let own_hosts: Vec<String> = own_hosts.iter().map(|host| host.to_lowercase()).collect();
    let page_host = page_host.to_lowercase();
    let page_host = without_www(&page_host);
    let is_own = |host: &str| own_hosts.iter().any(|own| belongs_to_site(host, own));
    let hosts: Vec<String> = links_in_text(text)
        .into_iter()
        .filter_map(link_host)
        .collect();
    LinkedSites {
        own: hosts.iter().any(|host| is_own(host)),
        elsewhere: hosts
            .into_iter()
            .find(|host| !is_own(host) && !belongs_to_site(host, page_host)),
    }
}

fn link_host(link: &str) -> Option<String> {
    let url = Url::parse(link).ok()?;
    let host = url.host_str()?.to_lowercase();
    Some(without_www(&host).to_owned())
}

fn without_www(host: &str) -> &str {
    host.strip_prefix("www.").unwrap_or(host)
}

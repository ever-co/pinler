// SPDX-License-Identifier: Apache-2.0
//! Reading the home page of a site, wherever it stands on that site.

use ever_pinler_plugin_api::outbound::{
    CallOptions, HttpAnswer, HttpRequest, Outbound, OutboundError, Reason, Redirects,
};
use time::Duration;
use url::Url;

/// How many redirects lead to a home page.
const REDIRECTS: usize = 3;
/// The longest wait for one page.
const PAGE_WAIT: Duration = Duration::seconds(12);
const PAGE_BYTES: u64 = 2_000_000;
const LONGEST_ADDRESS: usize = 2048;

const OTHER_SITE: &str = "The crawl is limited to public pages on the project domain.";
const NOT_PUBLIC: &str = "The site must resolve exclusively to public internet addresses.";
const TOO_LARGE: &str = "Page exceeds the 2 MB collection limit.";
const TOO_LONG: &str = "The URL exceeds the 2048-character collection limit.";
const WITH_NAME: &str = "Only HTTP and HTTPS URLs without credentials are supported.";

/// Why no page was read.
pub(crate) enum NotRead {
    /// The site has no home page of its own. The sentence is for its owner.
    NoneThere(String),
    /// Nobody could look at it. The sentence is for its owner.
    NoAnswer(String),
    /// The operator did not let the plugin out.
    NotGranted(OutboundError),
}

/// The answers of a site that has no such page. Any other says nothing about what stands on the page.
pub(crate) const fn is_no_page(status: u16) -> bool {
    matches!(status, 404 | 410)
}

/// The home page of a host.
pub(crate) struct HomePage<'a> {
    host: &'a str,
    /// The address the owner knows.
    address: String,
    /// How long the caller still waits.
    left: Duration,
}

impl<'a> HomePage<'a> {
    pub(crate) fn of(host: &'a str, left: Duration) -> Self {
        let address = format!("https://{host}/");
        Self {
            host,
            address,
            left,
        }
    }

    /// Follows the redirects one by one, so each address is held against the site before it is read.
    pub(crate) async fn read(&self, outbound: &dyn Outbound) -> Result<HttpAnswer, NotRead> {
        let mut address = Url::parse(&self.address).map_err(|_| self.not_connected())?;
        for _ in 0..=REDIRECTS {
            self.require_own(&address)?;
            let answer = outbound.send(self.request(address)).await;
            let answer = answer.map_err(|error| self.unreadable(error))?;
            let Some(location) = leads_on(&answer) else {
                return Ok(answer);
            };
            address = answer
                .url
                .join(location)
                .map_err(|_| self.not_connected())?;
        }
        let address = &self.address;
        let why = format!("{address} redirects more than {REDIRECTS} times.");
        Err(NotRead::NoAnswer(why))
    }

    fn request(&self, address: Url) -> HttpRequest {
        let wait = self.left.clamp(Duration::MILLISECOND, PAGE_WAIT);
        let options = CallOptions {
            timeout_ms: u64::try_from(wait.whole_milliseconds()).unwrap_or(1),
            max_bytes: PAGE_BYTES,
            redirects: Redirects::Return,
            web_ports_only: true,
            ..CallOptions::default()
        };
        HttpRequest::get(address)
            .header("accept", "text/html")
            .options(options)
    }

    /// The host of the project and the names below it, at the ports of the web.
    fn require_own(&self, address: &Url) -> Result<(), NotRead> {
        let is_web = matches!(address.scheme(), "http" | "https");
        let has_name = !address.username().is_empty() || address.password().is_some();
        let none_there = |why: &str| NotRead::NoneThere(why.to_owned());
        if !is_web || has_name {
            return Err(none_there(WITH_NAME));
        }
        if address.as_str().len() > LONGEST_ADDRESS {
            return Err(none_there(TOO_LONG));
        }
        let host = address.host_str().unwrap_or_default();
        let before = host.strip_suffix(self.host);
        let is_own = before.is_some_and(|before| before.is_empty() || before.ends_with('.'));
        let is_web_port = matches!(address.port(), None | Some(80 | 443));
        if is_own && is_web_port {
            Ok(())
        } else {
            Err(none_there(OTHER_SITE))
        }
    }

    fn not_connected(&self) -> NotRead {
        let address = &self.address;
        NotRead::NoAnswer(format!(
            "Pinler could not connect to {address}. Check that the site is online."
        ))
    }

    /// The errors of the network mean nothing to the owner of a site.
    fn unreadable(&self, error: OutboundError) -> NotRead {
        let address = &self.address;
        let no_address = || format!("{address} has no address in DNS yet.");
        match error.reason {
            Reason::HostNotGranted => NotRead::NotGranted(error),
            Reason::NameNotFound => NotRead::NoneThere(no_address()),
            Reason::NameNotResolved => NotRead::NoAnswer(no_address()),
            Reason::TimedOut => NotRead::NoAnswer(format!(
                "{address} did not answer in time. Try again in a few minutes."
            )),
            Reason::AddressNotPublic => NotRead::NoAnswer(NOT_PUBLIC.to_owned()),
            Reason::TooLarge => NotRead::NoAnswer(TOO_LARGE.to_owned()),
            _ => self.not_connected(),
        }
    }
}

/// Where an answer leads, when it is none of its own.
fn leads_on(answer: &HttpAnswer) -> Option<&str> {
    let is_redirect = (300..400).contains(&answer.status);
    answer.header("location").filter(|_| is_redirect)
}

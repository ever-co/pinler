// SPDX-License-Identifier: Apache-2.0
//! Where a request comes from.

use std::net::{IpAddr, Ipv6Addr};

use axum::http::{HeaderMap, HeaderName};

/// The address of whoever sent a request, left on it by the server before anything else looks at it.
///
/// Behind a proxy it comes from the header the operator names, and from no other header, because a caller can write
/// any of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClientAddress(pub IpAddr);

impl ClientAddress {
    /// The address in the header the operator named, or else the other end of the connection.
    #[must_use]
    pub fn of(headers: &HeaderMap, named: Option<&HeaderName>, connection: IpAddr) -> Self {
        let claimed = named.and_then(|name| last_entry(headers, name));
        Self(claimed.unwrap_or(connection).to_canonical())
    }

    /// The network it belongs to, for limits. Whoever has an address of version 6 usually holds a whole /64.
    #[must_use]
    pub fn network(self) -> String {
        match self.0 {
            IpAddr::V4(address) => address.to_string(),
            IpAddr::V6(address) => {
                let kept = address.segments();
                let network = Ipv6Addr::new(kept[0], kept[1], kept[2], kept[3], 0, 0, 0, 0);
                format!("{network}/64")
            }
        }
    }
}

/// A proxy appends the address it saw to a list, so only the last entry is its own. The ones before it are whatever
/// the caller sent.
fn last_entry(headers: &HeaderMap, name: &HeaderName) -> Option<IpAddr> {
    let newest = headers.get_all(name).iter().next_back()?;
    let list = newest.to_str().ok()?;
    let entry = list.rsplit(',').next()?;
    entry.trim().parse().ok()
}

#[cfg(test)]
mod tests {
    use axum::http::HeaderValue;

    use super::*;

    const NAMED: HeaderName = HeaderName::from_static("x-forwarded-for");

    fn address(text: &str) -> IpAddr {
        text.parse().expect("an address")
    }

    fn headers(values: &[&'static str]) -> HeaderMap {
        let values = values.iter().map(|value| HeaderValue::from_static(value));
        values.map(|value| (NAMED, value)).collect()
    }

    #[test]
    fn only_the_named_header_counts_and_only_its_last_entry() {
        let connection = address("10.0.0.1");
        let sent = headers(&["203.0.113.9", "203.0.113.5, 198.51.100.7"]);
        let found =
            |named: Option<HeaderName>| ClientAddress::of(&sent, named.as_ref(), connection).0;
        assert_eq!(found(None), connection);
        assert_eq!(found(Some(NAMED)), address("198.51.100.7"));
        let other = HeaderName::from_static("x-real-ip");
        assert_eq!(found(Some(other)), connection);
    }

    #[test]
    fn a_header_without_an_address_changes_nothing() {
        let connection = address("10.0.0.1");
        let sent = headers(&["203.0.113.9, unknown"]);
        assert_eq!(
            ClientAddress::of(&sent, Some(&NAMED), connection).0,
            connection
        );
    }

    #[test]
    fn a_network_of_version_6_is_64_bits_long() {
        let network = |text| ClientAddress(address(text)).network();
        assert_eq!(network("198.51.100.7"), "198.51.100.7");
        assert_eq!(network("2001:db8:1:2:3:4:5:6"), "2001:db8:1:2::/64");
        let mapped = ClientAddress::of(&HeaderMap::new(), None, address("::ffff:198.51.100.7"));
        assert_eq!(mapped.network(), "198.51.100.7");
    }
}

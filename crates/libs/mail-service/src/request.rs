// SPDX-License-Identifier: Apache-2.0
//! The parts of a call that every service wants in the same form.

use ever_pinler_core::contract::Answer;
use ever_pinler_mail_sender_api::failure::{codes, failed};
use ever_pinler_mail_sender_api::{Outgoing, Stream};
use serde_json::{Map, Value, json};
use url::Url;

/// The address of a call. Each name of the path is one part of it, whatever signs it has, so an id or a domain never leads
/// to another place at the service.
pub fn address(service: &str, server: &str, path: &[&str], query: &[(&str, &str)]) -> Answer<Url> {
    let broken = |_| failed(codes::MESSAGE_REFUSED, format!("{service}: no address"));
    let mut url = Url::parse(&format!("https://{server}/")).map_err(broken)?;
    if let Ok(mut parts) = url.path_segments_mut() {
        parts.pop_if_empty().extend(path);
    }
    if !query.is_empty() {
        url.query_pairs_mut().extend_pairs(query);
    }
    Ok(url)
}

/// The headers of a mail by their names, for a service that takes them so. Two with one name would be one of them there,
/// so such a mail is refused here.
pub fn headers(service: &str, mail: &Outgoing) -> Answer<Map<String, Value>> {
    let mut headers = Map::new();
    for header in &mail.headers {
        let is_it = |name: &String| name.eq_ignore_ascii_case(&header.name);
        if headers.keys().any(is_it) {
            let log = format!("{service}: a header twice");
            return Err(failed(codes::MESSAGE_REFUSED, log));
        }
        headers.insert(header.name.clone(), json!(header.value));
    }
    Ok(headers)
}

/// The name of a stream, for a service with one way for everything. There it is only for the person who reads it.
#[must_use]
pub const fn stream_word(stream: Stream) -> &'static str {
    match stream {
        Stream::Service => "service",
        Stream::Bulk => "bulk",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_in_an_address_is_one_part_of_it() {
        let server = "api.example.com";
        let parts = ["messages", "../domains?x=1"];
        let url = address("Acme", server, &parts, &[("a b", "c&d")]).expect("an address");
        assert_eq!(
            url.as_str(),
            "https://api.example.com/messages/..%2Fdomains%3Fx=1?a+b=c%26d"
        );
        let plain = address("Acme", server, &["email"], &[]).expect("an address");
        assert_eq!(plain.as_str(), "https://api.example.com/email");
    }
}

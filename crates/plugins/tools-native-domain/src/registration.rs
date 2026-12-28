// SPDX-License-Identifier: Apache-2.0
//! The registration of a domain over the registration data access protocol: the public list says which server answers
//! for an ending, and that server tells the registrar, the dates, the states and the name servers.

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::Duration;

use ever_pinler_core::contract::CallError;
use ever_pinler_plugin_api::outbound::{CallOptions, HttpAnswer, HttpRequest, Outbound, Redirects};
use ever_pinler_tool_runner_api::{
    BROKEN_ANSWER, BUSY, INPUT_REFUSED, PROVIDER_FAILED, TOO_MANY_REQUESTS,
};
use serde_json::{Map, Value};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use url::Url;

/// Where the list of registries stands below the origin of the service.
const LIST_PATH: &str = "rdap/dns.json";
/// How long the list is kept before it is read again.
const KEEP_LIST: time::Duration = time::Duration::DAY;
const LONGEST_CALL: Duration = Duration::from_secs(10);
const LARGEST_LIST: u64 = 4 * 1024 * 1024;
const LARGEST_ANSWER: u64 = 1024 * 1024;
const MOST_REDIRECTS: u8 = 3;
/// The events of a registration and the field each one fills.
const EVENTS: [(&str, &str); 3] = [
    ("registration", "createdAt"),
    ("last changed", "updatedAt"),
    ("expiration", "expiresAt"),
];

/// Which server answers for which ending, as the public list says, kept for a day.
#[derive(Debug, Default)]
pub struct Registries(Mutex<Option<Kept>>);

#[derive(Debug, Clone)]
struct Kept {
    read_at: OffsetDateTime,
    servers: BTreeMap<String, Url>,
}

impl Registries {
    /// The kept list, while it is fresh.
    fn fresh(&self, now: OffsetDateTime) -> Option<BTreeMap<String, Url>> {
        let kept = self.0.lock().ok()?;
        let kept = kept.as_ref()?;
        (now - kept.read_at < KEEP_LIST).then(|| kept.servers.clone())
    }

    fn keep(&self, servers: BTreeMap<String, Url>, now: OffsetDateTime) {
        if let Ok(mut kept) = self.0.lock() {
            *kept = Some(Kept {
                read_at: now,
                servers,
            });
        }
    }
}

/// What one look-up found, and how many calls it made.
pub(crate) struct Looked {
    pub(crate) found: Option<Value>,
    pub(crate) calls: u32,
}

/// The registration of a domain. Nothing when the registry holds no such name.
pub(crate) async fn look_up(
    outbound: &dyn Outbound,
    registries: &Registries,
    origin: &str,
    domain: &str,
    now: OffsetDateTime,
) -> Result<Looked, CallError> {
    let mut calls = 0;
    let kept = registries.fresh(now);
    let servers = if let Some(kept) = kept {
        kept
    } else {
        calls += 1;
        let read = read_list(outbound, origin).await?;
        registries.keep(read.clone(), now);
        read
    };
    let Some(server) = server_for(&servers, domain) else {
        let ending = domain.rsplit('.').next().unwrap_or(domain);
        let log = format!("no registry answers for .{ending}");
        let person = format!("No registry gives the registration of names ending in .{ending}.");
        return Err(CallError::permanent(INPUT_REFUSED, log).person(person));
    };
    let address = server.join(&format!("domain/{domain}"));
    let address =
        address.map_err(|error| CallError::permanent(BROKEN_ANSWER, error.to_string()))?;
    calls += 1;
    let answer = get(outbound, address, LARGEST_ANSWER).await?;
    if answer.status == 404 {
        return Ok(Looked { found: None, calls });
    }
    let data = read_json(&answer)?;
    Ok(Looked {
        found: Some(registration_of(domain, &data)),
        calls,
    })
}

async fn read_list(
    outbound: &dyn Outbound,
    origin: &str,
) -> Result<BTreeMap<String, Url>, CallError> {
    let base = Url::parse(origin).and_then(|origin| origin.join(LIST_PATH));
    let address = base.map_err(|error| CallError::permanent(BROKEN_ANSWER, error.to_string()))?;
    let answer = get(outbound, address, LARGEST_LIST).await?;
    let list = read_json(&answer)?;
    let services = list.get("services").and_then(Value::as_array);
    let services = services.ok_or_else(|| broken("the list of registries holds no services"))?;
    let mut servers = BTreeMap::new();
    for service in services {
        let endings = service.get(0).and_then(Value::as_array);
        let addresses = service.get(1).and_then(Value::as_array);
        let (Some(endings), Some(addresses)) = (endings, addresses) else {
            continue;
        };
        let Some(server) = secure_address(addresses) else {
            continue;
        };
        for ending in endings.iter().filter_map(Value::as_str) {
            servers.insert(ending.to_ascii_lowercase(), server.clone());
        }
    }
    Ok(servers)
}

/// The first `https` address of a service, ending in a slash so a path joins below it.
fn secure_address(addresses: &[Value]) -> Option<Url> {
    let address = addresses
        .iter()
        .filter_map(Value::as_str)
        .find(|address| address.starts_with("https://"))?;
    let address = if address.ends_with('/') {
        address.to_owned()
    } else {
        format!("{address}/")
    };
    Url::parse(&address).ok()
}

/// The server of the longest ending of the domain that the list holds.
fn server_for<'a>(servers: &'a BTreeMap<String, Url>, domain: &str) -> Option<&'a Url> {
    let mut ending = domain;
    while let Some((_, shorter)) = ending.split_once('.') {
        if let Some(server) = servers.get(shorter) {
            return Some(server);
        }
        ending = shorter;
    }
    None
}

async fn get(outbound: &dyn Outbound, address: Url, largest: u64) -> Result<HttpAnswer, CallError> {
    let options = CallOptions {
        timeout_ms: u64::try_from(LONGEST_CALL.as_millis()).unwrap_or(u64::MAX),
        max_bytes: largest,
        redirects: Redirects::Follow(MOST_REDIRECTS),
        web_ports_only: true,
        ..CallOptions::default()
    };
    let request = HttpRequest::get(address)
        .header("accept", "application/rdap+json, application/json")
        .options(options);
    let answer = outbound.send(request).await?;
    let host = answer.url.host_str().unwrap_or_default().to_owned();
    let wait = answer
        .header("retry-after")
        .and_then(|after| after.trim().parse().ok());
    let status = answer.status;
    let failed = |code: &'static str| {
        let mut error = CallError::permanent(code, format!("{host} answered {status}"));
        error.wait_seconds = wait;
        error
    };
    match status {
        200..=299 | 404 => Ok(answer),
        429 => Err(failed(TOO_MANY_REQUESTS)),
        500..=599 => Err(failed(BUSY)),
        _ => Err(failed(PROVIDER_FAILED)),
    }
}

fn read_json(answer: &HttpAnswer) -> Result<Value, CallError> {
    let host = answer.url.host_str().unwrap_or_default();
    serde_json::from_slice(&answer.body.0)
        .map_err(|error| broken(&format!("{host} sent no JSON: {error}")))
}

fn broken(log: &str) -> CallError {
    CallError::permanent(BROKEN_ANSWER, log.to_owned())
}

/// The registrar, the dates, the states and the name servers. Every other entity, a person among them, is left out.
fn registration_of(domain: &str, data: &Value) -> Value {
    let mut found = Map::new();
    let name = data.get("ldhName").and_then(Value::as_str);
    let name = name.map_or_else(|| domain.to_owned(), str::to_ascii_lowercase);
    found.insert("domain".to_owned(), Value::String(name));
    if let Some(registrar) = registrar_of(data) {
        found.insert("registrar".to_owned(), Value::String(registrar));
    }
    let events = data
        .get("events")
        .and_then(Value::as_array)
        .map_or_default(Clone::clone);
    for (action, field) in EVENTS {
        let happened = events
            .iter()
            .find(|event| event.get("eventAction").and_then(Value::as_str) == Some(action));
        let moment = happened
            .and_then(|event| event.get("eventDate"))
            .and_then(Value::as_str);
        let moment = moment.filter(|text| OffsetDateTime::parse(text, &Rfc3339).is_ok());
        if let Some(moment) = moment {
            found.insert(field.to_owned(), Value::String(moment.to_owned()));
        }
    }
    let status = texts(data.get("status"), |one| one.as_str().map(str::to_owned));
    found.insert("status".to_owned(), status);
    let servers = texts(data.get("nameservers"), |one| {
        let name = one.get("ldhName").and_then(Value::as_str)?;
        Some(name.trim_end_matches('.').to_ascii_lowercase())
    });
    found.insert("nameServers".to_owned(), servers);
    Value::Object(found)
}

fn texts(list: Option<&Value>, text_of: impl Fn(&Value) -> Option<String>) -> Value {
    let list = list.and_then(Value::as_array).map_or_default(Clone::clone);
    Value::Array(list.iter().filter_map(text_of).map(Value::String).collect())
}

/// The name on the card of the entity whose role is `registrar`.
fn registrar_of(data: &Value) -> Option<String> {
    let entities = data.get("entities")?.as_array()?;
    let registrar = entities.iter().find(|entity| {
        let roles = entity.get("roles").and_then(Value::as_array);
        roles.is_some_and(|roles| roles.iter().any(|role| role.as_str() == Some("registrar")))
    })?;
    let card = registrar.get("vcardArray")?.get(1)?.as_array()?;
    let full_name = card
        .iter()
        .find(|entry| entry.get(0).and_then(Value::as_str) == Some("fn"))?;
    let name = full_name.get(3)?.as_str()?.trim();
    (!name.is_empty()).then(|| name.to_owned())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn the_longest_ending_the_list_holds_names_the_server() {
        let mut servers = BTreeMap::new();
        let at = |address: &str| Url::parse(address).unwrap();
        servers.insert("test".to_owned(), at("https://rdap.one.test/"));
        servers.insert("co.test".to_owned(), at("https://rdap.two.test/"));
        let host = |domain: &str| {
            server_for(&servers, domain)
                .and_then(Url::host_str)
                .map(str::to_owned)
        };
        assert_eq!(host("shop.co.test").as_deref(), Some("rdap.two.test"));
        assert_eq!(host("example.test").as_deref(), Some("rdap.one.test"));
        assert_eq!(host("example.com"), None);
    }

    #[test]
    fn only_the_registrar_is_read_of_the_entities() {
        let data = json!({
            "ldhName": "EXAMPLE.TEST",
            "entities": [
                { "roles": ["registrant"], "vcardArray": ["vcard", [["fn", {}, "text", "Jane Roe"]]] },
                { "roles": ["registrar"], "vcardArray": ["vcard", [["version", {}, "text", "4.0"], ["fn", {}, "text", "Example Registrar"]]] }
            ],
            "events": [{ "eventAction": "registration", "eventDate": "not a date" }],
            "nameservers": [{ "ldhName": "NS1.EXAMPLE.TEST." }]
        });
        let found = registration_of("example.test", &data);
        let expected = json!({
            "domain": "example.test",
            "registrar": "Example Registrar",
            "status": [],
            "nameServers": ["ns1.example.test"]
        });
        assert_eq!(found, expected);
    }
}

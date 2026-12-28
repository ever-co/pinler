// SPDX-License-Identifier: Apache-2.0
//! The old clients, replayed from `tests/golden/content-cms`: the same calls get the same answers from the site, so the
//! plugin sends the same requests in the same order and says the same.
//!
//! A case with a member `now` is one where the plugin does something else on purpose. `why` says the reason, and the
//! members beside it stand in for the old ones: `output`, or `error` with `retry`; `asks` is how many of the old requests
//! are still sent, and `exchanges` are those that follow them.
//!
//! The answers tell more of a post today than its id and its address. So the recording says in its own `now` which
//! members are read in place of the old ones, and only the two old ones are compared here. A case with `before` has one
//! request more in front: the post is read before it is written. With `again` the same request comes once more, right
//! before the last one: after the cover, which takes its time. `known` is what the caller knows of the post.

use std::collections::BTreeMap;
use std::sync::Arc;

use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use ever_pinler_core::contract::{Answer, Nothing};
use ever_pinler_core::secret::Secret;
use ever_pinler_plugin_api::host::Credentials;
use ever_pinler_plugin_api::outbound::HttpRequest;
use ever_pinler_plugin_api::plugin::Plugin;
use ever_pinler_plugin_api::testing::recorded::Recorded;
use ever_pinler_publish_target_api::failure::is_worth_another_try;
use ever_pinler_publish_target_api::{
    Change, Known, NewPost, PublishTarget, SITE_FIELD, SavedPost, Slug, TakeBack, TakenBack,
    Updated,
};
use ever_pinler_test_utils::{TEST_NOW, call_in, two_workspaces};
use serde::Deserialize as _;
use serde::de::DeserializeOwned;
use serde_json::value::Index;
use serde_json::{Value, json};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use url::Url;

use super::{host, target};

/// Runs every case of a recording and gives back how many there were.
pub async fn replay(plugin: &dyn Plugin, recording: &str) -> usize {
    let recording: Value = serde_json::from_str(recording).expect("a recording");
    let moment = OffsetDateTime::parse(text(&recording["moment"]), &Rfc3339);
    assert_eq!(
        moment.expect("a moment"),
        TEST_NOW,
        "the clock of the tests"
    );
    let cases = recording["cases"].as_array().expect("cases");
    assert_ne!(text(&recording["now"]["why"]), "", "a reason");
    for case in cases {
        run(plugin, &recording, case).await;
    }
    cases.len()
}

fn text(value: &Value) -> &str {
    value.as_str().expect("a text")
}

async fn run(plugin: &dyn Plugin, recording: &Value, case: &Value) {
    let name = text(&case["name"]);
    let site = Url::parse(text(&case["site"])).expect("the site");
    let (wanted, exchanges) = wanted(case);
    let is_private = case["isPrivate"] == true;
    let answers = if is_private {
        let anywhere = json!({ "url": "/*" });
        let refused = json!({ "reason": "address_not_public" });
        vec![json!({ "name": "private", "request": anywhere, "answer": refused })]
    } else {
        exchanges.iter().copied().enumerate().map(served).collect()
    };
    let recorded = Recorded::from_files(&[&json!({ "exchanges": answers }).to_string()]);
    let recorded = Arc::new(recorded);
    let fields = recording["signIn"].as_object().expect("the sign-in").iter();
    let fields = fields.map(|(field, value)| (field.clone(), Secret::new(text(value))));
    let mut account: BTreeMap<String, Secret> = fields.collect();
    account.insert(SITE_FIELD.to_owned(), Secret::new(text(&case["site"])));
    // The recorded site stands on this computer, on plain HTTP.
    let host = host(
        plugin,
        Some(Credentials::new(account)),
        true,
        Arc::clone(&recorded) as _,
    );
    let target = target(plugin, host);
    let known = Known::deserialize(&recording["known"]).expect("what is known");
    let said = said(&*target, known, text(&case["call"]), &case["input"]).await;
    match said {
        Ok(output) => assert_eq!(output, wanted["output"], "{name}"),
        Err(error) => {
            assert_eq!(error.person.as_deref(), wanted["error"].as_str(), "{name}");
            let retry = is_worth_another_try(&error);
            assert_eq!(retry, wanted["retry"] == true, "{name}: {error:?}");
        }
    }
    if is_private {
        return;
    }
    let asked = recorded.asked();
    assert_eq!(asked.len(), exchanges.len(), "{name}: the requests");
    for (sent, exchange) in asked.iter().zip(exchanges) {
        let mut wanted = exchange["request"].clone();
        wanted["url"] = reading_more(text(&wanted["url"]), &recording["now"]["reads"]).into();
        assert_eq!(written(sent), wanted, "{name}");
        assert_eq!(sent.url.host_str(), site.host_str(), "{name}");
    }
}

/// The address of an old request with the members that are read today.
fn reading_more(url: &str, reads: &Value) -> String {
    let Some((path, query)) = url.split_once('?') else {
        return url.to_owned();
    };
    let parts = query.split('&');
    let today = parts.map(|part| reads.get(part).map_or(part, text));
    format!("{path}?{}", today.collect::<Vec<_>>().join("&"))
}

/// What a case ends with, and the exchanges it takes: those of the old client, or what its `now` says.
fn wanted(case: &Value) -> (&Value, Vec<&Value>) {
    let exchanges = case["exchanges"].as_array().expect("exchanges");
    let mut exchanges: Vec<&Value> = case.get("before").into_iter().chain(exchanges).collect();
    if case["again"] == true {
        exchanges.insert(exchanges.len() - 1, &case["before"]);
    }
    let Some(now) = case.get("now") else {
        return (case, exchanges);
    };
    assert_ne!(text(&now["why"]), "", "a reason");
    let asks = now["asks"].as_u64().map(usize::try_from);
    if let Some(asks) = asks {
        exchanges.truncate(asks.expect("a count"));
    }
    if let Some(more) = now["exchanges"].as_array() {
        exchanges.extend(more);
    }
    (now, exchanges)
}

/// An exchange for the client of the tests. It fits any request to its path, so a difference is shown and not refused.
fn served((at, exchange): (usize, &Value)) -> Value {
    let url = Url::parse(text(&exchange["request"]["url"])).expect("an address");
    let answer = &exchange["answer"];
    let served = if answer.get("failure").is_some() {
        json!({ "reason": answer["failure"] })
    } else {
        let mut served = answer.clone();
        let members = served.as_object_mut().expect("an answer");
        if let Some(count) = members.remove("repeat") {
            let count = count.as_u64().and_then(|count| usize::try_from(count).ok());
            members.insert(
                "text".to_owned(),
                "a".repeat(count.expect("a count")).into(),
            );
        }
        // A text comes without a type, unless the recording names one.
        let headers = members.entry("headers").or_insert_with(|| json!({}));
        let headers = headers.as_object_mut().expect("headers");
        headers.entry("content-type").or_insert_with(|| "".into());
        served
    };
    json!({
        "name": format!("request {at}"),
        "request": { "method": exchange["request"]["method"], "url": url.path() },
        "answer": served,
        "times": 1,
    })
}

/// A request in the form of the recording, with the sign-in taken apart.
fn written(sent: &HttpRequest) -> Value {
    let mut headers: BTreeMap<&str, &str> = BTreeMap::new();
    for (name, value) in &sent.headers {
        let twice = headers.insert(name, value);
        assert!(twice.is_none(), "{name} is sent twice");
    }
    let sign_in = headers.remove("authorization").map(taken_apart);
    let is_json = headers.get("content-type") == Some(&"application/json");
    let mut request = json!({ "method": sent.method, "url": sent.url, "headers": headers });
    if let Some(sign_in) = sign_in {
        request["signIn"] = sign_in;
    }
    let body = &sent.body.0;
    if !body.is_empty() && is_json {
        request["body"] = String::from_utf8(body.clone()).expect("a text").into();
    } else if !body.is_empty() {
        request["base64"] = STANDARD.encode(body).into();
    }
    request
}

fn taken_apart(authorization: &str) -> Value {
    let plain = |bytes: Vec<u8>| String::from_utf8(bytes).expect("a text");
    let (scheme, packed) = authorization.split_once(' ').expect("a scheme");
    if scheme == "Basic" {
        let bytes = STANDARD.decode(packed).expect("base64");
        return json!({ "scheme": scheme, "text": plain(bytes) });
    }
    let parts: Vec<&str> = packed.split('.').collect();
    let read = |part: &str| plain(URL_SAFE_NO_PAD.decode(part).expect("base64"));
    json!({ "scheme": scheme, "head": read(parts[0]), "claims": read(parts[1]), "signature": parts[2] })
}

fn given<T: DeserializeOwned>(input: &Value, at: impl Index) -> T {
    serde_json::from_value(input[at].clone()).expect("an input of the contract")
}

/// A post as the old clients gave it back.
fn short(post: Option<SavedPost>) -> Value {
    post.map_or(
        Value::Null,
        |post| json!({ "id": post.id, "url": post.url }),
    )
}

/// Makes the call of a case and gives back what the old client gave.
async fn said(
    target: &dyn PublishTarget,
    known: Known,
    call: &str,
    input: &Value,
) -> Answer<Value> {
    let [acme, _] = two_workspaces();
    let context = call_in(&acme);
    let old = match call {
        "check" => {
            let account = target.check(&context, Nothing {}).await?;
            serde_json::to_value(account).expect("JSON")
        }
        "findBySlug" => {
            let slug = given(input, 0);
            short(target.find_by_slug(&context, Slug { slug }).await?)
        }
        "create" => {
            let new = NewPost {
                post: given(input, 0),
                status: given(&input[0], "status"),
            };
            short(Some(target.create(&context, new).await?))
        }
        "update" => {
            let change = Change {
                id: given(input, 0),
                known,
                post: given(input, 1),
                status: Some(given(&input[1], "status")),
            };
            let updated = target.update(&context, change).await?;
            let Updated::Saved(saved) = updated else {
                assert_eq!(updated, Updated::Gone);
                return Ok(Value::Null);
            };
            short(Some(saved))
        }
        other => {
            assert_eq!(other, "draft");
            let id = given(input, 0);
            let taken = target.draft(&context, TakeBack { id, known }).await?;
            match taken {
                TakenBack::Done(_) => true.into(),
                TakenBack::Gone => false.into(),
                // The old client had no such answer. A recording asks for it in its `now`.
                other => serde_json::to_value(other).expect("JSON")["outcome"].take(),
            }
        }
    };
    Ok(old)
}

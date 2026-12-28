// SPDX-License-Identifier: Apache-2.0
//! Whether a domain is fit to send mail, from its text records. What a record says is read by the library
//! `domain-mail`; here the records are asked for. Nothing is sent to a mail server.

use ever_pinler_core::contract::CallError;
use ever_pinler_domain_mail::{Answer, Finding, dkim, dkim_place, dmarc, is_selector, spf};
use ever_pinler_plugin_api::outbound::{Outbound, Reason};
use ever_pinler_tool_runner_api::INPUT_REFUSED;
use serde_json::{Map, Value};

/// What the check found, and how many lookups it made.
pub(crate) struct Checked {
    pub(crate) found: Option<Value>,
    pub(crate) calls: u32,
}

/// The records and what to fix. Nothing when the domain does not exist.
pub(crate) async fn check(
    outbound: &dyn Outbound,
    domain: &str,
    selector: Option<&str>,
) -> Result<Checked, CallError> {
    let selector = selector.map(selector_of).transpose()?;
    let own = records(outbound, domain).await?;
    if own == Answer::NoName {
        return Ok(Checked {
            found: None,
            calls: 1,
        });
    }
    let policy = records(outbound, &format!("_dmarc.{domain}")).await?;
    let mut findings = vec![
        ("spf", spf(&own, None)),
        ("dmarc", dmarc(domain, &[policy]).finding),
    ];
    let mut calls = 2;
    if let Some(selector) = selector {
        calls += 1;
        let place = dkim_place(&selector, domain);
        let keys = records(outbound, &place).await?;
        findings.push(("dkim", dkim(&place, &keys, None)));
    }
    Ok(Checked {
        found: Some(answer(domain, findings)),
        calls,
    })
}

fn answer(domain: &str, findings: Vec<(&str, Finding)>) -> Value {
    let mut found = Map::new();
    let mut problems = Vec::new();
    found.insert("domain".to_owned(), Value::String(domain.to_owned()));
    for (name, finding) in findings {
        if let Some(record) = finding.record {
            found.insert(name.to_owned(), Value::String(record));
        }
        problems.extend(finding.problems.into_iter().map(Value::String));
    }
    found.insert("problems".to_owned(), Value::Array(problems));
    Value::Object(found)
}

async fn records(outbound: &dyn Outbound, name: &str) -> Result<Answer, CallError> {
    match outbound.text_records(name).await {
        Ok(found) => Ok(Answer::Records(found)),
        Err(error) if error.reason == Reason::NameNotFound => Ok(Answer::NoName),
        Err(error) => Err(error.into()),
    }
}

fn selector_of(given: &str) -> Result<String, CallError> {
    let selector = given.trim().to_ascii_lowercase();
    if is_selector(&selector) {
        return Ok(selector);
    }
    let error = CallError::permanent(INPUT_REFUSED, format!("not a DKIM selector: {given:?}"));
    Err(error.person("Give the DKIM selector of the sending service, such as mail or s1."))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_selector_is_read_in_any_case_and_a_wrong_one_is_refused() {
        assert_eq!(selector_of(" S1.Mail ").unwrap(), "s1.mail");
        for wrong in ["", " ", "a b", "a/b", "é"] {
            let refused = selector_of(wrong).unwrap_err();
            assert_eq!(refused.code.as_ref(), INPUT_REFUSED, "{wrong}");
        }
    }

    #[test]
    fn a_record_is_named_only_when_there_is_exactly_one() {
        let twice = ["v=spf1 mx -all", "v=spf1 a -all"].map(str::to_owned);
        let key = "v=DKIM1; p=".to_owned();
        let findings = vec![
            ("spf", spf(&Answer::Records(twice.into()), None)),
            (
                "dkim",
                dkim("s1._domainkey.roe.test", &Answer::Records(vec![key]), None),
            ),
        ];
        let expected = json!({
            "domain": "roe.test",
            "problems": [
                "More than one SPF record: receivers treat that as an error. Join them into one.",
                "The DKIM key at s1._domainkey.roe.test is withdrawn: its p= is empty."
            ]
        });
        assert_eq!(answer("roe.test", findings), expected);
    }
}

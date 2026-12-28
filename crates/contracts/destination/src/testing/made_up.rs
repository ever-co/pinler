// SPDX-License-Identifier: Apache-2.0
//! Made-up tasks for the suite: one change, playbook and product a plugin's test writes its own members over.

use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use super::conformance::Case;
use crate::{PreparedChange, Receipt, ReceiptAsked, Refused, SendAsked, TargetAsked};

/// Reads a value of the contract from its JSON.
#[must_use]
pub fn read<T: DeserializeOwned>(value: Value) -> T {
    serde_json::from_value(value).expect("a value of the contract")
}

fn over(mut empty: Value, members: &Value) -> Value {
    let members = members.as_object().cloned().expect("members");
    empty.as_object_mut().expect("an object").extend(members);
    empty
}

/// A prepared change with these members over an empty one.
#[must_use]
pub fn change(method: &str, members: &Value) -> PreparedChange {
    let empty = json!({
        "destinationId": "directory:example",
        "destinationRevision": 1,
        "method": method,
        "automation": "prepared",
        "checklist": [],
    });
    read(over(empty, members))
}

/// A playbook with these members over a directory with nothing in it.
#[must_use]
pub fn playbook(members: &Value) -> Value {
    let empty = json!({
        "schemaVersion": 1,
        "id": "directory:example",
        "revision": 1,
        "kind": "directory",
        "name": "An example",
        "url": "https://directory.example.com",
        "topics": [],
        "accepts": [],
        "automation": "prepared",
        "policy": { "generatedText": "allowed" },
        "verifiedAt": null,
    });
    over(empty, members)
}

/// A look at the destination of this playbook for a product nobody submitted yet.
#[must_use]
pub fn target(playbook: &Value, product: &str) -> TargetAsked {
    read(json!({
        "playbook": playbook,
        "product": {
            "name": product,
            "summary": "Connects reports to a database.",
            "description": "",
            "repositoryUrl": format!("https://github.com/example-org/{product}"),
        },
        "section": null,
        "approved": false,
        "heard": [],
    }))
}

/// An address a person brought back for this change: the receipt it becomes, or the sentence that refuses it.
#[must_use]
pub fn receipt(
    name: &'static str,
    change: PreparedChange,
    url: &str,
    site: Option<&str>,
    came: Result<Value, &str>,
) -> Case<ReceiptAsked, Result<Receipt, Refused>> {
    let asked = ReceiptAsked {
        change,
        url: url.to_owned(),
        site: site.map(str::to_owned),
    };
    let refused = |sentence: &str| Refused {
        sentence: sentence.to_owned(),
    };
    Case::new(name, asked, came.map(read).map_err(refused))
}

/// A send of this change to the branch, without a file.
#[must_use]
pub fn send(change: PreparedChange, branch: &str) -> SendAsked {
    SendAsked {
        change,
        branch: branch.to_owned(),
        file: None,
        login: "bench-maker".to_owned(),
        requested_at: "2026-01-02T03:04:05Z".to_owned(),
        heard: Vec::new(),
    }
}

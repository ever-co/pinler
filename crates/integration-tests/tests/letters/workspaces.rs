// SPDX-License-Identifier: Apache-2.0
//! Two people in one workspace of a running server: the one who joined chooses it in their browser, works in it, and is
//! out of it the moment the owner removes them.

use axum::http::{Method, StatusCode};
use ever_pinler_api::compose;
use serde_json::{Value, json};

use crate::mail_box::MailBox;
use crate::server::{Browser, Server};
use crate::{AUTH_SECRET, SENDER, joins, message};

const CHOICE: &str = "/api/workspace";

const INVITATIONS: &str = "/api/v1/workspace/invitations";

/// The names of the projects this browser sees.
async fn projects(browser: &Browser<'_>) -> Vec<String> {
    let (status, listed) = browser.get("/api/v1/projects").await;
    assert_eq!(status, StatusCode::OK, "{listed}");
    let listed = listed.as_array().expect("a list").iter();
    let names = listed.map(|one| one["name"].as_str().expect("a name").to_owned());
    names.collect()
}

#[tokio::test]
async fn whoever_joined_works_in_the_workspace_they_choose_until_they_are_removed() {
    let mails = MailBox::open().await;
    let address = mails.address();
    let mail_server = ("PINLER_AUTH_SMTP_URL", address.as_str());
    let server = Server::start(&compose(), &[AUTH_SECRET, mail_server, SENDER]).await;
    let (mut ana, mut ben, mut eve) = (server.browser(), server.browser(), server.browser());
    joins(&mut ana, &mails, 1, "ana").await;
    joins(&mut ben, &mails, 2, "ben").await;
    joins(&mut eve, &mails, 3, "eve").await;
    let product = json!({ "name": "Slotwise", "domain": "example.com" });
    let (status, made) = ana.post("/api/v1/projects", &product).await;
    assert_eq!(status, StatusCode::CREATED, "{made}");
    let role = json!({ "role": "viewer" });
    let (_, invited) = ana.post("/api/v1/workspace/invitations", &role).await;
    let link = json!({ "token": invited["token"] });
    let (status, joined) = ben.post("/api/v1/invitations/accept", &link).await;
    assert_eq!(status, StatusCode::OK, "{joined}");

    let (_, listed) = ben.get(CHOICE).await;
    let (own, of_ana) = (&listed["workspaces"][0], &listed["workspaces"][1]);
    assert_eq!(listed["current"], own["tenant"], "{listed}");
    assert_eq!(
        (&of_ana["role"], &of_ana["ownerName"]),
        (&json!("viewer"), &json!("ana"))
    );
    assert_eq!(projects(&ben).await, [] as [&str; 0], "their own is empty");
    let choice = json!({ "tenant": of_ana["tenant"] });
    ben.chooses(CHOICE, &choice)
        .await
        .expect("a member chooses");
    assert_eq!(projects(&ben).await, ["Slotwise"]);
    let (status, refused) = ben.post("/api/v1/projects", &product).await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "a viewer only reads: {refused}"
    );

    let refused = eve.chooses(CHOICE, &choice).await.expect_err("a stranger");
    assert_eq!(message(&refused), "You are not a member of this workspace.");
    assert_eq!(projects(&eve).await, [] as [&str; 0]);

    let member = listed["userId"].as_str().expect("an id");
    let path = format!("/api/v1/workspace/members/{member}");
    let (status, _) = ana.ask(Method::DELETE, &path, &Value::Null).await;
    assert_eq!(status, StatusCode::OK);
    let (status, refused) = ben.get("/api/v1/projects").await;
    assert_eq!(status, StatusCode::FORBIDDEN, "out at once: {refused}");
    let (_, listed) = ben.get(CHOICE).await;
    assert_eq!(listed["cleared"], true, "{listed}");
    assert_eq!(listed["workspaces"].as_array().map(Vec::len), Some(1));
    server.stop().await;
}

/// Makes somebody an owner beside the owner in this browser.
async fn share(owner: &Browser<'_>, other: &Browser<'_>) {
    let (status, invited) = owner.post(INVITATIONS, &json!({ "role": "owner" })).await;
    assert_eq!(status, StatusCode::CREATED, "{invited}");
    let link = json!({ "token": invited["token"] });
    let (status, joined) = other.post("/api/v1/invitations/accept", &link).await;
    assert_eq!(status, StatusCode::OK, "{joined}");
}

/// Ben owns two workspaces with their founders. One page of his is open in that of Ana when another tab chooses that of
/// Eve. The cookie of the choice is one for all tabs, so without the check the first page would act on Eve's.
#[tokio::test]
async fn a_page_that_is_still_open_changes_nothing_in_the_workspace_of_another_tab() {
    let mails = MailBox::open().await;
    let address = mails.address();
    let mail_server = ("PINLER_AUTH_SMTP_URL", address.as_str());
    let server = Server::start(&compose(), &[AUTH_SECRET, mail_server, SENDER]).await;
    let (mut ana, mut ben, mut eve) = (server.browser(), server.browser(), server.browser());
    joins(&mut ana, &mails, 1, "ana").await;
    joins(&mut ben, &mails, 2, "ben").await;
    joins(&mut eve, &mails, 3, "eve").await;
    share(&ana, &ben).await;
    share(&eve, &ben).await;
    let (_, listed) = ben.get(CHOICE).await;
    let person = listed["userId"].as_str().expect("an id").to_owned();
    let chosen = |name: &str| {
        let workspaces = listed["workspaces"].as_array().expect("a list");
        let mut found = workspaces.iter().filter(|one| one["ownerName"] == name);
        json!({ "tenant": found.next().expect("a workspace")["tenant"] })
    };
    let (of_ana, of_eve) = (chosen("ana"), chosen("eve"));

    ben.chooses(CHOICE, &of_ana)
        .await
        .expect("a member chooses");
    ben.loads_the_app().await;
    let (status, providers) = ben.get("/api/v1/providers").await;
    assert_eq!(status, StatusCode::OK, "{providers}");
    let provider = providers[0]["id"].as_str().expect("a provider");
    ben.chooses(CHOICE, &of_eve)
        .await
        .expect("a member chooses");

    let leave = format!("/api/v1/workspace/members/{person}");
    let settings = format!("/api/v1/providers/{provider}/settings");
    let owner_link = json!({ "role": "owner" });
    let key = json!({ "enabled": true });
    let (_, links) = eve.get(INVITATIONS).await;
    for (method, path, body) in [
        (Method::GET, INVITATIONS, &Value::Null),
        (Method::DELETE, leave.as_str(), &Value::Null),
        (Method::POST, INVITATIONS, &owner_link),
        (Method::PATCH, settings.as_str(), &key),
    ] {
        let (status, refused) = ben.ask(method.clone(), path, body).await;
        assert_eq!(status, StatusCode::CONFLICT, "{method} {path}: {refused}");
        assert_eq!(refused["code"], "workspace_changed");
        let sentence = "This browser works in another workspace now. Load the page again.";
        assert_eq!(message(&refused), sentence);
    }
    let people = async |owner: &Browser<'_>| {
        let (_, members) = owner.get("/api/v1/workspace/members").await;
        members.as_array().map_or(0, Vec::len)
    };
    assert_eq!(people(&eve).await, 2, "Ben is still in");
    assert_eq!(eve.get(INVITATIONS).await.1, links, "no link was made");

    ben.loads_the_app().await;
    let (status, left) = ben.ask(Method::DELETE, &leave, &Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{left}");
    let left = (people(&ana).await, people(&eve).await);
    assert_eq!(left, (2, 1), "he left the workspace of Eve and no other");
    server.stop().await;
}

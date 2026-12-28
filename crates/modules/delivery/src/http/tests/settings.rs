// SPDX-License-Identifier: Apache-2.0
//! What a project chose, and the switch for separate clients.

use super::*;

#[tokio::test]
async fn an_owner_leaves_shared_addresses_out() {
    let server = Server::new().await;
    let path = mail_of(server.boats, "/settings");
    let (_, before) = server.ask(&editor(), Method::GET, &path, Value::Null).await;
    let expected = json!({
        "leaveOutSharedAddresses": false,
        "separateClients": false,
        "entriesOfSingleProjects": 0,
        "projects": 2,
    });
    assert_eq!(before, expected);
    let check = json!({ "addresses": ["info@example.com"] });
    for leaves_out in [true, true, false] {
        let body = json!({ "leaveOutSharedAddresses": leaves_out });
        let (status, now) = server.ask(&owner(), Method::PUT, &path, body).await;
        assert_eq!(
            (status, &now["leaveOutSharedAddresses"]),
            (StatusCode::OK, &json!(leaves_out))
        );
        let answer = server
            .post(&of(server.boats, "/check"), check.clone())
            .await;
        let answer = &answer["answers"][0];
        assert_eq!(answer["newsletters"], !leaves_out);
        assert_eq!(answer["letters"], true, "a letter may go there");
        let elsewhere = server
            .post(&of(server.tents, "/check"), check.clone())
            .await;
        assert_eq!(elsewhere["answers"][0]["newsletters"], true);
    }
    assert_eq!(
        server.desk.bench.host.audit().len(),
        2,
        "the same again is no change"
    );
}

#[tokio::test]
async fn an_owner_reads_both_numbers_before_the_projects_are_one_again() {
    let server = Server::new().await;
    let path = mail_of(server.boats, "/separate-clients");
    let body = json!({ "separateClients": true });
    let (status, now) = server.ask(&owner(), Method::PUT, &path, body).await;
    assert_eq!(
        (status, &now["separateClients"]),
        (StatusCode::OK, &json!(true))
    );
    for one in 0..12 {
        let address = format!("person{one}@example.com");
        server
            .noted(server.boats, &address, EntryReason::Complaint)
            .await;
    }
    let settings = mail_of(server.tents, "/settings");
    let (_, now) = server
        .ask(&editor(), Method::GET, &settings, Value::Null)
        .await;
    let numbers = (&now["entriesOfSingleProjects"], &now["projects"]);
    assert_eq!(numbers, (&json!(12), &json!(2)));
    let body = json!({ "separateClients": false });
    let (_, now) = server.ask(&owner(), Method::PUT, &path, body).await;
    assert_eq!(now["entriesOfSingleProjects"], 0);
    let audit = server.desk.bench.host.audit();
    let said = audit
        .iter()
        .map(|entry| entry.details["separateClients"].clone());
    assert_eq!(said.collect::<Vec<_>>(), [json!(true), json!(false)]);
}

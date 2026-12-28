// SPDX-License-Identifier: Apache-2.0
//! What a plugin that works for the whole installation is told, and what it tells the operator.

use std::sync::Arc;

use ever_pinler_core::contract::Nothing;
use ever_pinler_plugin_api::EnvVar;
use ever_pinler_plugin_host::Registry;

use crate::support::*;

#[tokio::test]
async fn a_plugin_is_handed_the_certificates_the_operator_trusts() {
    let listing = TestPlugin {
        manifest: plugin("example.smtp").provides::<dyn Mail>(),
        register: |registrar| {
            registrar.provide::<dyn Mail>(|host| {
                let given = format!("{:?}", host.certificates());
                Ok(Arc::new(Voice(given)))
            });
        },
    };
    let registry = Registry::default().plugin(listing);
    for (trusted, given) in [
        (Vec::new(), "[]"),
        (vec![vec![1, 2], vec![3]], "[[1, 2], [3]]"),
    ] {
        let host = start_trusting(&registry, trusted);
        let mail = host.service::<dyn Mail>().await.expect("mail");
        let said = mail.say(&call(), Nothing {}).await.expect("an answer");
        assert_eq!(said.text, given);
    }
}

#[test]
fn the_operator_hears_from_the_plugin_that_works_and_from_no_other() {
    let smtp = |id| mail(plugin(id).env(EnvVar::optional("PINLER_TEST_ADVICE", "What it says.")));
    let registry = Registry::default()
        .plugin(smtp("example.first"))
        .plugin(smtp("example.second"));
    let chosen = ("PINLER_MAIL_PROVIDER", "example.second");
    let advice = |variables: &[(&str, &str)]| {
        let running = start(&registry, variables).expect("a host");
        running.host.advice()
    };
    let said = ("PINLER_TEST_ADVICE", "a check is off");
    assert_eq!(advice(&[chosen, said]), ["example.second: a check is off"]);
    assert_eq!(advice(&[chosen]), Vec::<String>::new());
}

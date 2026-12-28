// SPDX-License-Identifier: Apache-2.0
//! A client for the tests of a running server, and the settings of one that takes whatever port is free.
#![allow(
    dead_code,
    unreachable_pub,
    reason = "each test file uses a part of it"
)]

use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};

use axum::body::{Body, to_bytes};
use axum::http::{HeaderMap, Request, StatusCode};
use ever_pinler_core::env::Env;
use ever_pinler_server::{Address, Config};
use hyper_util::client::legacy::Client;
use hyper_util::client::legacy::connect::HttpConnector;
use hyper_util::rt::TokioExecutor;

/// An answer, read to its end.
#[derive(Debug)]
pub struct Answer {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub text: String,
}

/// Sends a request over the network.
pub async fn send(at: SocketAddr, mut request: Request<Body>) -> Answer {
    let path = request.uri().path_and_query().expect("a path").clone();
    let address = format!("http://{at}{path}");
    *request.uri_mut() = address.parse().expect("an address");
    let client: Client<HttpConnector, Body> = Client::builder(TokioExecutor::new()).build_http();
    let answer = client.request(request).await.expect("an answer");
    let (parts, body) = answer.into_parts();
    let body = to_bytes(Body::new(body), 1_000_000).await.expect("a body");
    Answer {
        status: parts.status,
        headers: parts.headers,
        text: String::from_utf8(body.to_vec()).expect("a text"),
    }
}

/// Asks for a path.
pub async fn get(at: SocketAddr, path: &str) -> Answer {
    let request = Request::get(path).body(Body::empty());
    send(at, request.expect("a request")).await
}

/// A key of the operator. A server for more than one person does not start before somebody can sign in.
pub const OPERATOR_KEYS: (&str, &str) = (
    "PINLER_API_KEYS",
    r#"{"acme":"made-up-operator-key-of-the-server-tests-0"}"#,
);

/// The settings of these variables, with the system choosing every port.
pub fn config(pairs: &[(&str, &str)]) -> Config {
    let pairs = pairs.iter();
    let values: HashMap<String, String> = pairs
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect();
    let env = Env::from_source(values);
    let mut config = Config::read(&env, None).expect("a configuration");
    let listen = &mut config.listen;
    let private = listen.private.iter_mut();
    for address in [&mut listen.api, &mut listen.web, &mut listen.mcp]
        .into_iter()
        .chain(private)
    {
        address.port = 0;
    }
    config
}

/// An empty folder of this name.
pub fn place(name: &str) -> PathBuf {
    let place = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&place);
    std::fs::create_dir_all(&place).expect("a folder");
    place
}

/// The private address, chosen by the system.
pub fn private() -> Address {
    Address {
        host: "127.0.0.1".to_owned(),
        port: 0,
        setting: "PINLER_PRIVATE_PORT",
    }
}

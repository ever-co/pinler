// SPDX-License-Identifier: Apache-2.0
//! The command `healthcheck`: whether the server beside it answers. A container asks with it, because its image holds no
//! other program that could.

use std::time::Duration;

use axum::body::Body;
use axum::http::header::HOST;
use axum::http::{Request, StatusCode};
use hyper::client::conn::http1::handshake;
use hyper_util::rt::TokioIo;
use tokio::net::TcpStream;
use tokio::time::timeout;

use crate::config::{Address, Config};
use crate::role::Role;

/// The server is on the same computer.
const PATIENCE: Duration = Duration::from_secs(4);

/// Asks every address of this server, all at once. What does not answer as it should is named, one line each.
pub async fn check_health(config: &Config) -> Result<(), String> {
    let listen = &config.listen;
    let public = [
        (Role::Api, &listen.api),
        (Role::Web, &listen.web),
        (Role::Mcp, &listen.mcp),
    ];
    let public = public
        .into_iter()
        .filter(|(role, _)| config.roles.has(*role));
    let mut questions: Vec<(&Address, &str)> =
        public.map(|(_, address)| (address, "/health")).collect();
    // It says more than the others: whether the database answers too.
    questions.extend(listen.private.iter().map(|address| (address, "/ready")));
    let asked = questions.into_iter().map(async |(address, path)| {
        let answer = timeout(PATIENCE, ask(address, path)).await;
        let problem = match answer {
            Ok(Ok(StatusCode::OK)) => return None,
            Ok(Ok(status)) => format!("it answers {status}"),
            Ok(Err(reason)) => reason,
            Err(_) => "it gives no answer".to_owned(),
        };
        Some(format!("{}{path}: {problem}", place_of(address)))
    });
    let answered = futures_util::future::join_all(asked).await;
    let problems: Vec<String> = answered.into_iter().flatten().collect();
    if problems.is_empty() {
        return Ok(());
    }
    Err(problems.join("\n"))
}

/// Where the server is reached from its own computer: an address that stands for all of them is none to go to.
fn place_of(address: &Address) -> String {
    let host = match address.host.as_str() {
        "0.0.0.0" => "127.0.0.1",
        "::" | "[::]" => "[::1]",
        host => host,
    };
    format!("{host}:{}", address.port)
}

async fn ask(address: &Address, path: &str) -> Result<StatusCode, String> {
    let place = place_of(address);
    let wire = TcpStream::connect(&place).await;
    let wire = wire.map_err(|error| error.to_string())?;
    let request = Request::get(path).header(HOST, &place).body(Body::empty());
    let request = request.map_err(|error| error.to_string())?;
    let talk = handshake(TokioIo::new(wire)).await;
    let (mut sender, connection) = talk.map_err(|error| error.to_string())?;
    let connection = tokio::spawn(connection);
    let answer = sender.send_request(request).await;
    connection.abort();
    Ok(answer.map_err(|error| error.to_string())?.status())
}

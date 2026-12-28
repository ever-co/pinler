// SPDX-License-Identifier: Apache-2.0
//! The command `open`: asks the server that runs on this computer to let the person in.

use std::net::SocketAddr;
use std::process::Command;
use std::time::Duration;

use axum::body::{Body, to_bytes};
use axum::http::header::{CONTENT_TYPE, HOST};
use axum::http::{Request, StatusCode};
use ever_pinler_core::secret::Secret;
use ever_pinler_http::random_text;
use hyper::client::conn::http1::handshake;
use hyper_util::rt::TokioIo;
use serde_json::json;
use tokio::net::TcpStream;
use tokio::time::timeout;

use super::folder::{DataFolder, FolderError, RunningServer};
use super::launch::{Asked, Given, PATH, asks, gives};

/// The server is on the same computer.
const PATIENCE: Duration = Duration::from_secs(10);
const LONGEST: usize = 16 * 1024;

/// An address that lets one browser in, once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invitation {
    /// The address. It is as good as a password, so it belongs into no log.
    pub address: Secret,
    /// Where programs reach the API of this server.
    pub base_url: String,
    /// The server that gave it.
    pub server_id: String,
    /// How long it works.
    pub expires_in_s: i64,
}

impl Invitation {
    /// For a program that opens the address itself.
    #[must_use]
    pub fn to_json(&self) -> String {
        let Self {
            address,
            base_url,
            server_id,
            expires_in_s,
        } = self;
        let address = address.reveal();
        json!({ "address": address, "base_url": base_url, "server_id": server_id, "expires_in_s": expires_in_s })
            .to_string()
    }
}

/// Why nobody was let in.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum NotOpened {
    /// No server uses the folder, or the one that did is gone.
    #[error("Ever Pinler does not run on this computer. Start it first.")]
    NotRunning,
    /// Something answers at the address of the server and cannot show that it is the server.
    #[error(
        "Another program answers at {0}, where Ever Pinler was. Stop it and start Ever Pinler again."
    )]
    SomebodyElse(SocketAddr),
    /// The folder of the installation cannot be read.
    #[error(transparent)]
    Folder(#[from] FolderError),
}

/// Asks the server that uses the folder for an address.
pub async fn invite(folder: &DataFolder) -> Result<Invitation, NotOpened> {
    let server = folder.running().ok_or(NotOpened::NotRunning)?;
    let key = folder.kept_key()?.ok_or(NotOpened::NotRunning)?;
    let wire = timeout(PATIENCE, TcpStream::connect(server.address)).await;
    let Ok(Ok(wire)) = wire else {
        return Err(NotOpened::NotRunning);
    };
    let somebody_else = NotOpened::SomebodyElse(server.address);
    let given = timeout(PATIENCE, ask(wire, &server, &key)).await;
    let given = given.ok().flatten().ok_or(somebody_else)?;
    let base_url = format!("http://{}", server.address);
    Ok(Invitation {
        address: Secret::new(format!("{base_url}/launch/{}", given.launch)),
        base_url,
        server_id: server.server_id,
        expires_in_s: given.expires_in_s,
    })
}

/// None when the answer does not come from a server that has the key.
async fn ask(wire: TcpStream, server: &RunningServer, key: &Secret) -> Option<Given> {
    let question = random_text::<16>().ok()?;
    let asked = Asked {
        proof: asks(&server.server_id, &question).proof(key)?,
        question: question.clone(),
    };
    let request = Request::post(PATH)
        .header(HOST, server.address.to_string())
        .header(CONTENT_TYPE, "application/json")
        .body(Body::from(serde_json::to_vec(&asked).ok()?));
    let (mut sender, connection) = handshake(TokioIo::new(wire)).await.ok()?;
    let connection = tokio::spawn(connection);
    let answer = sender.send_request(request.ok()?).await.ok()?;
    let status = answer.status();
    let body = to_bytes(Body::new(answer.into_body()), LONGEST)
        .await
        .ok()?;
    connection.abort();
    let given: Given = serde_json::from_slice(&body).ok()?;
    let said = gives(&server.server_id, &question, &given.launch);
    let sound = status == StatusCode::OK && said.proven(key, &given.proof);
    sound.then_some(given)
}

/// Opens an address in the browser of the person.
pub fn show(address: &Secret) -> std::io::Result<()> {
    let address = address.reveal();
    let mut command = if cfg!(windows) {
        let mut command = Command::new("rundll32");
        command.args(["url.dll,FileProtocolHandler", address]);
        command
    } else {
        let program = if cfg!(target_os = "macos") {
            "open"
        } else {
            "xdg-open"
        };
        let mut command = Command::new(program);
        command.arg(address);
        command
    };
    let ended = command.status()?;
    if ended.success() {
        return Ok(());
    }
    Err(std::io::Error::other(ended.to_string()))
}

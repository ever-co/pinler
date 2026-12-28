// SPDX-License-Identifier: Apache-2.0
//! `pinler mcp`: the MCP server of Pinler for an agent on this computer. It reads messages on the standard input, sends
//! each to the server with the key of the sign-in, and writes the answers on the standard output.

use std::io::{self, BufRead as _, Write as _};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use serde_json::{Value, json};
use ureq::Agent;
use ureq::http::Request as HttpRequest;
use url::Url;

use crate::base::client::{Client, WORKSPACE, agent, read, unreachable};
use crate::base::failure::{Failure, Outcome};
use crate::session::{Session, variable};

/// A tool may read many pages before it answers.
const WHOLE: Duration = Duration::from_secs(600);
/// The header in which a server names the conversation.
const SESSION: &str = "mcp-session-id";
/// The port of the API in a local install, and the port of its MCP server.
const LOCAL_API: u16 = 4310;
const LOCAL_MCP: u16 = 4312;

/// What every message needs.
struct Bridge {
    agent: Agent,
    address: Url,
    bearer: String,
    workspace: Option<String>,
    conversation: Mutex<Option<String>>,
    out: Mutex<io::Stdout>,
}

/// Runs the bridge until the standard input ends.
pub(crate) fn run(session: &Session) -> Outcome {
    let client = session.signed_in()?;
    let address = address(client)?;
    let credential = client
        .credential()
        .ok_or_else(crate::base::answer::not_signed_in)?;
    let bridge = Arc::new(Bridge {
        agent: agent(WHOLE),
        address,
        bearer: format!("Bearer {}", credential.key.reveal()),
        workspace: credential.workspace.clone(),
        conversation: Mutex::new(None),
        out: Mutex::new(io::stdout()),
    });
    let mut working = Vec::new();
    for line in io::stdin().lock().lines() {
        let Ok(line) = line else {
            break;
        };
        if line.trim().is_empty() {
            continue;
        }
        let bridge = Arc::clone(&bridge);
        working.push(thread::spawn(move || bridge.pass(&line)));
        working.retain(|one| !one.is_finished());
    }
    for one in working {
        // A message that could not be passed on has been answered as a failure already.
        let _ = one.join();
    }
    Ok(())
}

/// The address of the MCP server that belongs to the API server.
fn address(client: &Client) -> Outcome<Url> {
    if let Some(named) = variable("PINLER_MCP_URL") {
        return named
            .parse()
            .map_err(|_| Failure::usage("PINLER_MCP_URL is not an address."));
    }
    Ok(mcp_of(client.server()))
}

fn mcp_of(server: &Url) -> Url {
    let mut address = server.clone();
    let host = server.host_str().unwrap_or_default();
    if let Some(rest) = host.strip_prefix("api.") {
        let _ = address.set_host(Some(&format!("mcp.{rest}")));
        address.set_path("/mcp");
        return address;
    }
    if server.port() == Some(LOCAL_API) {
        let _ = address.set_port(Some(LOCAL_MCP));
        address.set_path("/mcp");
        return address;
    }
    let base = address.path().trim_end_matches('/').to_owned();
    address.set_path(&format!("{base}/mcp"));
    address
}

impl Bridge {
    fn pass(&self, line: &str) {
        let Ok(message) = serde_json::from_str::<Value>(line) else {
            let error = json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32700, "message": "The message is not JSON." } });
            self.write(&error);
            return;
        };
        match self.send(line) {
            Ok(answers) => answers.iter().for_each(|answer| self.write(answer)),
            Err(reason) => {
                // A notification has nobody to tell.
                if let Some(id) = message.get("id") {
                    let error = json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32000, "message": reason } });
                    self.write(&error);
                }
            }
        }
    }

    fn send(&self, line: &str) -> Result<Vec<Value>, String> {
        let mut building = HttpRequest::post(self.address.as_str())
            .header("Authorization", &self.bearer)
            .header("Content-Type", "application/json")
            .header("Accept", "application/json, text/event-stream");
        if let Some(workspace) = &self.workspace {
            building = building.header(WORKSPACE, workspace);
        }
        let conversation = self
            .conversation
            .lock()
            .ok()
            .and_then(|known| known.clone());
        if let Some(conversation) = conversation {
            building = building.header(SESSION, conversation);
        }
        let request = building
            .body(line.to_owned())
            .map_err(|_| "The message could not be sent.".to_owned())?;
        let sent = self.agent.run(request).and_then(read);
        let answer = sent.map_err(|error| unreachable(&self.address, &error).message)?;
        if let Some(named) = answer.header(SESSION)
            && let Ok(mut known) = self.conversation.lock()
        {
            *known = Some(named.to_owned());
        }
        if !answer.is_success() {
            return Err(refused(answer.status));
        }
        let kind = answer.header("content-type").unwrap_or_default().to_owned();
        let text = match answer.body {
            crate::base::answer::Body::Text(text) => text,
            crate::base::answer::Body::Json(document) => document.to_string(),
            crate::base::answer::Body::Broken | crate::base::answer::Body::Empty => String::new(),
        };
        if kind.starts_with("text/event-stream") {
            return Ok(events(&text));
        }
        if text.trim().is_empty() {
            return Ok(Vec::new());
        }
        let document = serde_json::from_str(&text)
            .map_err(|_| "The server answered with something that is not JSON.".to_owned())?;
        Ok(vec![document])
    }

    fn write(&self, message: &Value) {
        let line = format!("{message}\n");
        if let Ok(mut out) = self.out.lock() {
            // When the agent has gone there is nobody to answer.
            let _ = out.write_all(line.as_bytes()).and_then(|()| out.flush());
        }
    }
}

fn refused(status: u16) -> String {
    match status {
        401 => "Pinler did not accept the key. Run `pinler login` again.".to_owned(),
        403 => "The key may not use the MCP server of Pinler.".to_owned(),
        404 => {
            "This Pinler server has no MCP server at this address. Set PINLER_MCP_URL.".to_owned()
        }
        429 => "Too many requests in a short time. Try again in a moment.".to_owned(),
        _ => format!("The MCP server of Pinler failed (HTTP {status})."),
    }
}

/// The messages of a stream of events: the data of each event.
fn events(text: &str) -> Vec<Value> {
    let mut found = Vec::new();
    let mut data = String::new();
    for line in text.lines().chain(std::iter::once("")) {
        if let Some(part) = line.strip_prefix("data:") {
            if !data.is_empty() {
                data.push('\n');
            }
            data.push_str(part.strip_prefix(' ').unwrap_or(part));
            continue;
        }
        if line.is_empty() && !data.is_empty() {
            found.extend(serde_json::from_str(&data).ok());
            data.clear();
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mcp_server_stands_beside_the_api() {
        for (api, mcp) in [
            ("https://api.pinler.com/", "https://mcp.pinler.com/mcp"),
            ("http://127.0.0.1:4310/", "http://127.0.0.1:4312/mcp"),
            (
                "https://pinler.example.com/base",
                "https://pinler.example.com/base/mcp",
            ),
        ] {
            let api: Url = api.parse().expect("an address");
            assert_eq!(mcp_of(&api).as_str(), mcp, "{api}");
        }
    }

    #[test]
    fn each_event_is_one_message() {
        let stream = "event: message\ndata: {\"id\":1}\n\n: a comment\ndata: {\"id\":\ndata: 2}\n";
        assert_eq!(events(stream), [json!({ "id": 1 }), json!({ "id": 2 })]);
    }
}

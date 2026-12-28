// SPDX-License-Identifier: Apache-2.0
//! A stand-in server that answers like Pinler, and the built program run against it.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read as _, Write as _};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;

use serde_json::{Value, json};

/// A made-up integration key.
pub(crate) const KEY: &str = "pnl_madeUpKeyForTestsOnly0123456789abcdefghijk";
/// The id of the made-up project.
pub(crate) const PROJECT: &str = "3f1c2a9e-5b7d-4c1e-9a64-2d8f0b6e7c15";

/// One request the stand-in saw.
#[derive(Debug, Clone)]
pub(crate) struct Seen {
    pub(crate) method: String,
    pub(crate) path: String,
    pub(crate) query: BTreeMap<String, String>,
    pub(crate) headers: BTreeMap<String, String>,
    pub(crate) body: Option<Value>,
}

impl Seen {
    pub(crate) fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).map(String::as_str)
    }
}

/// One answer of the stand-in.
#[derive(Debug, Clone)]
pub(crate) struct Reply {
    pub(crate) status: u16,
    pub(crate) kind: &'static str,
    pub(crate) headers: Vec<(String, String)>,
    pub(crate) body: String,
}

impl Reply {
    pub(crate) fn json(status: u16, body: &Value) -> Self {
        Self {
            status,
            kind: "application/json",
            headers: Vec::new(),
            body: body.to_string(),
        }
    }

    pub(crate) fn text(status: u16, kind: &'static str, body: impl Into<String>) -> Self {
        Self {
            status,
            kind,
            headers: Vec::new(),
            body: body.into(),
        }
    }

    pub(crate) fn header(mut self, name: &str, value: &str) -> Self {
        self.headers.push((name.to_owned(), value.to_owned()));
        self
    }

    /// The way the old server refuses.
    pub(crate) fn refused(status: u16, message: &str) -> Self {
        Self::json(
            status,
            &json!({ "statusCode": status, "message": message, "error": "Refused" }),
        )
    }
}

type Answer = dyn Fn(&Seen) -> Option<Reply> + Send + Sync;

/// A server on a free port of this computer.
pub(crate) struct StandIn {
    pub(crate) address: String,
    seen: Arc<Mutex<Vec<Seen>>>,
}

impl StandIn {
    /// Starts a server that answers with `answer`, and like a Pinler server where `answer` gives nothing.
    pub(crate) fn start(answer: impl Fn(&Seen) -> Option<Reply> + Send + Sync + 'static) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a free port");
        let address = format!("http://{}", listener.local_addr().expect("an address"));
        let seen = Arc::new(Mutex::new(Vec::new()));
        let answer: Arc<Answer> = Arc::new(answer);
        let kept = Arc::clone(&seen);
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let (answer, kept) = (Arc::clone(&answer), Arc::clone(&kept));
                thread::spawn(move || serve(stream, &*answer, &kept));
            }
        });
        Self { address, seen }
    }

    /// The requests so far, without the ones for the API document.
    pub(crate) fn seen(&self) -> Vec<Seen> {
        let seen = self.seen.lock().expect("the list").clone();
        let seen = seen.into_iter();
        seen.filter(|one| !one.path.starts_with("/openapi"))
            .collect()
    }
}

fn serve(stream: TcpStream, answer: &Answer, seen: &Mutex<Vec<Seen>>) {
    let Some(request) = read(&stream) else {
        return;
    };
    seen.lock().expect("the list").push(request.clone());
    let reply = answer(&request).unwrap_or_else(|| usual(&request));
    let mut head = vec![
        format!("HTTP/1.1 {} Stand-in", reply.status),
        format!("Content-Type: {}", reply.kind),
        format!("Content-Length: {}", reply.body.len()),
        "Connection: close".to_owned(),
    ];
    let more = reply.headers.iter();
    head.extend(more.map(|(name, value)| format!("{name}: {value}")));
    let head = head.join("\r\n") + "\r\n\r\n";
    let mut stream = stream;
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(reply.body.as_bytes());
}

fn read(stream: &TcpStream) -> Option<Seen> {
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line).ok()?;
    let mut words = line.split_whitespace();
    let method = words.next()?.to_owned();
    let target = words.next()?.to_owned();
    let mut headers = BTreeMap::new();
    loop {
        let mut line = String::new();
        reader.read_line(&mut line).ok()?;
        let line = line.trim_end();
        if line.is_empty() {
            break;
        }
        let (name, value) = line.split_once(':')?;
        headers.insert(name.to_lowercase(), value.trim().to_owned());
    }
    let is_chunked = headers
        .get("transfer-encoding")
        .is_some_and(|coding| coding.eq_ignore_ascii_case("chunked"));
    let body = if is_chunked {
        chunks(&mut reader)?
    } else {
        let length: usize = headers
            .get("content-length")
            .and_then(|length| length.parse().ok())
            .unwrap_or_default();
        let mut body = vec![0; length];
        reader.read_exact(&mut body).ok()?;
        body
    };
    let (path, query) = target.split_once('?').unwrap_or((&target, ""));
    let query = url::form_urlencoded::parse(query.as_bytes()).into_owned();
    Some(Seen {
        method,
        path: path.to_owned(),
        query: query.collect(),
        headers,
        body: serde_json::from_slice(&body).ok(),
    })
}

/// A body sent in chunks, read up to the line after its last chunk. A request without a body comes this way too, as one
/// empty chunk: left unread, it makes Windows reset the connection when the stand-in closes it, before the program reads
/// the answer.
fn chunks(reader: &mut impl BufRead) -> Option<Vec<u8>> {
    let mut body = Vec::new();
    loop {
        let mut line = String::new();
        reader.read_line(&mut line).ok()?;
        let size = line.split(';').next()?.trim();
        let size = usize::from_str_radix(size, 16).ok()?;
        if size == 0 {
            return trailers(reader).map(|()| body);
        }
        let mut chunk = vec![0; size];
        reader.read_exact(&mut chunk).ok()?;
        body.extend(chunk);
        let mut end = String::new();
        reader.read_line(&mut end).ok()?;
    }
}

/// The lines after the last chunk, up to the empty one.
fn trailers(reader: &mut impl BufRead) -> Option<()> {
    loop {
        let mut line = String::new();
        let read = reader.read_line(&mut line).ok()?;
        if read == 0 || line.trim_end().is_empty() {
            return Some(());
        }
    }
}

/// What a Pinler server answers to the requests every test makes.
fn usual(request: &Seen) -> Reply {
    let is_signed_in = request.header("authorization") == Some(&format!("Bearer {KEY}"));
    match (request.method.as_str(), request.path.as_str()) {
        ("GET", "/openapi.yaml") => Reply::text(
            200,
            "application/yaml",
            include_str!("../../../../../apps/api/openapi.yaml"),
        )
        .header("ETag", "W/\"standin\""),
        ("GET", "/health") => Reply::json(200, &json!({ "status": "ok" })),
        _ if request.header("authorization").is_some() && !is_signed_in => {
            Reply::refused(401, "Authentication is required.")
        }
        ("GET", "/v1/providers") if is_signed_in => {
            Reply::json(200, &json!([])).header("X-Pinler-Integration-Scope", "read")
        }
        ("GET", "/v1/projects") if is_signed_in => Reply::json(
            200,
            &json!([{ "id": PROJECT, "name": "Example", "domain": "example.com", "createdAt": "2026-12-01T09:00:00Z" }]),
        ),
        _ if !is_signed_in => Reply::refused(401, "Authentication is required."),
        _ => Reply::refused(404, &format!("Cannot {} {}", request.method, request.path)),
    }
}

/// The built program in folders of its own.
pub(crate) struct Pinler {
    pub(crate) folder: tempfile::TempDir,
    pub(crate) server: String,
}

/// What a run of the program gave.
pub(crate) struct Ran {
    pub(crate) code: i32,
    pub(crate) out: String,
    pub(crate) err: String,
}

impl Ran {
    pub(crate) fn json(&self) -> Value {
        serde_json::from_str(&self.out).unwrap_or_else(|_| panic!("not JSON: {}", self.out))
    }

    pub(crate) fn error(&self) -> Value {
        serde_json::from_str(&self.err).unwrap_or_else(|_| panic!("not JSON: {}", self.err))
    }

    /// Everything it wrote.
    pub(crate) fn all(&self) -> String {
        format!("{}{}", self.out, self.err)
    }
}

impl Pinler {
    pub(crate) fn new(server: &str) -> Self {
        Self {
            folder: tempfile::tempdir().expect("a folder"),
            server: server.to_owned(),
        }
    }

    pub(crate) fn config(&self) -> PathBuf {
        self.folder.path().join("config")
    }

    /// Runs the program with these words.
    pub(crate) fn run(&self, words: &[&str]) -> Ran {
        self.with(words, &[], None)
    }

    /// Runs the program with variables and a standard input.
    pub(crate) fn with(
        &self,
        words: &[&str],
        variables: &[(&str, &str)],
        input: Option<&str>,
    ) -> Ran {
        let mut command = self.command(words);
        command.envs(variables.iter().copied());
        command.stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        });
        command.stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = command.spawn().expect("the program starts");
        if let (Some(input), Some(mut stdin)) = (input, child.stdin.take()) {
            stdin.write_all(input.as_bytes()).expect("the input");
        }
        let output: Output = child.wait_with_output().expect("the program ends");
        Ran {
            code: output.status.code().unwrap_or(-1),
            out: String::from_utf8_lossy(&output.stdout).into_owned(),
            err: String::from_utf8_lossy(&output.stderr).into_owned(),
        }
    }

    fn command(&self, words: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_pinler"));
        for (name, _) in std::env::vars_os() {
            if name.to_string_lossy().starts_with("PINLER_") {
                command.env_remove(name);
            }
        }
        let home = self.folder.path().join("home");
        command
            .args(words)
            .env("PINLER_CONFIG_DIR", self.config())
            .env("PINLER_CACHE_DIR", self.folder.path().join("cache"))
            .env("PINLER_KEYCHAIN", "off")
            .env("PINLER_SERVER", &self.server)
            .env("HOME", &home)
            .env("USERPROFILE", &home)
            .env("NO_COLOR", "1");
        command
    }

    /// Signs in with the made-up key.
    pub(crate) fn signed_in(server: &str) -> Self {
        let pinler = Self::new(server);
        let ran = pinler.with(&["login"], &[], Some(KEY));
        assert_eq!(ran.code, 0, "{}", ran.all());
        pinler
    }
}

/// Every file under a folder, as text.
pub(crate) fn everything_in(folder: &Path) -> String {
    let mut text = String::new();
    let Ok(entries) = std::fs::read_dir(folder) else {
        return text;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            text.push_str(&everything_in(&path));
        } else {
            text.push_str(&std::fs::read_to_string(&path).unwrap_or_default());
        }
    }
    text
}

// SPDX-License-Identifier: Apache-2.0
//! Servers that answer what a test says, and names that lead where it says.

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ever_pinler_core::async_trait;
use ever_pinler_fetch::{
    Client, FetchSettings, InsideServers, OutboundError, Reason, Resolver, TestHosts,
};
use ever_pinler_plugin_api::outbound::{AllowedHost, CallOptions, HttpRequest, Redirects};
use tokio::io::{AsyncRead, AsyncReadExt as _, AsyncWrite, AsyncWriteExt as _};
use tokio::net::{TcpListener, TcpStream};
use url::Url;

/// Names and the addresses each lookup gives, one after the other. The last one stays.
#[derive(Default)]
pub(crate) struct Names {
    known: HashMap<String, Vec<String>>,
    asked: Mutex<Vec<String>>,
}

impl Names {
    pub(crate) fn of(names: &[(&str, &[&str])]) -> Arc<Self> {
        let own = |answers: &&[&str]| answers.iter().map(|&answer| answer.to_owned()).collect();
        let known = names.iter();
        let known = known.map(|(name, answers)| ((*name).to_owned(), own(answers)));
        Arc::new(Self {
            known: known.collect(),
            asked: Mutex::default(),
        })
    }

    pub(crate) fn asked(&self) -> Vec<String> {
        self.asked.lock().expect("a lock").clone()
    }
}

#[async_trait]
impl Resolver for Names {
    async fn addresses(&self, name: &str) -> Result<Vec<IpAddr>, OutboundError> {
        let before = {
            let mut asked = self.asked.lock().expect("a lock");
            let before = asked.iter().filter(|asked| *asked == name).count();
            asked.push(name.to_owned());
            before
        };
        let answers = self.known.get(name);
        let answer = answers.and_then(|answers| answers.get(before).or_else(|| answers.last()));
        let answer = answer.ok_or_else(|| OutboundError::new(Reason::NameNotFound, name))?;
        let addresses = answer.split(' ');
        Ok(addresses
            .map(|address| address.parse().expect("an address"))
            .collect())
    }

    async fn text_records(&self, name: &str) -> Result<Vec<String>, OutboundError> {
        Ok(vec![format!("pinler={name}")])
    }
}

/// A name server that never answers.
pub(crate) struct Silent;

#[async_trait]
impl Resolver for Silent {
    async fn addresses(&self, _: &str) -> Result<Vec<IpAddr>, OutboundError> {
        std::future::pending().await
    }

    async fn text_records(&self, _: &str) -> Result<Vec<String>, OutboundError> {
        std::future::pending().await
    }
}

pub(crate) const SETTINGS: FetchSettings = FetchSettings {
    certificates: Vec::new(),
    test_hosts: None,
    inside: InsideServers::NONE,
    connecting: Duration::from_secs(10),
};

pub(crate) fn client(settings: FetchSettings, names: Arc<Names>) -> Client {
    Client::new(settings, names).expect("a client")
}

/// A client whose sites are all invented and served here.
pub(crate) fn client_of(sites: &str) -> Client {
    let sites: TestHosts = sites.parse().expect("sites");
    let settings = FetchSettings {
        test_hosts: Some(sites),
        ..SETTINGS
    };
    client(settings, Names::of(&[]))
}

pub(crate) fn get(address: &str) -> HttpRequest {
    HttpRequest::get(Url::parse(address).expect("an address"))
}

/// The hosts a call may reach. The ones with `*` were named by the operator.
pub(crate) fn granted(hosts: &str) -> CallOptions {
    let hosts = hosts.split(' ').map(|host| AllowedHost {
        name: host.trim_start_matches('*').to_owned(),
        below: false,
        by_operator: host.starts_with('*'),
    });
    CallOptions {
        allowed_hosts: Some(hosts.collect()),
        redirects: Redirects::Follow(4),
        ..CallOptions::default()
    }
}

/// A server that answers each request with the next of these, keeps what it was sent, and closes.
pub(crate) struct Site {
    pub(crate) port: u16,
    seen: Arc<Mutex<Vec<String>>>,
}

impl Site {
    pub(crate) async fn answering(answers: Vec<Vec<u8>>) -> Self {
        Self::answering_at(listen().await.0, answers)
    }

    pub(crate) fn answering_at(listener: TcpListener, answers: Vec<Vec<u8>>) -> Self {
        let port = listener.local_addr().expect("an address").port();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let keep = seen.clone();
        tokio::spawn(async move {
            for answer in answers {
                let (mut wire, _) = listener.accept().await.expect("a connection");
                let request = read_request(&mut wire).await;
                keep.lock().expect("a lock").push(request);
                // The client may have read enough and gone.
                let _ = wire.write_all(&answer).await;
                let _ = wire.shutdown().await;
            }
        });
        Self { port, seen }
    }

    /// What it was sent, in order.
    pub(crate) fn seen(&self) -> Vec<String> {
        self.seen.lock().expect("a lock").clone()
    }
}

pub(crate) async fn listen() -> (TcpListener, u16) {
    let listener = listen_at("127.0.0.1", 0).await;
    let port = listener.local_addr().expect("an address").port();
    (listener, port)
}

pub(crate) async fn listen_at(address: &str, port: u16) -> TcpListener {
    let listener = TcpListener::bind((address, port)).await;
    listener.expect("a free port")
}

/// A server that does this with its one connection.
pub(crate) async fn serve<F>(act: impl FnOnce(TcpStream) -> F + Send + 'static) -> u16
where
    F: Future<Output = ()> + Send,
{
    let (listener, port) = listen().await;
    serve_at(listener, act);
    port
}

pub(crate) fn serve_at<F>(listener: TcpListener, act: impl FnOnce(TcpStream) -> F + Send + 'static)
where
    F: Future<Output = ()> + Send,
{
    tokio::spawn(async move {
        let (wire, _) = listener.accept().await.expect("a connection");
        act(wire).await;
    });
}

/// The head of a request and as much body as it announces.
pub(crate) async fn read_request(wire: &mut (impl AsyncRead + AsyncWrite + Unpin)) -> String {
    let mut read = Vec::new();
    loop {
        let byte = wire.read_u8().await.expect("a request");
        read.push(byte);
        if read.ends_with(b"\r\n\r\n") {
            break;
        }
    }
    let head = String::from_utf8(read).expect("text");
    let mut lines = head.lines();
    let length = lines.find_map(|line| line.strip_prefix("content-length: "));
    let length = length.map_or(0, |length| length.parse().expect("a number"));
    let mut body = vec![0; length];
    wire.read_exact(&mut body).await.expect("a body");
    head + &String::from_utf8(body).expect("text")
}

/// A plain answer with these lines of a head and this body.
pub(crate) fn answer(head: &str, body: impl AsRef<[u8]>) -> Vec<u8> {
    let body = body.as_ref();
    let length = format!("content-length: {}\r\n", body.len());
    let length = if body.is_empty() { "" } else { &length };
    [format!("HTTP/1.1 {head}\r\n{length}\r\n").as_bytes(), body].concat()
}

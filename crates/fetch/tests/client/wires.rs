// SPDX-License-Identifier: Apache-2.0
//! Connections to mail servers: where they go, what leaves before they are encrypted, and where they end.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use ever_pinler_core::id::WorkspaceId;
use ever_pinler_fetch::{Client, FetchSettings, OutboundError, Reason, Wires as _};
use ever_pinler_plugin_api::outbound::AllowedHost;
use ever_pinler_plugin_api::wire::{PlainWire, Wire, WireOptions, WireTarget};
use rustls::pki_types::CertificateDer;
use tokio::io::{AsyncRead, AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::TcpListener;
use tokio::time::timeout;
use url::Host;
use uuid::Uuid;

use crate::certificates::{Shown, acceptor, shown, signed_by_itself};
use crate::support::{Names, SETTINGS, Silent, client, listen, listen_at, serve_at};

const NAME: &str = "mail.test";

/// What a server heard, line by line.
#[derive(Clone, Default)]
struct Heard(Arc<Mutex<Vec<String>>>);

impl Heard {
    fn add(&self, how: &str, line: &str) {
        let mut heard = self.0.lock().expect("a lock");
        heard.push(format!("{how} {line}"));
    }

    fn lines(&self) -> Vec<String> {
        self.0.lock().expect("a lock").clone()
    }
}

/// How a server begins.
#[derive(Clone, Copy)]
enum Begins {
    Encrypted,
    /// Openly. When it is asked to encrypt it agrees and says this too.
    Openly(&'static str),
}

async fn line(wire: &mut (impl AsyncRead + Unpin)) -> Option<String> {
    let mut read = Vec::new();
    loop {
        match wire.read_u8().await.ok()? {
            b'\n' => return Some(String::from_utf8(read).expect("text").trim_end().to_owned()),
            byte => read.push(byte),
        }
    }
}

/// A mail server that gives back each line it is told. It has no answer to `HUSH`, and ends after `QUIT`.
fn mail_server(listener: TcpListener, shown: Shown, begins: Begins) -> Heard {
    let heard = Heard::default();
    let keep = heard.clone();
    let acceptor = acceptor(shown);
    serve_at(listener, move |mut wire| async move {
        if let Begins::Openly(more) = begins {
            let agreed = format!("220 go on\r\n{more}");
            for answer in ["220 mail.test\r\n", "250-mail.test\r\n250 STARTTLS\r\n"] {
                wire.write_all(answer.as_bytes()).await.expect("a client");
                let Some(told) = line(&mut wire).await else {
                    return;
                };
                keep.add("open", &told);
            }
            wire.write_all(agreed.as_bytes()).await.expect("a client");
        }
        let Ok(mut wire) = acceptor.accept(wire).await else {
            return;
        };
        while let Some(told) = line(&mut wire).await {
            keep.add("encrypted", &told);
            if told == "QUIT" {
                break;
            }
            if told != "HUSH" {
                let answer = format!("250 {told}\r\n");
                wire.write_all(answer.as_bytes()).await.expect("a client");
                wire.flush().await.expect("a client");
            }
        }
        // The client may be gone.
        let _ = wire.shutdown().await;
    });
    heard
}

/// A client for which `mail.test` is served at this port.
fn client_for(port: u16, trusted: Option<CertificateDer<'static>>) -> Client {
    let site = format!("{NAME}=127.0.0.1:{port}");
    let settings = FetchSettings {
        certificates: trusted.into_iter().collect(),
        test_hosts: Some(site.parse().expect("a site")),
        ..SETTINGS
    };
    client(settings, Names::of(&[]))
}

/// A server a workspace named, or with `*` the operator.
fn to(host: &str, port: u16) -> WireTarget {
    let name = host.trim_start_matches('*');
    let allowed = AllowedHost {
        // The host of a plugin writes a grant in the one form an address has.
        name: Host::parse(name).expect("a server").to_string(),
        below: false,
        by_operator: host.starts_with('*'),
    };
    WireTarget::new(name, port).options(WireOptions {
        allowed_hosts: vec![allowed],
        ..WireOptions::default()
    })
}

/// The same for somebody who may use the servers inside the operator's network.
fn let_in(mut to: WireTarget) -> WireTarget {
    to.options.may_go_inside = true;
    to
}

fn refused<T>(opened: Result<T, OutboundError>) -> OutboundError {
    opened.err().expect("a refusal")
}

async fn tell(wire: &mut dyn Wire, line: &str) -> String {
    let sent = wire.send(format!("{line}\r\n").as_bytes()).await;
    sent.expect("an open connection");
    let answer = wire.receive().await.expect("an open connection");
    String::from_utf8(answer.expect("an answer")).expect("text")
}

/// Goes on as far as the encryption.
async fn asked_to_encrypt(client: &Client) -> Box<dyn PlainWire> {
    let opened = client.open_plainly(to(NAME, 587)).await;
    let mut wire = opened.expect("a connection");
    assert_eq!(wire.hear().await.expect("a greeting"), "220 mail.test");
    wire.say("EHLO pinler.test").await.expect("a greeting");
    assert_eq!(wire.hear().await.expect("a name"), "250-mail.test");
    assert_eq!(wire.hear().await.expect("an ability"), "250 STARTTLS");
    wire
}

#[tokio::test]
async fn a_connection_is_encrypted_from_its_first_byte() {
    let (listener, port) = listen().await;
    let shown = shown(NAME, |_| ());
    let client = client_for(port, Some(shown.authority.clone()));
    let heard = mail_server(listener, shown, Begins::Encrypted);
    let mut wire = client.open(to(NAME, 465)).await.expect("a connection");
    assert_eq!(
        tell(wire.as_mut(), "AUTH made-up").await,
        "250 AUTH made-up\r\n"
    );
    wire.send(b"QUIT\r\n").await.expect("an open connection");
    assert_eq!(wire.receive().await, Ok(None), "the server ended it");
    assert_eq!(heard.lines(), ["encrypted AUTH made-up", "encrypted QUIT"]);
}

#[tokio::test]
async fn an_open_connection_carries_only_what_leads_to_its_encryption() {
    let (listener, port) = listen().await;
    let shown = shown(NAME, |_| ());
    let client = client_for(port, Some(shown.authority.clone()));
    let heard = mail_server(listener, shown, Begins::Openly(""));
    let mut wire = asked_to_encrypt(&client).await;
    for kept_back in [
        "AUTH PLAIN made-up",
        "MAIL FROM:<news@example.com>",
        "STARTTLS\r\nAUTH PLAIN made-up",
    ] {
        let refused = wire.say(kept_back).await.expect_err(kept_back);
        assert_eq!(refused.reason, Reason::RequestNotValid);
        assert!(!refused.log.contains("made-up"), "{refused}");
    }
    wire.say("STARTTLS").await.expect("the question");
    assert_eq!(wire.hear().await.expect("a yes"), "220 go on");
    let mut wire = wire.encrypt().await.expect("an encrypted connection");
    assert_eq!(
        tell(wire.as_mut(), "AUTH made-up").await,
        "250 AUTH made-up\r\n"
    );
    let lines = [
        "open EHLO pinler.test",
        "open STARTTLS",
        "encrypted AUTH made-up",
    ];
    assert_eq!(heard.lines(), lines);
}

#[tokio::test]
async fn what_came_before_the_encryption_is_not_taken_over_into_it() {
    let (listener, port) = listen().await;
    let shown = shown(NAME, |_| ());
    let client = client_for(port, Some(shown.authority.clone()));
    let heard = mail_server(listener, shown, Begins::Openly("250 from somebody\r\n"));
    let mut wire = asked_to_encrypt(&client).await;
    wire.say("STARTTLS").await.expect("the question");
    assert_eq!(wire.hear().await.expect("a yes"), "220 go on");
    let refused = refused(wire.encrypt().await);
    assert_eq!(refused.reason, Reason::Other, "{refused}");
    assert_eq!(heard.lines(), ["open EHLO pinler.test", "open STARTTLS"]);
}

#[tokio::test]
async fn a_server_that_is_not_believed_is_told_nothing() {
    let other = || shown("other.test", |_| ());
    for (what, shown, trusted, reason) in [
        (
            "another name",
            other(),
            true,
            Reason::CertificateForAnotherName,
        ),
        (
            "nobody known",
            shown(NAME, |_| ()),
            false,
            Reason::CertificateNotVerified,
        ),
        (
            "itself",
            signed_by_itself(),
            false,
            Reason::CertificateSelfSigned,
        ),
    ] {
        let (listener, port) = listen().await;
        let client = client_for(port, trusted.then(|| shown.authority.clone()));
        let heard = mail_server(listener, shown, Begins::Encrypted);
        let refused = refused(client.open(to(NAME, 465)).await);
        assert_eq!(refused.reason, reason, "{what}: {refused}");
        assert_eq!(heard.lines(), Vec::<String>::new(), "{what}");
    }

    let (listener, port) = listen().await;
    let shown = other();
    let client = client_for(port, Some(shown.authority.clone()));
    let heard = mail_server(listener, shown, Begins::Openly(""));
    let mut wire = asked_to_encrypt(&client).await;
    wire.say("STARTTLS").await.expect("the question");
    wire.hear().await.expect("a yes");
    let refused = refused(wire.encrypt().await);
    assert_eq!(refused.reason, Reason::CertificateForAnotherName);
    assert_eq!(heard.lines(), ["open EHLO pinler.test", "open STARTTLS"]);
}

#[tokio::test]
async fn a_server_at_a_private_address_is_refused_before_anything_connects() {
    let listener = listen_at("127.0.0.47", 2525).await;
    let names = Names::of(&[
        ("mail.example.com", &["127.0.0.47"]),
        ("mixed.example.com", &["1.1.1.1 10.0.0.8"]),
        ("cloud.example.com", &["169.254.169.254"]),
    ]);
    let client = client(SETTINGS, names);
    for host in [
        "mail.example.com",
        "mixed.example.com",
        "cloud.example.com",
        "127.0.0.47",
        "10.0.0.5",
        "[::1]",
        "[::ffff:10.0.0.1]",
    ] {
        let refused_openly = refused(client.open_plainly(to(host, 2525)).await);
        let refused = refused(client.open(to(host, 2525)).await);
        for refused in [refused, refused_openly] {
            assert_eq!(
                refused.reason,
                Reason::AddressNotPublic,
                "{host}: {refused}"
            );
        }
    }
    let asked = timeout(Duration::from_millis(50), listener.accept()).await;
    assert!(asked.is_err(), "a connection was opened");
}

#[tokio::test]
async fn a_server_inside_is_reached_by_those_who_are_let_in() {
    let inside = FetchSettings {
        inside: "mail.internal, cloud.internal".parse().expect("servers"),
        ..SETTINGS
    };
    let shown = shown("mail.internal", |_| ());
    let settings = FetchSettings {
        certificates: vec![shown.authority.clone()],
        ..inside
    };
    // A second lookup would lead elsewhere, so there must not be one.
    let names = Names::of(&[
        ("mail.internal", &["127.0.0.46", "169.254.169.254"]),
        ("cloud.internal", &["169.254.169.254"]),
        ("other.internal", &["127.0.0.46"]),
    ]);
    let client = client(settings, names.clone());
    let listener = listen_at("127.0.0.46", 2525).await;
    mail_server(listener, shown, Begins::Encrypted);
    let opened = client.open(let_in(to("mail.internal", 2525))).await;
    let mut wire = opened.expect("a connection");
    assert_eq!(tell(wire.as_mut(), "NOOP").await, "250 NOOP\r\n");
    assert_eq!(names.asked(), ["mail.internal"]);

    for (what, to) in [
        ("not let in", to("mail.internal", 2525)),
        ("the keys of the cloud", let_in(to("cloud.internal", 2525))),
        ("not on the list", let_in(to("other.internal", 2525))),
    ] {
        let refused = refused(client.open(to).await);
        assert_eq!(refused.reason, Reason::AddressNotPublic, "{what}");
    }
}

#[tokio::test]
async fn a_server_in_a_variable_of_the_operator_is_reached_at_its_private_address() {
    let shown = shown("mail.internal", |_| ());
    let settings = FetchSettings {
        certificates: vec![shown.authority.clone()],
        ..SETTINGS
    };
    let names = Names::of(&[("mail.internal", &["127.0.0.45"])]);
    let client = client(settings, names);
    let listener = listen_at("127.0.0.45", 2525).await;
    mail_server(listener, shown, Begins::Encrypted);
    let opened = client.open(to("*mail.internal", 2525)).await;
    let mut wire = opened.expect("a connection");
    assert_eq!(tell(wire.as_mut(), "NOOP").await, "250 NOOP\r\n");
    let refused = refused(client.open(to("mail.internal", 2525)).await);
    assert_eq!(refused.reason, Reason::AddressNotPublic);
}

#[tokio::test]
async fn what_is_no_mail_server_is_refused_before_its_name_is_looked_up() {
    let names = Names::of(&[("mail.example.com", &["1.1.1.1"])]);
    let client = client(SETTINGS, names.clone());
    for port in [0, 22, 25, 80, 443, 5432] {
        let refused = refused(client.open(to("mail.example.com", port)).await);
        assert_eq!(refused.reason, Reason::PortNotAllowed, "{port}");
        let refused = client.open_plainly(to("mail.example.com", port)).await;
        assert!(refused.is_err(), "{port}");
        let of_operator = client.open(to("*mail.example.com", port)).await;
        assert!(of_operator.is_err(), "{port}");
    }
    let mut elsewhere = to("mail.example.com", 587);
    elsewhere.host = "other.example.com".to_owned();
    let not_granted = refused(client.open(elsewhere).await);
    assert_eq!(not_granted.reason, Reason::HostNotGranted);
    let mut whole = to("mail.example.com", 587);
    whole.host = "smtp://ada:made-up@mail.example.com".to_owned();
    let unreadable = refused(client.open(whole).await);
    assert_eq!(unreadable.reason, Reason::RequestNotValid);
    assert!(!unreadable.log.contains("made-up"), "{unreadable}");
    assert_eq!(names.asked(), Vec::<String>::new());
}

#[tokio::test]
async fn a_workspace_has_only_a_few_connections_at_once() {
    let (listener, port) = listen().await;
    let site = format!("{NAME}=127.0.0.1:{port}");
    let settings = FetchSettings {
        test_hosts: Some(site.parse().expect("a site")),
        connecting: Duration::from_millis(200),
        ..SETTINGS
    };
    let client = client(settings, Names::of(&[]));
    let [acme, birch] = [1, 2].map(|nth| WorkspaceId(Uuid::from_u128(nth)));
    let open = async |workspace| {
        let mut to = to(NAME, 587);
        to.options.workspace = Some(workspace);
        client.open_plainly(to).await
    };
    let mut held = Vec::new();
    for _ in 0..5 {
        held.push(open(acme).await.expect("a connection"));
    }
    let refused = refused(open(acme).await);
    assert_eq!(refused.reason, Reason::NoPlace);
    assert!(refused.log.contains("as many connections"), "{refused}");
    assert!(open(birch).await.is_ok(), "the others go on");
    held.pop();
    assert!(open(acme).await.is_ok(), "one ended");
    drop(listener);
}

#[tokio::test]
async fn a_connection_nobody_uses_ends_at_its_time() {
    let (listener, port) = listen().await;
    let client = client_for(port, None);
    let ask = async |timeout_ms| {
        let mut to = to(NAME, 587);
        to.options.workspace = Some(WorkspaceId(Uuid::from_u128(1)));
        to.options.timeout_ms = timeout_ms;
        client.open_plainly(to).await
    };
    let mut forgotten = Vec::new();
    for _ in 0..5 {
        forgotten.push(ask(1_500).await.expect("a connection"));
    }
    let (mut first, _) = listener.accept().await.expect("a connection");
    assert!(ask(10_000).await.is_ok(), "it waited for the place of one");
    let read = first.read(&mut [0; 8]).await;
    assert_eq!(read.expect("an end"), 0, "the socket is closed");
    tokio::time::sleep(Duration::from_millis(500)).await;
    for mut wire in forgotten {
        let said = wire.say("EHLO pinler.test").await;
        assert_eq!(said.map_err(|error| error.reason), Err(Reason::TimedOut));
        let heard = wire.hear().await;
        assert_eq!(heard.map_err(|error| error.reason), Err(Reason::TimedOut));
    }
}

#[tokio::test]
async fn who_stops_waiting_gives_the_place_back() {
    let (listener, port) = listen().await;
    let site = format!("{NAME}=127.0.0.1:{port}");
    let settings = FetchSettings {
        test_hosts: Some(site.parse().expect("a site")),
        ..SETTINGS
    };
    let client = Client::new(settings, Arc::new(Silent)).expect("a client");
    let ask = async |host: &str, limit| {
        let mut to = to(host, 587);
        to.options.workspace = Some(WorkspaceId(Uuid::from_u128(1)));
        timeout(Duration::from_millis(limit), client.open_plainly(to)).await
    };
    for _ in 0..5 {
        let ended = ask("mail.example.com", 50).await;
        assert!(ended.is_err(), "its name was looked up until then");
    }
    let mut held = Vec::new();
    for _ in 0..5 {
        let opened = ask(NAME, 1_000).await.expect("a place at once");
        held.push(opened.expect("a connection"));
    }
    drop(listener);
}

#[tokio::test]
async fn a_connection_ends_at_its_limits() {
    let limited = |change: fn(&mut WireOptions)| {
        let mut to = to(NAME, 465);
        change(&mut to.options);
        to
    };
    for (to, line, reason, arrived) in [
        (
            limited(|options| options.max_sent = 5),
            "much too long",
            Reason::TooLarge,
            false,
        ),
        (
            limited(|options| options.max_received = 5),
            "much too long",
            Reason::TooLarge,
            true,
        ),
        (
            limited(|options| options.timeout_ms = 1_500),
            "HUSH",
            Reason::TimedOut,
            true,
        ),
    ] {
        let (listener, port) = listen().await;
        let shown = shown(NAME, |_| ());
        let client = client_for(port, Some(shown.authority.clone()));
        let heard = mail_server(listener, shown, Begins::Encrypted);
        let mut wire = client.open(to).await.expect("a connection");
        let sent = wire.send(format!("{line}\r\n").as_bytes()).await;
        let ended = match sent {
            Ok(()) => wire.receive().await.map(|_| ()),
            Err(error) => Err(error),
        };
        let ended = ended.expect_err("a limit");
        assert_eq!(ended.reason, reason, "{line}: {ended}");
        assert_eq!(heard.lines().len(), usize::from(arrived), "{line}");
    }
}

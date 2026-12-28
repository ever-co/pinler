// SPDX-License-Identifier: Apache-2.0
//! A mail server on 127.0.0.1 that keeps every letter it takes. No letter goes any further.

use std::sync::{Arc, Mutex, PoisonError};

use mail_parser::MessageParser;
use rcgen::{BasicConstraints, CertificateParams, DnType, IsCa, Issuer, KeyPair};
use rustls::ServerConfig;
use rustls::crypto::CryptoProvider;
use rustls::pki_types::{PrivateKeyDer, PrivatePkcs8KeyDer};
use tokio::io::{AsyncBufReadExt as _, AsyncRead, AsyncWrite, AsyncWriteExt as _, BufReader};
use tokio::net::TcpListener;
use tokio_rustls::TlsAcceptor;
use url::Url;

use crate::until;

/// A letter as the person reads it.
#[derive(Debug, Clone)]
pub(crate) struct Letter {
    /// Whom the sender named to the server.
    pub(crate) from: String,
    /// Every recipient.
    pub(crate) to: Vec<String>,
    pub(crate) subject: String,
    pub(crate) text: String,
}

impl Letter {
    /// The link on its last line.
    pub(crate) fn link(&self) -> Url {
        let last = self.text.trim_end().lines().last().expect("a line");
        last.parse().expect("a link on the last line")
    }
}

/// The server. It stops with the test.
#[derive(Clone)]
pub(crate) struct MailBox {
    scheme: &'static str,
    port: u16,
    letters: Arc<Mutex<Vec<Letter>>>,
}

impl MailBox {
    pub(crate) async fn open() -> Self {
        Self::serve(None).await
    }

    /// One that is private from the first byte, with the certificate of the company that vouches for it.
    pub(crate) async fn open_private() -> (Self, String) {
        let (shown, authority) = shown();
        let mail_box = Self::serve(Some(TlsAcceptor::from(Arc::new(shown)))).await;
        (mail_box, authority)
    }

    async fn serve(private: Option<TlsAcceptor>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port");
        let port = listener.local_addr().expect("an address").port();
        let mail_box = Self {
            scheme: private.as_ref().map_or("smtp", |_| "smtps"),
            port,
            letters: Arc::default(),
        };
        let serving = mail_box.clone();
        tokio::spawn(async move {
            while let Ok((wire, _)) = listener.accept().await {
                let (serving, private) = (serving.clone(), private.clone());
                tokio::spawn(async move {
                    let Some(private) = private else {
                        return serving.converse(wire).await;
                    };
                    // Whoever does not believe the certificate hangs up here.
                    if let Ok(wire) = private.accept(wire).await {
                        serving.converse(wire).await;
                    }
                });
            }
        });
        mail_box
    }

    /// What an operator writes into the settings to use it.
    pub(crate) fn address(&self) -> String {
        format!("{}://127.0.0.1:{}", self.scheme, self.port)
    }

    /// Every letter it took so far.
    pub(crate) fn letters(&self) -> Vec<Letter> {
        let letters = self.letters.lock();
        letters.unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// The letter with this number, counted from one, once it is there. It is the last one.
    pub(crate) async fn letter(&self, number: usize) -> Letter {
        until("a letter arrives", async || self.letters().len() >= number).await;
        let mut letters = self.letters();
        assert_eq!(letters.len(), number, "{letters:?}");
        letters.remove(number - 1)
    }

    /// One conversation, up to its end.
    async fn converse(&self, wire: impl AsyncRead + AsyncWrite + Unpin) {
        let mut wire = BufReader::new(wire);
        let (mut from, mut to) = (String::new(), Vec::new());
        let mut answer = "220 mail.test ready";
        loop {
            if say(&mut wire, answer).await.is_none() {
                return;
            }
            let Some(line) = hear(&mut wire).await else {
                return;
            };
            let order = line.to_ascii_uppercase();
            answer = "250 taken";
            if order.starts_with("MAIL FROM:") {
                from = address_in(&line);
                to.clear();
            } else if order.starts_with("RCPT TO:") {
                to.push(address_in(&line));
            } else if order == "DATA" {
                if say(&mut wire, "354 go ahead").await.is_none() {
                    return;
                }
                let Some(sent) = read_letter(&mut wire).await else {
                    return;
                };
                self.keep(&from, &to, &sent);
            } else if order == "QUIT" {
                let _ = say(&mut wire, "221 bye").await;
                return;
            }
        }
    }

    fn keep(&self, from: &str, to: &[String], sent: &[u8]) {
        let parsed = MessageParser::default().parse(sent).expect("a letter");
        let text = parsed.body_text(0).expect("a text");
        let letter = Letter {
            from: from.to_owned(),
            to: to.to_vec(),
            subject: parsed.subject().unwrap_or_default().to_owned(),
            text: text.replace("\r\n", "\n"),
        };
        let mut letters = self.letters.lock().unwrap_or_else(PoisonError::into_inner);
        letters.push(letter);
    }
}

/// What a server at 127.0.0.1 shows, and the certificate of the made-up company that vouches for it, as PEM.
fn shown() -> (ServerConfig, String) {
    let mut company = CertificateParams::default();
    company.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    company
        .distinguished_name
        .push(DnType::CommonName, "A made up company");
    let key = KeyPair::generate().expect("a key");
    let authority = company.self_signed(&key).expect("a certificate").pem();
    let company = Issuer::new(company, key);
    let own = CertificateParams::new(["127.0.0.1".to_owned()]).expect("a name");
    let key = KeyPair::generate().expect("a key");
    let certificate = own.signed_by(&key, &company).expect("a certificate");
    let key = PrivateKeyDer::from(PrivatePkcs8KeyDer::from(key.serialize_der()));
    let config = ServerConfig::builder_with_provider(provider())
        .with_safe_default_protocol_versions()
        .expect("versions")
        .with_no_client_auth()
        .with_single_cert(vec![certificate.der().clone()], key);
    (config.expect("a certificate"), authority)
}

#[expect(deprecated, reason = "the same library as in the server")]
fn provider() -> Arc<CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

async fn say(wire: &mut BufReader<impl AsyncRead + AsyncWrite + Unpin>, line: &str) -> Option<()> {
    let line = format!("{line}\r\n");
    let wire = wire.get_mut();
    wire.write_all(line.as_bytes()).await.ok()?;
    wire.flush().await.ok()
}

async fn hear(wire: &mut BufReader<impl AsyncRead + Unpin>) -> Option<String> {
    let mut line = String::new();
    let read = wire.read_line(&mut line).await.ok()?;
    (read > 0).then(|| line.trim_end().to_owned())
}

/// The lines up to the dot, without the dot a sender puts before a line that begins with one.
async fn read_letter(wire: &mut BufReader<impl AsyncRead + Unpin>) -> Option<Vec<u8>> {
    let mut letter = Vec::new();
    loop {
        let mut line = Vec::new();
        if wire.read_until(b'\n', &mut line).await.ok()? == 0 {
            return None;
        }
        if line == b".\r\n" {
            return Some(letter);
        }
        letter.extend_from_slice(line.strip_prefix(b".").unwrap_or(&line));
    }
}

fn address_in(line: &str) -> String {
    let (_, rest) = line.split_once('<').expect("an address");
    let (address, _) = rest.split_once('>').expect("the end of the address");
    address.to_owned()
}

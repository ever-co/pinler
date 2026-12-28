// SPDX-License-Identifier: Apache-2.0
//! A mail server on 127.0.0.1 that the tests start: it answers as a test tells it to and keeps every message it took.
//! Nothing here reaches another machine.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use rcgen::{BasicConstraints, CertificateParams, DnType, IsCa, Issuer, KeyPair};
use rustls::ServerConfig;
use rustls::crypto::CryptoProvider;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use tokio::io::{AsyncBufReadExt as _, AsyncRead, AsyncWrite, AsyncWriteExt as _, BufReader};
use tokio::net::TcpListener;
use tokio_rustls::TlsAcceptor;

/// What the server does in the next conversation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Next {
    /// 451 to the sender.
    Busy,
    /// 550 to every recipient.
    Refuse,
    /// 550 to this recipient.
    RefuseRecipient(String),
    /// 535 to the login.
    RefuseLogin,
    /// It takes the message and closes before it answers.
    LoseAnswer,
    /// It keeps silent after the greeting.
    Silent,
}

/// What the server offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Offer {
    /// No STARTTLS.
    #[default]
    Clear,
    /// STARTTLS.
    StartTls,
    /// TLS from the first byte.
    Implicit,
}

/// What a private server shows of itself.
pub(crate) struct Shown {
    certificate: CertificateDer<'static>,
    key: KeyPair,
}

impl Shown {
    /// A certificate for 127.0.0.1 that signed itself, so nobody vouches for it.
    fn by_itself() -> Self {
        let own = CertificateParams::new(["127.0.0.1".to_owned()]).expect("a name");
        let key = KeyPair::generate().expect("a key");
        let certificate = own.self_signed(&key).expect("a certificate");
        let certificate = certificate.der().clone();
        Self { certificate, key }
    }
}

/// The authority of a company. No public one vouches for it.
pub(crate) struct Authority {
    certificate: CertificateDer<'static>,
    issuer: Issuer<'static, KeyPair>,
}

impl Authority {
    pub(crate) fn new() -> Self {
        let mut own = CertificateParams::default();
        own.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
        own.distinguished_name
            .push(DnType::CommonName, "A made up authority");
        let key = KeyPair::generate().expect("a key");
        let certificate = own.self_signed(&key).expect("a certificate");
        Self {
            certificate: certificate.der().clone(),
            issuer: Issuer::new(own, key),
        }
    }

    /// What an operator trusts, as DER.
    pub(crate) fn certificate(&self) -> Vec<u8> {
        self.certificate.to_vec()
    }

    /// A certificate it signs for the server of this name.
    pub(crate) fn signs(&self, name: &str, change: impl FnOnce(&mut CertificateParams)) -> Shown {
        let mut own = CertificateParams::new([name.to_owned()]).expect("a name");
        change(&mut own);
        let key = KeyPair::generate().expect("a key");
        let certificate = own.signed_by(&key, &self.issuer).expect("a certificate");
        let certificate = certificate.der().clone();
        Shown { certificate, key }
    }
}

/// A message as it reached the server.
#[derive(Debug, Clone)]
pub(crate) struct Received {
    /// The `MAIL FROM` address.
    pub(crate) envelope_from: String,
    /// The recipients it took.
    pub(crate) envelope_to: Vec<String>,
    /// The message, without its dot-stuffing.
    pub(crate) data: Vec<u8>,
    /// Whether the conversation was private when it arrived.
    pub(crate) private: bool,
}

#[derive(Default)]
struct State {
    next: Option<Next>,
    received: Vec<Received>,
    logins: Vec<String>,
    conversations: usize,
}

/// The server. It stops with the test.
#[derive(Clone)]
pub(crate) struct TestServer {
    /// Its port on 127.0.0.1.
    pub(crate) port: u16,
    state: Arc<Mutex<State>>,
}

trait Wire: AsyncRead + AsyncWrite + Unpin + Send {}

impl<T: AsyncRead + AsyncWrite + Unpin + Send> Wire for T {}

impl TestServer {
    /// A server that offers this. Nobody vouches for its certificate.
    pub(crate) async fn start(offer: Offer) -> Self {
        Self::start_showing(offer, Shown::by_itself()).await
    }

    /// A server that offers this and shows this certificate.
    pub(crate) async fn start_showing(offer: Offer, shown: Shown) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port");
        let port = listener.local_addr().expect("an address").port();
        let state = Arc::new(Mutex::new(State::default()));
        let server = Self { port, state };
        let tls = TlsAcceptor::from(Arc::new(config(shown)));
        let serving = server.clone();
        tokio::spawn(async move {
            while let Ok((wire, _)) = listener.accept().await {
                let next = {
                    let mut state = serving.state();
                    state.conversations += 1;
                    state.next.take()
                };
                let (serving, tls) = (serving.clone(), tls.clone());
                tokio::spawn(async move {
                    let wire: Box<dyn Wire> = match offer {
                        Offer::Implicit => match tls.accept(wire).await {
                            Ok(private) => Box::new(private),
                            Err(_) => return,
                        },
                        Offer::Clear | Offer::StartTls => Box::new(wire),
                    };
                    let private = offer == Offer::Implicit;
                    let offers_starttls = offer == Offer::StartTls;
                    serving
                        .converse(wire, next, private, offers_starttls, tls)
                        .await;
                });
            }
        });
        server
    }

    /// What the server does in the next conversation.
    pub(crate) fn next(&self, next: Next) {
        self.state().next = Some(next);
    }

    /// Every message it took.
    pub(crate) fn received(&self) -> Vec<Received> {
        self.state().received.clone()
    }

    /// Every user that logged in, in order.
    pub(crate) fn logins(&self) -> Vec<String> {
        self.state().logins.clone()
    }

    /// How many conversations began.
    pub(crate) fn conversations(&self) -> usize {
        self.state().conversations
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    async fn converse(
        &self,
        wire: Box<dyn Wire>,
        next: Option<Next>,
        mut private: bool,
        offers_starttls: bool,
        tls: TlsAcceptor,
    ) {
        let mut wire = BufReader::new(wire);
        if say(&mut wire, "220 mail.test ESMTP made up\r\n")
            .await
            .is_err()
        {
            return;
        }
        if next == Some(Next::Silent) {
            while hear(&mut wire).await.is_some() {}
            return;
        }
        let mut from = String::new();
        let mut to: Vec<String> = Vec::new();
        loop {
            let Some(line) = hear(&mut wire).await else {
                return;
            };
            let upper = line.to_ascii_uppercase();
            let answer = if upper.starts_with("EHLO") {
                let starttls = if offers_starttls && !private {
                    "250-STARTTLS\r\n"
                } else {
                    ""
                };
                format!(
                    "250-mail.test\r\n{starttls}250-AUTH PLAIN LOGIN\r\n250-8BITMIME\r\n250-SMTPUTF8\r\n250 OK\r\n"
                )
            } else if upper.starts_with("STARTTLS") {
                if say(&mut wire, "220 go ahead\r\n").await.is_err() {
                    return;
                }
                let Ok(upgraded) = tls.accept(wire.into_inner()).await else {
                    return;
                };
                wire = BufReader::new(Box::new(upgraded));
                private = true;
                continue;
            } else if upper.starts_with("AUTH") {
                let Some(user) = self.log_in(&mut wire, &line).await else {
                    return;
                };
                if next == Some(Next::RefuseLogin) {
                    "535 5.7.8 made-up refusal that repeats secret-word\r\n".to_owned()
                } else {
                    self.state().logins.push(user);
                    "235 2.7.0 OK\r\n".to_owned()
                }
            } else if upper.starts_with("MAIL FROM:") {
                from = between(&line, '<', '>');
                to.clear();
                if next == Some(Next::Busy) {
                    "451 4.3.0 busy\r\n".to_owned()
                } else {
                    "250 OK\r\n".to_owned()
                }
            } else if upper.starts_with("RCPT TO:") {
                let recipient = between(&line, '<', '>');
                let refused = match &next {
                    Some(Next::Refuse) => true,
                    Some(Next::RefuseRecipient(one)) => *one == recipient,
                    _ => false,
                };
                if refused {
                    "550 5.1.1 no such user\r\n".to_owned()
                } else {
                    to.push(recipient);
                    "250 OK\r\n".to_owned()
                }
            } else if upper.starts_with("DATA") {
                if say(&mut wire, "354 go ahead\r\n").await.is_err() {
                    return;
                }
                let Some(data) = read_data(&mut wire).await else {
                    return;
                };
                self.state().received.push(Received {
                    envelope_from: from.clone(),
                    envelope_to: to.clone(),
                    data,
                    private,
                });
                if next == Some(Next::LoseAnswer) {
                    return;
                }
                "250 2.0.0 queued\r\n".to_owned()
            } else if upper.starts_with("QUIT") {
                let _ = say(&mut wire, "221 bye\r\n").await;
                return;
            } else if upper.starts_with("RSET") || upper.starts_with("NOOP") {
                "250 OK\r\n".to_owned()
            } else {
                "500 5.5.1 unknown\r\n".to_owned()
            };
            if say(&mut wire, &answer).await.is_err() {
                return;
            }
        }
    }

    /// Takes a login of either method and gives back its user.
    async fn log_in(&self, wire: &mut BufReader<Box<dyn Wire>>, line: &str) -> Option<String> {
        use base64::Engine as _;
        let decode = |text: &str| {
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(text.trim())
                .unwrap_or_default();
            String::from_utf8_lossy(&bytes).into_owned()
        };
        let words: Vec<&str> = line.split_whitespace().collect();
        let method = words.get(1).map(|word| word.to_ascii_uppercase());
        match method.as_deref() {
            Some("PLAIN") => {
                let answer = if let Some(answer) = words.get(2) {
                    (*answer).to_owned()
                } else {
                    say(wire, "334 \r\n").await.ok()?;
                    hear(wire).await?
                };
                let plain = decode(&answer);
                plain.split('\0').nth(1).map(str::to_owned)
            }
            Some("LOGIN") => {
                let user = if let Some(user) = words.get(2) {
                    decode(user)
                } else {
                    say(wire, "334 VXNlcm5hbWU6\r\n").await.ok()?;
                    decode(&hear(wire).await?)
                };
                say(wire, "334 UGFzc3dvcmQ6\r\n").await.ok()?;
                hear(wire).await?;
                Some(user)
            }
            _ => None,
        }
    }
}

async fn say(wire: &mut BufReader<Box<dyn Wire>>, text: &str) -> std::io::Result<()> {
    wire.get_mut().write_all(text.as_bytes()).await?;
    wire.get_mut().flush().await
}

async fn hear(wire: &mut BufReader<Box<dyn Wire>>) -> Option<String> {
    let mut line = String::new();
    let read = wire.read_line(&mut line).await.ok()?;
    (read > 0).then(|| line.trim_end_matches(['\r', '\n']).to_owned())
}

async fn read_data(wire: &mut BufReader<Box<dyn Wire>>) -> Option<Vec<u8>> {
    let mut data = Vec::new();
    loop {
        let mut line = Vec::new();
        let read = wire.read_until(b'\n', &mut line).await.ok()?;
        if read == 0 {
            return None;
        }
        if line == b".\r\n" {
            return Some(data);
        }
        let unstuffed = line
            .strip_prefix(b".")
            .filter(|rest| rest.starts_with(b"."))
            .unwrap_or(&line);
        data.extend_from_slice(unstuffed);
    }
}

fn between(line: &str, open: char, close: char) -> String {
    let start = line.find(open).map_or(0, |at| at + 1);
    let end = line.rfind(close).unwrap_or(line.len());
    line.get(start..end).unwrap_or_default().to_owned()
}

#[expect(deprecated, reason = "the same library as in the client")]
fn provider() -> Arc<CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

fn config(shown: Shown) -> ServerConfig {
    let key = PrivateKeyDer::from(PrivatePkcs8KeyDer::from(shown.key.serialize_der()));
    ServerConfig::builder_with_provider(provider())
        .with_safe_default_protocol_versions()
        .expect("versions")
        .with_no_client_auth()
        .with_single_cert(vec![shown.certificate], key)
        .expect("a certificate")
}

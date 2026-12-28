// SPDX-License-Identifier: Apache-2.0
//! The played mail server behind sockets, with a certificate that a made-up authority signed.

use std::sync::Arc;

use ever_pinler_smtp_talk::testing::{Conversation, PlayedServer, Said, Then};
use rcgen::{BasicConstraints, CertificateParams, DnType, IsCa, Issuer, KeyPair};
use rustls::ServerConfig;
use rustls::crypto::CryptoProvider;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use tokio::io::{AsyncRead, AsyncReadExt as _, AsyncWrite, AsyncWriteExt as _};
use tokio::net::{TcpListener, TcpStream};
use tokio_rustls::TlsAcceptor;

/// Where the server stands and who vouches for it.
pub(crate) struct Served {
    pub(crate) port: u16,
    pub(crate) authority: CertificateDer<'static>,
}

/// Serves every connection until the test ends, with a certificate for this name.
pub(crate) async fn serve(server: PlayedServer, name: &str, is_encrypted: bool) -> Served {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port");
    let port = listener.local_addr().expect("an address").port();
    let (acceptor, authority) = certified(name);
    tokio::spawn(async move {
        while let Ok((wire, _)) = listener.accept().await {
            // One that does not open ends here, before its first word.
            if let Ok(talk) = server.begin(is_encrypted) {
                tokio::spawn(converse(wire, talk, acceptor.clone(), is_encrypted));
            }
        }
    });
    Served { port, authority }
}

/// One conversation. A client that does not believe the certificate ends it.
async fn converse(
    mut wire: TcpStream,
    mut talk: Conversation,
    acceptor: TlsAcceptor,
    is_encrypted: bool,
) {
    let mut begins = talk.greets();
    if !is_encrypted {
        if speak(&mut wire, &mut talk, begins).await != Then::Encrypts {
            return;
        }
        talk.is_encrypted_now();
        begins = Said {
            words: String::new(),
            then: Then::Listens,
        };
    }
    if let Ok(mut wire) = acceptor.accept(wire).await {
        speak(&mut wire, &mut talk, begins).await;
        // The client may be gone.
        let _ = wire.shutdown().await;
    }
}

/// Goes on until the line ends or is to be encrypted.
async fn speak(
    wire: &mut (impl AsyncRead + AsyncWrite + Unpin),
    talk: &mut Conversation,
    begins: Said,
) -> Then {
    let mut said = begins;
    let mut heard = [0; 1024];
    loop {
        let is_told = wire.write_all(said.words.as_bytes()).await.is_ok();
        if !is_told || wire.flush().await.is_err() {
            return Then::Ends;
        }
        if said.then != Then::Listens {
            return said.then;
        }
        let Ok(count @ 1..) = wire.read(&mut heard).await else {
            return Then::Ends;
        };
        if talk.breaks() {
            return Then::Ends;
        }
        said = talk.hears(&heard[..count]);
    }
}

fn certified(name: &str) -> (TlsAcceptor, CertificateDer<'static>) {
    let mut own = CertificateParams::default();
    own.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    let common = "A made up authority of mail servers";
    own.distinguished_name.push(DnType::CommonName, common);
    let key = KeyPair::generate().expect("a key");
    let signed = own.self_signed(&key).expect("a certificate");
    let authority = signed.der().clone();
    let issuer = Issuer::new(own, key);

    let shown = CertificateParams::new([name.to_owned()]).expect("a name");
    let key = KeyPair::generate().expect("a key");
    let signed = shown.signed_by(&key, &issuer).expect("a certificate");
    let key = PrivateKeyDer::from(PrivatePkcs8KeyDer::from(key.serialize_der()));
    let config = ServerConfig::builder_with_provider(provider())
        .with_safe_default_protocol_versions()
        .expect("versions")
        .with_no_client_auth()
        .with_single_cert(vec![signed.der().clone()], key)
        .expect("a certificate");
    (TlsAcceptor::from(Arc::new(config)), authority)
}

#[expect(deprecated, reason = "the same library as in the client")]
fn provider() -> Arc<CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

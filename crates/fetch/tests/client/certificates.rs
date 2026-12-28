// SPDX-License-Identifier: Apache-2.0
//! Which servers are believed to be who they say they are.

use std::sync::Arc;

use ever_pinler_fetch::{FetchSettings, Outbound as _, Reason};
use rcgen::{BasicConstraints, CertificateParams, DnType, IsCa, Issuer, KeyPair, date_time_ymd};
use rustls::ServerConfig;
use rustls::crypto::CryptoProvider;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use tokio::io::AsyncWriteExt as _;
use tokio::net::TcpListener;
use tokio_rustls::TlsAcceptor;

use crate::support::{Names, SETTINGS, client, get, listen, read_request, serve_at};

/// What a server shows, and the authority a client may trust.
pub(crate) struct Shown {
    chain: Vec<CertificateDer<'static>>,
    key: KeyPair,
    pub(crate) authority: CertificateDer<'static>,
}

fn authority() -> (CertificateDer<'static>, Issuer<'static, KeyPair>) {
    let mut own = CertificateParams::default();
    own.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    own.distinguished_name
        .push(DnType::CommonName, "A made up authority");
    let key = KeyPair::generate().expect("a key");
    let certificate = own.self_signed(&key).expect("a certificate");
    (certificate.der().clone(), Issuer::new(own, key))
}

pub(crate) fn shown(name: &str, change: impl FnOnce(&mut CertificateParams)) -> Shown {
    let (authority, issuer) = authority();
    let mut own = CertificateParams::new([name.to_owned()]).expect("a name");
    own.distinguished_name.push(DnType::CommonName, name);
    change(&mut own);
    let key = KeyPair::generate().expect("a key");
    let certificate = own.signed_by(&key, &issuer).expect("a certificate");
    Shown {
        chain: vec![certificate.der().clone()],
        key,
        authority,
    }
}

pub(crate) fn signed_by_itself() -> Shown {
    let own = CertificateParams::new(["www.shop.test".to_owned()]).expect("a name");
    let key = KeyPair::generate().expect("a key");
    let certificate = own.self_signed(&key).expect("a certificate");
    Shown {
        chain: vec![certificate.der().clone()],
        key,
        authority: authority().0,
    }
}

/// What `openssl req -x509` makes: a certificate that signed itself and is marked as an authority. The client may trust
/// exactly this one.
fn marked_as_authority(change: impl FnOnce(&mut CertificateParams)) -> Shown {
    let mut own = CertificateParams::new(["www.shop.test".to_owned()]).expect("a name");
    own.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    own.distinguished_name
        .push(DnType::CommonName, "www.shop.test");
    change(&mut own);
    let key = KeyPair::generate().expect("a key");
    let certificate = own.self_signed(&key).expect("a certificate");
    Shown {
        chain: vec![certificate.der().clone()],
        key,
        authority: certificate.der().clone(),
    }
}

#[expect(deprecated, reason = "the same library as in the client")]
fn provider() -> Arc<CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

/// Takes encrypted connections with this certificate.
pub(crate) fn acceptor(shown: Shown) -> TlsAcceptor {
    let key = PrivateKeyDer::from(PrivatePkcs8KeyDer::from(shown.key.serialize_der()));
    let config = ServerConfig::builder_with_provider(provider())
        .with_safe_default_protocol_versions()
        .expect("versions")
        .with_no_client_auth()
        .with_single_cert(shown.chain, key)
        .expect("a certificate");
    TlsAcceptor::from(Arc::new(config))
}

/// Such a server. It ends without saying goodbye, as many do.
pub(crate) fn answer_as(shown: Shown, listener: TcpListener) {
    let acceptor = acceptor(shown);
    serve_at(listener, move |wire| async move {
        let accepted = acceptor.accept(wire).await;
        let Ok(mut wire) = accepted else {
            return;
        };
        read_request(&mut wire).await;
        let answer = b"HTTP/1.1 200 OK\r\n\r\nto the end";
        wire.write_all(answer).await.expect("an open connection");
        wire.flush().await.expect("an open connection");
        let (mut bare, _) = wire.into_inner();
        bare.shutdown().await.expect("an open connection");
    });
}

/// Asks such a server, with or without trust in its authority.
async fn ask(shown: Shown, trusted: bool) -> Result<String, Reason> {
    let (listener, port) = listen().await;
    let authority = shown.authority.clone();
    answer_as(shown, listener);
    let site = format!("www.shop.test=127.0.0.1:{port}");
    let settings = FetchSettings {
        certificates: trusted.then_some(authority).into_iter().collect(),
        test_hosts: Some(site.parse().expect("a site")),
        ..SETTINGS
    };
    let client = client(settings, Names::of(&[]));
    let found = client.send(get("https://www.shop.test/")).await;
    found
        .map(|found| found.text().into_owned())
        .map_err(|error| error.reason)
}

#[tokio::test]
async fn a_server_is_believed_with_a_certificate_from_a_trusted_authority() {
    for name in ["www.shop.test", "*.shop.test"] {
        let found = ask(shown(name, |_| ()), true).await;
        assert_eq!(found.as_deref(), Ok("to the end"), "{name}");
    }
}

#[tokio::test]
async fn an_authority_that_is_itself_the_server_is_believed_only_from_the_operators_list() {
    let known = ask(marked_as_authority(|_| ()), true).await;
    assert_eq!(known.as_deref(), Ok("to the end"));

    let unknown = marked_as_authority(|_| ());
    let mut other_of_that_name = marked_as_authority(|_| ());
    other_of_that_name.authority = marked_as_authority(|_| ()).authority;
    let expired = marked_as_authority(|own| {
        own.not_before = date_time_ymd(2020, 1, 1);
        own.not_after = date_time_ymd(2021, 1, 1);
    });
    let for_another = marked_as_authority(|own| {
        let blog = CertificateParams::new(["blog.test".to_owned()]).expect("a name");
        own.subject_alt_names = blog.subject_alt_names;
    });
    for (what, shown, trusted, reason) in [
        ("unknown", unknown, false, Reason::CertificateSelfSigned),
        (
            "another key under the same name",
            other_of_that_name,
            true,
            Reason::CertificateSelfSigned,
        ),
        ("expired", expired, true, Reason::CertificateExpired),
        (
            "another name",
            for_another,
            true,
            Reason::CertificateForAnotherName,
        ),
    ] {
        assert_eq!(ask(shown, trusted).await, Err(reason), "{what}");
    }
}

#[tokio::test]
async fn a_server_that_is_not_believed_is_told_why() {
    let expired = shown("www.shop.test", |own| {
        own.not_before = date_time_ymd(2020, 1, 1);
        own.not_after = date_time_ymd(2021, 1, 1);
    });
    let not_yet = shown("www.shop.test", |own| {
        own.not_before = date_time_ymd(2999, 1, 1);
    });
    let other = shown("blog.test", |_| ());
    let unknown = shown("www.shop.test", |_| ());
    let mut with_its_authority = shown("www.shop.test", |_| ());
    let authority = with_its_authority.authority.clone();
    with_its_authority.chain.push(authority);
    for (what, shown, trusted, reason) in [
        ("expired", expired, true, Reason::CertificateExpired),
        (
            "not yet valid",
            not_yet,
            true,
            Reason::CertificateNotVerified,
        ),
        (
            "another name",
            other,
            true,
            Reason::CertificateForAnotherName,
        ),
        (
            "nobody known",
            unknown,
            false,
            Reason::CertificateNotVerified,
        ),
        (
            "an own authority",
            with_its_authority,
            false,
            Reason::CertificateSelfSigned,
        ),
        (
            "itself",
            signed_by_itself(),
            false,
            Reason::CertificateSelfSigned,
        ),
    ] {
        assert_eq!(ask(shown, trusted).await, Err(reason), "{what}");
    }
}

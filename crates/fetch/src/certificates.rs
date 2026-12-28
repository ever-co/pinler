// SPDX-License-Identifier: Apache-2.0
//! Whether a server is the one its name says, and if not, why, in words its owner can act on.

use std::sync::Arc;

use ever_pinler_plugin_api::outbound::Reason;
use rustls::client::WebPkiServerVerifier;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{CryptoProvider, ring};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{
    CertificateError, ClientConfig, DigitallySignedStruct, Error, OtherError, RootCertStore,
    SignatureScheme,
};
use webpki::EndEntityCert;

/// Why the certificates an operator named cannot be used.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("the trusted certificates cannot be used: {0}")]
pub struct CertificatesError(String);

/// The settings of encrypted connections: the public authorities and the certificates of the operator.
pub(crate) fn client_config(
    own: &[CertificateDer<'static>],
) -> Result<Arc<ClientConfig>, CertificatesError> {
    let wrong = |error: &dyn std::fmt::Display| CertificatesError(error.to_string());
    let mut trusted = RootCertStore {
        roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
    };
    for certificate in own {
        let added = trusted.add(certificate.clone());
        added.map_err(|error| wrong(&error))?;
    }
    let provider = provider();
    let verifier = Verifier::new(trusted, own, provider.clone()).map_err(|error| wrong(&error))?;
    let config = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|error| wrong(&error))?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(verifier))
        .with_no_client_auth();
    Ok(Arc::new(config))
}

/// The one library for encryption in the program: connections to the database use it too.
#[expect(
    deprecated,
    reason = "the other library needs a C toolchain on every platform Pinler is built for"
)]
fn provider() -> Arc<CryptoProvider> {
    Arc::new(ring::default_provider())
}

/// Why a server is not trusted. None: the connection failed over something else.
pub(crate) fn reason(error: &Error) -> Option<Reason> {
    let Error::InvalidCertificate(error) = error else {
        return None;
    };
    Some(match error {
        CertificateError::Expired | CertificateError::ExpiredContext { .. } => {
            Reason::CertificateExpired
        }
        CertificateError::NotValidForName | CertificateError::NotValidForNameContext { .. } => {
            Reason::CertificateForAnotherName
        }
        CertificateError::Other(OtherError(error)) if error.is::<SelfSigned>() => {
            Reason::CertificateSelfSigned
        }
        _ => Reason::CertificateNotVerified,
    })
}

/// A certificate that nobody but its own server vouches for.
#[derive(Debug, Clone, Copy, thiserror::Error)]
#[error("the certificate is signed by itself")]
struct SelfSigned;

/// The usual checks. It refuses what they refuse and gives a refusal a better name. One certificate is believed beyond
/// them, see [`known_to_operator`].
#[derive(Debug)]
struct Verifier {
    usual: Arc<WebPkiServerVerifier>,
    /// The certificates the operator named.
    of_operator: Vec<CertificateDer<'static>>,
}

impl Verifier {
    fn new(
        trusted: RootCertStore,
        of_operator: &[CertificateDer<'static>],
        provider: Arc<CryptoProvider>,
    ) -> Result<Self, rustls::client::VerifierBuilderError> {
        let usual = WebPkiServerVerifier::builder_with_provider(Arc::new(trusted), provider);
        Ok(Self {
            usual: usual.build()?,
            of_operator: of_operator.to_vec(),
        })
    }

    fn is_of_operator(&self, own: &CertificateDer<'_>) -> bool {
        let mut listed = self.of_operator.iter();
        listed.any(|one| one.as_ref() == own.as_ref())
    }
}

/// Many a server inside a company shows a certificate it signed itself and that is marked as an authority. The usual
/// checks look at the days of a certificate and then refuse that mark on a server. Where the operator named exactly
/// this certificate, only its name is left to check.
fn known_to_operator(
    own: &CertificateDer<'_>,
    name: &ServerName<'_>,
    refusal: Error,
) -> Result<ServerCertVerified, Error> {
    if !is_over_its_mark(&refusal) {
        return Err(refusal);
    }
    let read = EndEntityCert::try_from(own).map_err(|_| CertificateError::BadEncoding)?;
    read.verify_is_valid_for_subject_name(name)
        .map_err(|_| CertificateError::NotValidForName)?;
    Ok(ServerCertVerified::assertion())
}

/// Whether a certificate was refused because it is marked as an authority, and not as one of a server.
fn is_over_its_mark(refusal: &Error) -> bool {
    let Error::InvalidCertificate(CertificateError::Other(OtherError(error))) = refusal else {
        return false;
    };
    let error = error.downcast_ref::<webpki::Error>();
    matches!(error, Some(webpki::Error::CaUsedAsEndEntity))
}

impl ServerCertVerifier for Verifier {
    fn verify_server_cert(
        &self,
        own: &CertificateDer<'_>,
        others: &[CertificateDer<'_>],
        name: &ServerName<'_>,
        ocsp: &[u8],
        now: UnixTime,
    ) -> Result<ServerCertVerified, Error> {
        let checked = self.usual.verify_server_cert(own, others, name, ocsp, now);
        checked.or_else(|refusal| {
            if self.is_of_operator(own) {
                return known_to_operator(own, name, refusal);
            }
            Err(named(refusal, own, others))
        })
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        own: &CertificateDer<'_>,
        signed: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        self.usual.verify_tls12_signature(message, own, signed)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        own: &CertificateDer<'_>,
        signed: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        self.usual.verify_tls13_signature(message, own, signed)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.usual.supported_verify_schemes()
    }
}

/// A certificate that signed itself is mostly also out of date or no certificate for a server, and that it signed itself
/// is what its owner has to know. One further up counts where the authority is unknown.
fn named(error: Error, own: &CertificateDer<'_>, others: &[CertificateDer<'_>]) -> Error {
    let Error::InvalidCertificate(problem) = &error else {
        return error;
    };
    let says_itself = match problem {
        CertificateError::NotValidForName | CertificateError::NotValidForNameContext { .. } => {
            false
        }
        CertificateError::UnknownIssuer => is_self_signed(own) || others.iter().any(is_self_signed),
        _ => is_self_signed(own),
    };
    if says_itself {
        return CertificateError::Other(OtherError(Arc::new(SelfSigned))).into();
    }
    error
}

fn is_self_signed(certificate: &CertificateDer<'_>) -> bool {
    let read = EndEntityCert::try_from(certificate);
    read.is_ok_and(|read| read.issuer() == read.subject())
}

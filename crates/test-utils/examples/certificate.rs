// SPDX-License-Identifier: Apache-2.0
//! A certificate for the made-up sites of a test that is not written in Rust: `certificate shop.test '*.example.org'`.
//!
//! It prints one line of JSON: the certificate for these names, its key, and the authority that signed it. Nobody trusts
//! that authority before the test says so, and its own key is thrown away here, so it never signs anything else.
#![expect(
    clippy::print_stdout,
    reason = "the caller reads the certificate there"
)]

use rcgen::{BasicConstraints, CertificateParams, DnType, IsCa, Issuer, KeyPair};

fn main() -> Result<(), rcgen::Error> {
    let mut of_authority = CertificateParams::default();
    of_authority.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    of_authority
        .distinguished_name
        .push(DnType::CommonName, "A made-up authority of a test");
    let authority_key = KeyPair::generate()?;
    let authority = of_authority.self_signed(&authority_key)?;
    let issuer = Issuer::new(of_authority, authority_key);

    let names: Vec<String> = std::env::args().skip(1).collect();
    let key = KeyPair::generate()?;
    let certificate = CertificateParams::new(names)?.signed_by(&key, &issuer)?;
    let made = serde_json::json!({
        "authority": authority.pem(),
        "certificate": certificate.pem(),
        "key": key.serialize_pem(),
    });
    println!("{made}");
    Ok(())
}

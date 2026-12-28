// SPDX-License-Identifier: Apache-2.0
//! The sum several services sign with.

use hmac::{Hmac, KeyInit as _, Mac as _};
use sha2::Sha256;

/// HMAC-SHA256 over these parts, one after the other. None for a secret nothing can be signed with.
#[must_use]
pub fn hmac_sha256(secret: &[u8], parts: &[&[u8]]) -> Option<[u8; 32]> {
    if secret.is_empty() {
        return None;
    }
    let mut mac = Hmac::<Sha256>::new_from_slice(secret).ok()?;
    for part in parts {
        mac.update(part);
    }
    Some(mac.finalize().into_bytes().into())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Case 2 of RFC 4231.
    #[test]
    fn the_sum_is_the_one_of_the_standard() {
        let sum = hmac_sha256(b"Jefe", &[b"what do ya want ", b"for nothing?"]).expect("a sum");
        let beginning = [0x5b, 0xdc, 0xc1, 0x46, 0xbf, 0x60, 0x75, 0x4e];
        assert_eq!(sum[..8], beginning);
        assert_eq!(sum[28..], [0x64, 0xec, 0x38, 0x43]);
        assert_eq!(hmac_sha256(b"", &[b"anything"]), None);
    }
}

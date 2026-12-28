// SPDX-License-Identifier: Apache-2.0
//! An id made of a name. What a repeated request would make again has the same id, so it is found and not made twice.

use sha1::{Digest as _, Sha1};
use uuid::{Builder, Uuid};

/// A version 5 id under the project, as the old app made the ids of the checks it kept from a finding.
pub(crate) fn named_id(project: Uuid, name: &str) -> Uuid {
    let hash = Sha1::new()
        .chain_update(project.as_bytes())
        .chain_update(name.as_bytes())
        .finalize();
    let mut bytes = [0_u8; 16];
    bytes.copy_from_slice(&hash[..16]);
    Builder::from_sha1_bytes(bytes).into_uuid()
}

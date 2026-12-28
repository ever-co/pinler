// SPDX-License-Identifier: Apache-2.0
//! Texts nobody can guess.

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;

use crate::answer::{ApiError, ApiResult};

/// `BYTES` random bytes from the system, as a text that can stand in an address, a header and a cookie.
pub fn random_text<const BYTES: usize>() -> ApiResult<String> {
    let mut bytes = [0_u8; BYTES];
    getrandom::fill(&mut bytes).map_err(ApiError::internal)?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

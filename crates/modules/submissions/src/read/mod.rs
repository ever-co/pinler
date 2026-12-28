// SPDX-License-Identifier: Apache-2.0
//! What preparing and checking an entry read outside Pinler: pages of a destination's own site and the bylines of news
//! articles. Every read is a GET through the guarded client of the host.

pub(crate) mod byline;
pub(crate) mod pages;

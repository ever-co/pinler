// SPDX-License-Identifier: Apache-2.0
//! Reading a page of a destination for what it says of a product. A method names this contract in its manifest when it
//! needs it. The module `submissions` answers it: it reads the page on the destination's own site alone, through the
//! guarded client, with a limit on its size and its time.

use ever_pinler_core::contract;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::ListingPage;

/// A page to read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PageAsked {
    /// Its address.
    pub url: String,
    /// The destination's own site. A page anywhere else is not read.
    pub site: String,
    /// The words that name the product: its name and its addresses.
    pub terms: Vec<String>,
    /// The addresses of the product a link may lead to. With none, the page is not read for links.
    pub addresses: Vec<String>,
}

contract! {
    /// The pages of the destination a call is about.
    pub trait DestinationPages = "destination.pages" @ 1, Service {
        /// What the page says of the product. A page that is gone or cannot be read is an answer too.
        fn read(PageAsked) -> ListingPage as "read", resend Safe;
    }
}

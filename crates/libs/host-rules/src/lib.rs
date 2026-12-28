// SPDX-License-Identifier: Apache-2.0
//! The host of a site, what belongs to a site, one address per page, and the hosts many products share.
//!
//! The product compares hosts in several places, and not all of them treat `www.`, `http` and a closing dot alike. Each
//! function here stands for one of those places and answers as the old one did; `tests/golden/host-rules` proves it. New
//! code that only needs "the host of this site" takes [`site_host`], and "is this page part of it" takes [`on_site`].

pub mod competitor;
pub mod listing;
pub mod page;
pub mod site;

pub use competitor::{competitor_host, unique_competitors};
pub use listing::{InvalidAddress, SHARED_HOSTS, points_at, website_address};
pub use page::{PageAddress, imported_address, is_site_address, page_address, site_address};
pub use site::{
    ProjectHostError, bare_host, belongs_to_site, blocked_by, is_host_name, is_public_host,
    on_site, project_host, site_host,
};

// SPDX-License-Identifier: Apache-2.0
//! The site of a project as the operations take and answer it.

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::ToSchema;

use super::present;
use crate::site::key_location;
use crate::tables::site;

/// What changes about the site. A member left out keeps its value.
#[expect(
    clippy::option_option,
    reason = "a member left out stays as it is, and null clears it"
)]
#[derive(Debug, Clone, Default, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = ContentSiteInput)]
pub(crate) struct SiteInput {
    /// The address of an article on the project's domain, with {slug} where its slug goes. Null or an empty text clears
    /// it.
    #[serde(default, deserialize_with = "present")]
    #[schema(
        value_type = Option<String>,
        max_length = 2048,
        extensions(("x-trim" = json!(true)), ("x-blank-is-null" = json!(true)))
    )]
    pub(crate) article_address: Option<Option<String>>,
    /// Whether search engines that take part in IndexNow hear of each published address.
    #[schema(nullable = false)]
    pub(crate) index_now: Option<bool>,
}

/// Where the site shows its articles, and the key it shows to search engines.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = ContentSite)]
pub(crate) struct SiteView {
    /// Null while nobody said where articles live.
    #[schema(required = true)]
    article_address: Option<String>,
    index_now: bool,
    /// The key of this site. Null until IndexNow is first turned on.
    #[schema(required = true)]
    index_now_key: Option<String>,
    /// Where the site has to show the key as a text file.
    #[schema(required = true, format = Uri)]
    key_location: Option<String>,
    #[serde(with = "ever_pinler_core::moment::option")]
    #[schema(required = true)]
    updated_at: Option<OffsetDateTime>,
}

impl SiteView {
    /// The site as it is kept, or the empty one of a project that saved none.
    pub(crate) fn of(site: Option<site::Model>) -> Self {
        site.map_or_default(|site| Self {
            key_location: key_location(&site),
            article_address: site.article_address,
            index_now: site.index_now,
            index_now_key: site.index_now_key,
            updated_at: Some(site.updated_at),
        })
    }
}

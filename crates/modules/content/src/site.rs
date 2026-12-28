// SPDX-License-Identifier: Apache-2.0
//! Where the articles of a project live on its site, and the key the site shows to search engines.

use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_host_rules::belongs_to_site;
use ever_pinler_projects_api::ProjectId;
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::OnConflict;
use time::OffsetDateTime;
use url::Url;

use crate::tables::site;

/// Where the slug of an article goes in the address.
const SLUG: &str = "{slug}";
/// Stands for a slug while an address is checked.
const SAMPLE: &str = "pinler-sample-slug";
/// Saves that keep meeting another one give up after so many.
const TRIES: usize = 5;

const ONE_SLUG: &str = "Put {slug} once in the address, where the article slug goes.";
const WHOLE_ADDRESS: &str = "Enter the full address, starting with https://.";
const WEB_ADDRESS: &str = "The address must start with https:// or http://.";
const NO_EXTRAS: &str = "Leave the port, user name and password out of the address.";
const NO_FRAGMENT: &str = "Leave the part after # out of the address.";
const SLUG_IN_PATH: &str = "Put {slug} in the path of the address.";
const NEEDS_ADDRESS: &str =
    "IndexNow needs the article address. Set the address first, or turn IndexNow off.";

/// What somebody changes about the site. A part left out keeps its value.
#[expect(
    clippy::option_option,
    reason = "a part left out keeps its value, and none clears it"
)]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct SiteChange {
    /// An address that was checked, or none to clear it.
    pub(crate) address: Option<Option<String>>,
    pub(crate) index_now: Option<bool>,
}

/// Why the site was not saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NotSaved {
    /// What it says does not fit together. The sentence is for the person.
    Unfit(&'static str),
    /// Others kept saving all the while.
    Busy,
}

/// Reads the address of the articles, in the form it is kept: every site and search engine then reads the same host and
/// path. `domain` is the one of the project.
pub(crate) fn checked_address(written: &str, domain: &str) -> Result<String, String> {
    if written.matches(SLUG).count() != 1 {
        return Err(ONE_SLUG.to_owned());
    }
    let url = Url::parse(&written.replace(SLUG, SAMPLE)).map_err(|_| WHOLE_ADDRESS.to_owned())?;
    if !matches!(url.scheme(), "https" | "http") {
        return Err(WEB_ADDRESS.to_owned());
    }
    let host = url.host_str().unwrap_or_default();
    if !belongs_to_site(host, &domain.to_lowercase()) {
        return Err(format!(
            "Use an address on {domain}, the domain of this project."
        ));
    }
    let signs_in =
        !url.username().is_empty() || url.password().is_some_and(|word| !word.is_empty());
    if url.port().is_some() || signs_in {
        return Err(NO_EXTRAS.to_owned());
    }
    if url.fragment().is_some_and(|after| !after.is_empty()) {
        return Err(NO_FRAGMENT.to_owned());
    }
    let of = |text: &str| text.matches(SAMPLE).count();
    let in_path = of(url.path()) + of(url.query().unwrap_or_default());
    if host.contains(SAMPLE) || in_path != 1 {
        return Err(SLUG_IN_PATH.to_owned());
    }
    Ok(url.as_str().replace(SAMPLE, SLUG))
}

/// The address of an article on the site. None while the project has not said where articles live.
pub(crate) fn article_url(site: Option<&site::Model>, slug: &str) -> Option<String> {
    let address = site?.article_address.as_deref()?;
    Some(address.replace(SLUG, slug))
}

/// Where the site shows the key: at the root of the host the articles live on, where search engines look.
pub(crate) fn key_location(site: &site::Model) -> Option<String> {
    let key = site.index_now_key.as_deref()?;
    let address = article_url(Some(site), SAMPLE)?;
    let file = Url::parse(&address).ok()?.join(&format!("/{key}.txt"));
    file.ok().map(String::from)
}

/// The site of a project, once somebody saved it.
pub(crate) async fn find(
    txn: &TenantTxn,
    project: ProjectId,
) -> Result<Option<site::Model>, DbErr> {
    let of_workspace = site::Column::WorkspaceId.eq(txn.scope().workspace().uuid());
    let found = site::Entity::find_by_id(project.uuid()).filter(of_workspace);
    found.one(txn.conn()).await
}

/// Saves a change of the site. `key` is the key it gets when IndexNow is turned on for the first time. Two saves may
/// race: the later one changes what the earlier one kept.
pub(crate) async fn save(
    txn: &TenantTxn,
    project: ProjectId,
    change: &SiteChange,
    key: &str,
    now: OffsetDateTime,
) -> Result<Result<site::Model, NotSaved>, DbErr> {
    for _ in 0..TRIES {
        let current = find(txn, project).await?;
        let next = match changed(current.as_ref(), change, key) {
            Ok(next) => next,
            Err(sentence) => return Ok(Err(NotSaved::Unfit(sentence))),
        };
        let is_kept = match &current {
            Some(current) => update(txn, current, next, now).await?,
            None => insert(txn, project, next, now).await?,
        };
        if is_kept && let Some(saved) = find(txn, project).await? {
            return Ok(Ok(saved));
        }
    }
    Ok(Err(NotSaved::Busy))
}

fn changed(
    current: Option<&site::Model>,
    change: &SiteChange,
    key: &str,
) -> Result<site::ActiveModel, &'static str> {
    let address = change.address.clone();
    let address = address.unwrap_or_else(|| current?.article_address.clone());
    let index_now = change.index_now;
    let index_now = index_now.unwrap_or_else(|| current.is_some_and(|site| site.index_now));
    if index_now && address.is_none() {
        return Err(NEEDS_ADDRESS);
    }
    let kept = current.and_then(|site| site.index_now_key.clone());
    let kept = kept.or_else(|| index_now.then(|| key.to_owned()));
    Ok(site::ActiveModel {
        article_address: Set(address),
        index_now: Set(index_now),
        index_now_key: Set(kept),
        ..Default::default()
    })
}

/// Whether this save made the row. Another first save may have been faster.
async fn insert(
    txn: &TenantTxn,
    project: ProjectId,
    mut row: site::ActiveModel,
    now: OffsetDateTime,
) -> Result<bool, DbErr> {
    row.project_id = Set(project.uuid());
    row.workspace_id = Set(txn.scope().workspace().uuid());
    row.revision = Set(1);
    row.created_at = Set(now);
    row.updated_at = Set(now);
    let keep_the_other = OnConflict::column(site::Column::ProjectId)
        .do_nothing()
        .to_owned();
    let insert = site::Entity::insert(row).on_conflict(keep_the_other);
    Ok(insert.exec_without_returning(txn.conn()).await? == 1)
}

/// Whether the site still had the revision this save read.
async fn update(
    txn: &TenantTxn,
    current: &site::Model,
    mut row: site::ActiveModel,
    now: OffsetDateTime,
) -> Result<bool, DbErr> {
    row.revision = Set(current.revision.saturating_add(1));
    row.updated_at = Set(now);
    let update = site::Entity::update_many()
        .set(row)
        .filter(site::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(site::Column::ProjectId.eq(current.project_id))
        .filter(site::Column::Revision.eq(current.revision));
    Ok(update.exec(txn.conn()).await?.rows_affected == 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOMAIN: &str = "slotwise.example.com";

    #[test]
    fn an_address_is_kept_as_the_check_read_it() {
        for (written, kept) in [
            (
                "https://www.slotwise.example.com/blog/{slug}",
                "https://www.slotwise.example.com/blog/{slug}",
            ),
            (
                "https://slotwise.example.com/articles?slug={slug}",
                "https://slotwise.example.com/articles?slug={slug}",
            ),
            (
                r"https://slotwise.example.com\@elsewhere.example.org/{slug}",
                "https://slotwise.example.com/@elsewhere.example.org/{slug}",
            ),
            (
                "HTTPS://Slotwise.Example.com:443/Blog/{slug}",
                "https://slotwise.example.com/Blog/{slug}",
            ),
        ] {
            assert_eq!(checked_address(written, DOMAIN), Ok(kept.to_owned()));
        }
    }

    #[test]
    fn an_address_off_the_site_or_with_anything_extra_is_refused() {
        let off_the_site = "Use an address on slotwise.example.com, the domain of this project.";
        for (written, sentence) in [
            ("https://slotwise.example.com/blog/", ONE_SLUG),
            ("https://slotwise.example.com/{slug}/{slug}", ONE_SLUG),
            ("blog/{slug}", WHOLE_ADDRESS),
            ("ftp://slotwise.example.com/{slug}", WEB_ADDRESS),
            ("https://elsewhere.example.org/blog/{slug}", off_the_site),
            ("https://badslotwise.example.com/{slug}", off_the_site),
            ("https://slotwise.example.com:8443/blog/{slug}", NO_EXTRAS),
            ("https://ada@slotwise.example.com/blog/{slug}", NO_EXTRAS),
            ("https://slotwise.example.com/blog#{slug}", NO_FRAGMENT),
            ("https://{slug}.slotwise.example.com/", SLUG_IN_PATH),
            (
                "https://{slug}.slotwise.example.com/pinler-sample-slug",
                SLUG_IN_PATH,
            ),
        ] {
            assert_eq!(
                checked_address(written, DOMAIN),
                Err(sentence.to_owned()),
                "{written}"
            );
        }
    }
}

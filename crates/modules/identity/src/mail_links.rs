// SPDX-License-Identifier: Apache-2.0
//! Signing in with a link in a mail. The link works once, for ten minutes; it opens an account for an address nobody
//! has, and proves the address of one that was not proven, which takes away a password somebody else may have set.

use axum::Json;
use axum::response::{IntoResponse as _, Response};
use ever_pinler_core::id::PersonId;
use ever_pinler_db::{DbErr, Txn};
use ever_pinler_http::ApiResult;
use ever_pinler_identity_api::sign_in_is_off;
use ever_pinler_module_api::ModuleContext;
use serde_json::{Map, Value};
use time::Duration;
use url::Url;

use crate::accounts::{self, Joining, NewLink};
use crate::answers::{found, with_cookies};
use crate::checks::Members;
use crate::cookies;
use crate::hand_over::hand_over;
use crate::links::{auth_address, here_or_refused};
use crate::mails::{self, Letter};
use crate::refusals::{mail_links_are_off, store_is_down};
use crate::sessions::{self, Client, Opening};
use crate::surface::Admitted;
use crate::tables::link::LinkWord;
use crate::views::DoneView;

/// How long a link that signs in works.
pub(crate) const SIGN_IN_LASTS: Duration = Duration::minutes(10);
/// Where the link sends the browser when the request named no address.
const HOME: &str = "/";

/// Mails a link that signs in. The answer is the same for an address nobody has, also when no mail can leave.
pub(crate) async fn ask(cx: &ModuleContext, admitted: &Admitted) -> ApiResult<Response> {
    if !admitted.settings.offer.methods.magic_link {
        return Err(mail_links_are_off().into());
    }
    let Some(keys) = admitted.settings.keys.as_ref() else {
        return Err(sign_in_is_off().into());
    };
    let body = Members::of_body(&admitted.body);
    let address = body.address("email")?;
    let return_to = body.optional_text("callbackURL")?.unwrap_or(HOME);
    let kept = accounts::kept_form(address);
    let txn = cx.db().plain_txn().await?;
    let person = accounts::by_address(&txn, &kept).await?;
    let made = NewLink {
        kind: LinkWord::SignIn,
        person: person.map(|person| person.id),
        address: &kept,
        return_to: Some(return_to.to_owned()),
        lasts: SIGN_IN_LASTS,
    };
    let token = accounts::make_link(&txn, cx, keys, made).await?;
    txn.commit().await?;
    let pairs = [("token", token.as_str()), ("callbackURL", return_to)];
    let link = auth_address(&admitted.public, "/magic-link/verify", &pairs);
    let sent = mails::send(cx, Letter::SignIn, &mail_form(address), &link).await;
    if sent.is_err() {
        return Err(store_is_down().into());
    }
    Ok(Json(DoneView::done()).into_response())
}

/// Signs in with the link of the mail, once.
pub(crate) async fn open(
    cx: &ModuleContext,
    admitted: &Admitted,
    query: &Map<String, Value>,
    client: &Client,
) -> ApiResult<Response> {
    if !admitted.settings.offer.methods.magic_link {
        return Err(mail_links_are_off().into());
    }
    let Some(keys) = admitted.settings.keys.as_ref() else {
        return Err(sign_in_is_off().into());
    };
    let query = Members::of_query(query);
    let token = query.text("token")?;
    let return_to = query.optional_text("callbackURL")?.unwrap_or(HOME);
    let target = here_or_refused(&admitted.public, return_to)?;
    let txn = cx.db().plain_txn().await?;
    let now = cx.now();
    let link = accounts::link_of(&txn, keys, LinkWord::SignIn, token).await?;
    let link = link.filter(|link| accounts::is_open(link, now));
    let Some(link) = link else {
        return Ok(found(refused(target).as_str()));
    };
    if !accounts::spend(&txn, &link, now).await? {
        return Ok(found(refused(target).as_str()));
    }
    let person = signed_in(&txn, cx, &link.email).await?;
    let sent = admitted.sent_session.as_deref();
    hand_over(&txn, cx, &admitted.settings, sent, person).await?;
    let opening = Opening {
        id: cx.ids().next(),
        person,
        remembered: true,
        now,
        client,
    };
    let opened = sessions::open(&txn, keys, opening).await?;
    txn.commit().await?;
    let cookies = cookies::of_session(&opened, admitted.settings.is_encrypted);
    Ok(with_cookies(cookies, found(target.as_str())))
}

/// The person of the address, made for an address nobody has. One that was not proven is proven now, and loses every
/// way in somebody else may have set up on it.
async fn signed_in(txn: &Txn, cx: &ModuleContext, address: &str) -> Result<PersonId, DbErr> {
    let person = accounts::by_address(txn, address).await?;
    let Some(person) = person else {
        let joining = Joining {
            name: "",
            address,
            proven: true,
            password: None,
        };
        let person = accounts::join(txn, cx, joining).await?;
        return Ok(PersonId(person.id));
    };
    let id = PersonId(person.id);
    let is_taken_back = !person.email_proven && accounts::prove(txn, id, cx.now()).await?;
    if is_taken_back {
        accounts::take_back(txn, id).await?;
    }
    Ok(id)
}

fn refused(mut target: Url) -> Url {
    target
        .query_pairs_mut()
        .append_pair("error", "INVALID_TOKEN");
    target
}

/// The address a mail goes to: as it was typed, with its domain in lower case.
fn mail_form(address: &str) -> String {
    let Some((name, domain)) = address.rsplit_once('@') else {
        return address.to_owned();
    };
    format!("{name}@{}", domain.to_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The recorded case "a new address asks for a link" (`identity/mail-link.json`).
    #[test]
    fn the_mail_goes_to_the_address_as_it_was_typed() {
        assert_eq!(
            mail_form("Marie.Link@Example.TEST"),
            "Marie.Link@example.test"
        );
    }

    /// The recorded cases "the link opens a new account" and "the same link a second time".
    #[test]
    fn the_link_leads_to_the_return_address_on_this_installation() {
        let public = Url::parse("http://localhost:4311").expect("an address");
        let target = here_or_refused(&public, "/projects?tab=1").expect("here");
        assert_eq!(target.as_str(), "http://localhost:4311/projects?tab=1");
        let refused = refused(target);
        assert_eq!(
            refused.as_str(),
            "http://localhost:4311/projects?tab=1&error=INVALID_TOKEN"
        );
        assert!(here_or_refused(&public, "https://other.example.test/").is_err());
    }
}

// SPDX-License-Identifier: Apache-2.0
//! Signing up with an address and a password, proving the address, signing in with the password, and choosing a new
//! one, with the answers and the mails the old server gave.

use axum::Json;
use axum::http::HeaderValue;
use axum::http::header::LOCATION;
use axum::response::Response;
use ever_pinler_auth::derive::DerivedKeys;
use ever_pinler_core::id::PersonId;
use ever_pinler_core::problem::Problem;
use ever_pinler_http::ApiResult;
use ever_pinler_identity_api::sign_in_is_off;
use ever_pinler_module_api::ModuleContext;
use serde_json::{Map, Value};
use url::Url;

use crate::accounts::{self, Joining, NewLink, PROOF_LASTS, RESET_LASTS};
use crate::answers::{found, with_cookies};
use crate::checks::{Members, is_address};
use crate::formats::{LONGEST_PASSWORD, SHORTEST_PASSWORD, password_length};
use crate::hand_over::hand_over;
use crate::hashing::{fits, hashed};
use crate::links::{auth_address, error_at, here_or_refused};
use crate::mails::{self, Letter};
use crate::refusals::{
    address_not_proven, no_address, password_is_long, password_is_short, passwords_are_off,
    registration_is_off, reset_link_is_spent, wrong_password,
};
use crate::sessions::{self, Client, Opening};
use crate::surface::{Admitted, is_here};
use crate::tables::link::LinkWord;
use crate::tables::person;
use crate::views::{
    DoneView, PasswordSignInView, PersonView, RegistrationView, ResetRequestedView,
};
use crate::{cookies, refusals};

/// Where a proof sends the browser when the sign-up named no address.
const HOME: &str = "/";
/// The page of the app that sets a new password with the token of a link.
const NEW_PASSWORD_PAGE: &str = "/reset-password";
/// The return address of a link the server itself made for whoever just proved their address. A link of a mail has one.
const MADE_HERE: Option<String> = None;

/// Opens an account and mails the link that proves its address. An address that has an account already gets the same
/// answer, after the same hash; when it is not proven yet, a new link goes out (see `sign_up_again`).
pub(crate) async fn sign_up(
    cx: &ModuleContext,
    admitted: &Admitted,
) -> ApiResult<RegistrationView> {
    if !admitted.settings.offer.methods.email_password {
        return Err(registration_is_off().into());
    }
    let keys = keys_of(admitted)?;
    let body = Members::of_body(&admitted.body);
    let name = body.text("name")?;
    let address = body.address("email")?;
    let password = body.text("password")?;
    let return_to = body.optional_text("callbackURL")?.unwrap_or(HOME);
    fits_the_rule(password, true)?;
    let address = accounts::kept_form(address);
    let hash = hashed(password.to_owned()).await?;
    let txn = cx.db().plain_txn().await?;
    if let Some(person) = accounts::by_address(&txn, &address).await? {
        if !person.email_proven {
            let token = sign_up_again(cx, keys, &txn, &person, return_to).await?;
            txn.commit().await?;
            mail_proof(cx, admitted, address.clone(), &token, return_to);
        }
        let made_up = PersonView::made_up(cx.ids().next(), name, &address, cx.now());
        return Ok(RegistrationView::of(made_up));
    }
    let joining = Joining {
        name,
        address: &address,
        proven: false,
        password: Some(hash),
    };
    let person = accounts::join(&txn, cx, joining).await?;
    let token = proof_link(cx, keys, &txn, &person, return_to).await?;
    txn.commit().await?;
    mail_proof(cx, admitted, address, &token, return_to);
    Ok(RegistrationView::of(PersonView::of(&person)))
}

/// A second sign-up of an address that is not proven: the first one may not have come from the owner of the mailbox,
/// so no password of any sign-up stays and only the newest link works. Whoever opens it chooses a password then.
async fn sign_up_again(
    cx: &ModuleContext,
    keys: &DerivedKeys,
    txn: &ever_pinler_db::Txn,
    person: &person::Model,
    return_to: &str,
) -> Result<String, ever_pinler_db::DbErr> {
    let id = PersonId(person.id);
    accounts::forget_password(txn, id).await?;
    accounts::forget_links(txn, id, LinkWord::Proof).await?;
    proof_link(cx, keys, txn, person, return_to).await
}

/// Signs in with a password. A person whose address is not proven gets the link to prove it again.
pub(crate) async fn sign_in(
    cx: &ModuleContext,
    admitted: &Admitted,
    client: &Client,
) -> ApiResult<Response> {
    if !admitted.settings.offer.methods.email_password {
        return Err(passwords_are_off().into());
    }
    let keys = keys_of(admitted)?;
    let body = Members::of_body(&admitted.body);
    let address = body.text("email")?;
    let password = body.text("password")?;
    let return_to = body.optional_text("callbackURL")?;
    let remembered = body.optional_flag("rememberMe")?.unwrap_or(true);
    if !is_address(address) {
        return Err(no_address().into());
    }
    fits_the_rule(password, false)?;
    let txn = cx.db().plain_txn().await?;
    let person = accounts::by_address(&txn, &accounts::kept_form(address)).await?;
    let stored = match &person {
        Some(person) => accounts::password_of(&txn, person.id).await?,
        None => None,
    };
    let person = person.filter(|_| stored.is_some());
    if !fits(password.to_owned(), stored).await? {
        return Err(wrong_password().into());
    }
    let Some(person) = person else {
        return Err(wrong_password().into());
    };
    if !person.email_proven {
        let return_to = return_to.unwrap_or(HOME);
        let token = proof_link(cx, keys, &txn, &person, return_to).await?;
        txn.commit().await?;
        let address = person.email.unwrap_or_default();
        mail_proof(cx, admitted, address, &token, return_to);
        return Err(address_not_proven().into());
    }
    let id = PersonId(person.id);
    let sent = admitted.sent_session.as_deref();
    hand_over(&txn, cx, &admitted.settings, sent, id).await?;
    let opening = Opening {
        id: cx.ids().next(),
        person: id,
        remembered,
        now: cx.now(),
        client,
    };
    let opened = sessions::open(&txn, keys, opening).await?;
    txn.commit().await?;
    let cookies = cookies::of_session(&opened, admitted.settings.is_encrypted);
    let return_to = return_to.map(str::to_owned);
    let location = return_to.clone();
    let view = PasswordSignInView::of(opened.token, return_to, &person);
    let mut answer = with_cookies(cookies, Json(view));
    if let Some(location) = location.and_then(|location| HeaderValue::try_from(location).ok()) {
        answer.headers_mut().insert(LOCATION, location);
    }
    Ok(answer)
}

/// Proves an address with the link of its mail, and signs the person in the first time. A person without a password,
/// whose address had more than one sign-up, goes on to choose one.
pub(crate) async fn prove(
    cx: &ModuleContext,
    admitted: &Admitted,
    query: &Map<String, Value>,
    client: &Client,
) -> ApiResult<Response> {
    let keys = keys_of(admitted)?;
    let query = Members::of_query(query);
    let token = query.text("token")?;
    let return_to = query.optional_text("callbackURL")?.unwrap_or(HOME);
    if !is_here(&Value::String(return_to.to_owned()), &admitted.public) {
        return Err(refusals::foreign_destination().into());
    }
    let refused = |code: &str| found(&error_at(return_to, code));
    let txn = cx.db().plain_txn().await?;
    let link = accounts::link_of(&txn, keys, LinkWord::Proof, token).await?;
    let Some(link) = link else {
        return Ok(refused("INVALID_TOKEN"));
    };
    let now = cx.now();
    if now >= link.ends_at {
        return Ok(refused("TOKEN_EXPIRED"));
    }
    let person = accounts::by_address(&txn, &link.email).await?;
    let Some(person) = person else {
        return Ok(refused("USER_NOT_FOUND"));
    };
    // A link works once, and of two requests at the same moment one proves the address; the other, and every later
    // one, goes on to the app without a session.
    let person = PersonId(person.id);
    if !accounts::spend(&txn, &link, now).await? {
        return Ok(found(return_to));
    }
    if !accounts::prove(&txn, person, now).await? {
        txn.commit().await?;
        return Ok(found(return_to));
    }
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
    let has_password = accounts::password_of(&txn, person.uuid()).await?.is_some();
    let next = if has_password {
        return_to.to_owned()
    } else {
        new_password_page(cx, keys, &txn, person, &link.email, &admitted.public).await?
    };
    txn.commit().await?;
    let cookies = cookies::of_session(&opened, admitted.settings.is_encrypted);
    Ok(with_cookies(cookies, found(&next)))
}

/// The page of the app that sets a new password, with the token of a reset link made here: the proof showed that the
/// mailbox is theirs, so no mail is needed.
async fn new_password_page(
    cx: &ModuleContext,
    keys: &DerivedKeys,
    txn: &ever_pinler_db::Txn,
    person: PersonId,
    address: &str,
    public: &Url,
) -> ApiResult<String> {
    let made = NewLink {
        kind: LinkWord::Reset,
        person: Some(person.uuid()),
        address,
        return_to: MADE_HERE,
        lasts: RESET_LASTS,
    };
    let token = accounts::make_link(txn, cx, keys, made).await?;
    let mut page = here_or_refused(public, NEW_PASSWORD_PAGE)?;
    page.query_pairs_mut().append_pair("token", &token);
    Ok(page.into())
}

/// Mails a link to a new password to whoever has this address. The answer is the same for every address.
pub(crate) async fn ask_for_reset(
    cx: &ModuleContext,
    admitted: &Admitted,
) -> ApiResult<ResetRequestedView> {
    if !admitted.settings.offer.methods.email_password {
        return Err(passwords_are_off().into());
    }
    let body = Members::of_body(&admitted.body);
    let address = body.address("email")?;
    let return_to = body.optional_text("redirectTo")?.unwrap_or_default();
    let Some(keys) = admitted.settings.keys.as_ref() else {
        return Ok(ResetRequestedView::sent());
    };
    let address = accounts::kept_form(address);
    let txn = cx.db().plain_txn().await?;
    let person = accounts::by_address(&txn, &address).await?;
    // For an address nobody has, the same insert is made and taken back, so the answer takes as long. A link of a
    // reset needs a person, so that one is a link to sign in, which nobody ever sees.
    let kind = if person.is_some() {
        LinkWord::Reset
    } else {
        LinkWord::SignIn
    };
    let made = NewLink {
        kind,
        person: person.as_ref().map(|person| person.id),
        address: &address,
        return_to: Some(return_to.to_owned()),
        lasts: RESET_LASTS,
    };
    let token = accounts::make_link(&txn, cx, keys, made).await?;
    if person.is_none() {
        txn.rollback().await?;
        return Ok(ResetRequestedView::sent());
    }
    txn.commit().await?;
    let path = format!("/reset-password/{token}");
    let link = auth_address(&admitted.public, &path, &[("callbackURL", return_to)]);
    mails::send_later(cx, Letter::Reset, address, link);
    Ok(ResetRequestedView::sent())
}

/// The link of a reset mail leads to the form of the app, with its token while it still works.
pub(crate) async fn open_reset_form(
    cx: &ModuleContext,
    admitted: &Admitted,
    token: &str,
    query: &Map<String, Value>,
) -> ApiResult<Response> {
    let keys = keys_of(admitted)?;
    let query = Members::of_query(query);
    let return_to = query.optional_text("callbackURL")?;
    let mut form = match return_to {
        Some(return_to) => here_or_refused(&admitted.public, return_to)?,
        None => admitted.public.clone(),
    };
    let txn = cx.db().plain_txn().await?;
    let link = accounts::link_of(&txn, keys, LinkWord::Reset, token).await?;
    let works = link.is_some_and(|link| accounts::is_open(&link, cx.now()));
    let pair = if works {
        ("token", token)
    } else {
        ("error", "INVALID_TOKEN")
    };
    form.query_pairs_mut().append_pair(pair.0, pair.1);
    Ok(found(form.as_str()))
}

/// Sets the new password with the token of the link, and ends every session of the person. Somebody may have a copy of the
/// cookie of this very browser, so it signs in again too. Only the session that began a moment ago with the proof of the
/// address stays, whose person chooses their first password.
pub(crate) async fn reset(cx: &ModuleContext, admitted: &Admitted) -> ApiResult<DoneView> {
    if !admitted.settings.offer.methods.email_password {
        return Err(passwords_are_off().into());
    }
    let body = Members::of_body(&admitted.body);
    let password = body.text("newPassword")?;
    let token = body.text("token")?;
    fits_the_rule(password, true)?;
    let Some(keys) = admitted.settings.keys.as_ref() else {
        return Err(reset_link_is_spent().into());
    };
    // The link first: only a link that works costs a hash.
    let txn = cx.db().plain_txn().await?;
    let link = accounts::link_of(&txn, keys, LinkWord::Reset, token).await?;
    txn.commit().await?;
    let now = cx.now();
    let link = link.filter(|link| accounts::is_open(link, now));
    let person = link.as_ref().and_then(|link| link.person_id);
    let (Some(link), Some(person)) = (link, person) else {
        return Err(reset_link_is_spent().into());
    };
    let hash = hashed(password.to_owned()).await?;
    let txn = cx.db().plain_txn().await?;
    if !accounts::spend(&txn, &link, now).await? {
        return Err(reset_link_is_spent().into());
    }
    accounts::set_password(&txn, cx, PersonId(person), hash).await?;
    let sent = admitted.sent_session.as_deref();
    let kept = sent.filter(|_| link.return_to == MADE_HERE);
    sessions::end_all_but(&txn, keys, PersonId(person), kept).await?;
    txn.commit().await?;
    Ok(DoneView::done())
}

async fn proof_link(
    cx: &ModuleContext,
    keys: &DerivedKeys,
    txn: &ever_pinler_db::Txn,
    person: &person::Model,
    return_to: &str,
) -> Result<String, ever_pinler_db::DbErr> {
    let address = person.email.clone().unwrap_or_default();
    let made = NewLink {
        kind: LinkWord::Proof,
        person: Some(person.id),
        address: &address,
        return_to: Some(return_to.to_owned()),
        lasts: PROOF_LASTS,
    };
    accounts::make_link(txn, cx, keys, made).await
}

/// Mails the link that proves an address.
fn mail_proof(
    cx: &ModuleContext,
    admitted: &Admitted,
    address: String,
    token: &str,
    return_to: &str,
) {
    let pairs = [("token", token), ("callbackURL", return_to)];
    let link = auth_address(&admitted.public, "/verify-email", &pairs);
    mails::send_later(cx, Letter::Proof, address, link);
}

fn keys_of(admitted: &Admitted) -> ApiResult<&DerivedKeys> {
    let keys = admitted.settings.keys.as_ref();
    keys.ok_or_else(|| sign_in_is_off().into())
}

/// 12 to 128 characters for a new password; at a sign-in only the longest counts.
fn fits_the_rule(password: &str, is_new: bool) -> Result<(), Problem> {
    let length = password_length(password);
    if is_new && length < SHORTEST_PASSWORD {
        return Err(password_is_short());
    }
    if length > LONGEST_PASSWORD {
        return Err(password_is_long());
    }
    Ok(())
}

// SPDX-License-Identifier: Apache-2.0
//! Signing in with a password or a link in a mail, a new password, and signing out.

use axum::body::Bytes;
use axum::extract::{Path, RawQuery, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse as _, Response};
use axum::{Extension, Json};
use ever_pinler_http::{ApiResult, ClientAddress, ModuleRouter, routes, with_headers};
use ever_pinler_module_api::ModuleContext;

use super::{PRIVATE, guessed_in_a_browser, in_a_browser};
use crate::answers::with_cookies;
use crate::checks::query_members;
use crate::sessions::Client;
use crate::surface::Asked;
use crate::views::{
    DoneView, MailLinkInput, MailLinkQuery, PasswordSignInInput, PasswordSignInView,
    RegistrationInput, RegistrationView, ResetInput, ResetLinkQuery, ResetRequestInput,
    ResetRequestedView, SignOutInput, SignOutView,
};
use crate::{cookies, mail_links, outside, passwords, sessions};

/// What each body may carry.
const SIGN_IN_MEMBERS: [&str; 4] = ["email", "password", "callbackURL", "rememberMe"];
const SIGN_UP_MEMBERS: [&str; 4] = ["name", "email", "password", "callbackURL"];
const MAIL_LINK_MEMBERS: [&str; 2] = ["email", "callbackURL"];
const RESET_REQUEST_MEMBERS: [&str; 2] = ["email", "redirectTo"];
const RESET_MEMBERS: [&str; 2] = ["token", "newPassword"];
const SIGN_OUT_MEMBERS: [&str; 2] = ["callbackURL", "disableRedirect"];

pub(super) fn router() -> ModuleRouter<ModuleContext> {
    ModuleRouter::new()
        .route(
            with_headers(routes!(sign_in_password), PRIVATE),
            guessed_in_a_browser(),
        )
        .route(
            with_headers(routes!(register_browser_account), PRIVATE),
            in_a_browser(),
        )
        .route(
            with_headers(routes!(verify_browser_email), PRIVATE),
            guessed_in_a_browser(),
        )
        .route(
            with_headers(routes!(request_email_sign_in), PRIVATE),
            in_a_browser(),
        )
        .route(
            with_headers(routes!(consume_browser_mail_link), PRIVATE),
            guessed_in_a_browser(),
        )
        .route(
            with_headers(routes!(request_browser_password_reset), PRIVATE),
            in_a_browser(),
        )
        .route(
            with_headers(routes!(open_browser_reset_form), PRIVATE),
            guessed_in_a_browser(),
        )
        .route(
            with_headers(routes!(finish_browser_password_reset), PRIVATE),
            guessed_in_a_browser(),
        )
        .route(
            with_headers(routes!(end_browser_session), PRIVATE),
            in_a_browser(),
        )
}

/// Sign in with a verified email and password
#[utoipa::path(
    post,
    path = "/api/auth/sign-in/email",
    operation_id = "signInPassword",
    request_body = PasswordSignInInput,
    responses((status = 200, description = "The session cookie is set.", body = PasswordSignInView))
)]
async fn sign_in_password(
    State(cx): State<ModuleContext>,
    headers: HeaderMap,
    address: Option<Extension<ClientAddress>>,
    sent: Bytes,
) -> ApiResult<Response> {
    let asked = Asked::new(&cx, "/sign-in/email", &headers, address);
    let admitted = asked.change(&sent, &SIGN_IN_MEMBERS).await?;
    let client = Client::of(&headers, asked.address);
    passwords::sign_in(&cx, &admitted, &client).await
}

/// Register a local account and request verification
///
/// The answer is the same for an address that has an account, so it tells nobody who has one.
#[utoipa::path(
    post,
    path = "/api/auth/sign-up/email",
    operation_id = "registerBrowserAccount",
    request_body = RegistrationInput,
    responses((status = 200, description = "A mail with a link is on its way.", body = RegistrationView))
)]
async fn register_browser_account(
    State(cx): State<ModuleContext>,
    headers: HeaderMap,
    address: Option<Extension<ClientAddress>>,
    sent: Bytes,
) -> ApiResult<Json<RegistrationView>> {
    let asked = Asked::new(&cx, "/sign-up/email", &headers, address);
    let admitted = asked.change(&sent, &SIGN_UP_MEMBERS).await?;
    passwords::sign_up(&cx, &admitted).await.map(Json)
}

/// Confirm ownership of the email address
#[utoipa::path(
    get,
    path = "/api/auth/verify-email",
    operation_id = "verifyBrowserEmail",
    params(MailLinkQuery),
    responses(
        (status = 302, description = "Continue after verifying the address."),
        (status = 303, description = "Continue to the public app origin.")
    )
)]
async fn verify_browser_email(
    State(cx): State<ModuleContext>,
    headers: HeaderMap,
    address: Option<Extension<ClientAddress>>,
    RawQuery(query): RawQuery,
) -> ApiResult<Response> {
    let asked = Asked::new(&cx, "/verify-email", &headers, address);
    let admitted = asked.read().await?;
    let client = Client::of(&headers, asked.address);
    let query = query_members(query.as_deref());
    passwords::prove(&cx, &admitted, &query, &client).await
}

/// Request a single-use sign-in link
///
/// The answer is the same for an address nobody has.
#[utoipa::path(
    post,
    path = "/api/auth/sign-in/magic-link",
    operation_id = "requestEmailSignIn",
    request_body = MailLinkInput,
    responses((status = 200, description = "A mail with a link is on its way.", body = DoneView))
)]
async fn request_email_sign_in(
    State(cx): State<ModuleContext>,
    headers: HeaderMap,
    address: Option<Extension<ClientAddress>>,
    sent: Bytes,
) -> ApiResult<Response> {
    let asked = Asked::new(&cx, "/sign-in/magic-link", &headers, address);
    let admitted = asked.change(&sent, &MAIL_LINK_MEMBERS).await?;
    mail_links::ask(&cx, &admitted).await
}

/// Consume the single-use email sign-in token
#[utoipa::path(
    get,
    path = "/api/auth/magic-link/verify",
    operation_id = "consumeBrowserMailLink",
    params(MailLinkQuery),
    responses(
        (status = 302, description = "Return to the selected project."),
        (status = 303, description = "Continue to the public app origin.")
    )
)]
async fn consume_browser_mail_link(
    State(cx): State<ModuleContext>,
    headers: HeaderMap,
    address: Option<Extension<ClientAddress>>,
    RawQuery(query): RawQuery,
) -> ApiResult<Response> {
    let asked = Asked::new(&cx, "/magic-link/verify", &headers, address);
    let admitted = asked.read().await?;
    let client = Client::of(&headers, asked.address);
    let query = query_members(query.as_deref());
    mail_links::open(&cx, &admitted, &query, &client).await
}

/// Request a password reset
///
/// The answer is the same for an address nobody has.
#[utoipa::path(
    post,
    path = "/api/auth/request-password-reset",
    operation_id = "requestBrowserPasswordReset",
    request_body = ResetRequestInput,
    responses((status = 200, description = "A mail is on its way, if somebody has this address.", body = ResetRequestedView))
)]
async fn request_browser_password_reset(
    State(cx): State<ModuleContext>,
    headers: HeaderMap,
    address: Option<Extension<ClientAddress>>,
    sent: Bytes,
) -> ApiResult<Json<ResetRequestedView>> {
    let asked = Asked::new(&cx, "/request-password-reset", &headers, address);
    let admitted = asked.change(&sent, &RESET_REQUEST_MEMBERS).await?;
    passwords::ask_for_reset(&cx, &admitted).await.map(Json)
}

/// Open the password reset form
#[utoipa::path(
    get,
    path = "/api/auth/reset-password/{token}",
    operation_id = "openBrowserResetForm",
    params(("token" = String, Path, description = "From the link in the mail."), ResetLinkQuery),
    responses(
        (status = 302, description = "Open the requested local form."),
        (status = 303, description = "Continue to the public app origin.")
    )
)]
async fn open_browser_reset_form(
    State(cx): State<ModuleContext>,
    headers: HeaderMap,
    address: Option<Extension<ClientAddress>>,
    Path(token): Path<String>,
    RawQuery(query): RawQuery,
) -> ApiResult<Response> {
    if !is_reset_token(&token) {
        return Ok((StatusCode::NOT_FOUND, "Not Found").into_response());
    }
    // Counted by the route, so that made-up tokens share one window and add no rows.
    let asked = Asked::new(&cx, "/reset-password/{token}", &headers, address);
    let admitted = asked.read().await?;
    let query = query_members(query.as_deref());
    passwords::open_reset_form(&cx, &admitted, &token, &query).await
}

/// 1 to 256 letters, digits, hyphens and underscores: the tokens the old server looked up.
fn is_reset_token(token: &str) -> bool {
    let fits = |sign: u8| sign.is_ascii_alphanumeric() || sign == b'-' || sign == b'_';
    (1..=256).contains(&token.len()) && token.bytes().all(fits)
}

/// Choose the new password
///
/// Ends every session of the person and opens none.
#[utoipa::path(
    post,
    path = "/api/auth/reset-password",
    operation_id = "finishBrowserPasswordReset",
    request_body = ResetInput,
    responses((status = 200, description = "The password is changed.", body = DoneView))
)]
async fn finish_browser_password_reset(
    State(cx): State<ModuleContext>,
    headers: HeaderMap,
    address: Option<Extension<ClientAddress>>,
    sent: Bytes,
) -> ApiResult<Json<DoneView>> {
    let asked = Asked::new(&cx, "/reset-password", &headers, address);
    let admitted = asked.change(&sent, &RESET_MEMBERS).await?;
    passwords::reset(&cx, &admitted).await.map(Json)
}

/// Revoke the current browser session
#[utoipa::path(
    post,
    path = "/api/auth/sign-out",
    operation_id = "endBrowserSession",
    request_body = SignOutInput,
    responses((status = 200, description = "The session has ended and its cookie is gone.", body = SignOutView))
)]
async fn end_browser_session(
    State(cx): State<ModuleContext>,
    headers: HeaderMap,
    address: Option<Extension<ClientAddress>>,
    sent: Bytes,
) -> ApiResult<Response> {
    let asked = Asked::new(&cx, "/sign-out", &headers, address);
    let admitted = asked.change(&sent, &SIGN_OUT_MEMBERS).await?;
    let settings = &admitted.settings;
    let cookies = cookies::sent(&headers);
    let value = cookies.session(settings.is_encrypted);
    let mut answer = SignOutView::done();
    if let Some((value, keys)) = value.zip(settings.keys.as_ref()) {
        let txn = cx.db().plain_txn().await?;
        let person = sessions::person_of(&txn, keys, value).await?;
        if let Some(person) = person {
            let at_provider = outside::sign_out_address(&cx, &admitted, &txn, keys, person).await?;
            answer = at_provider.unwrap_or(answer);
        }
        sessions::end(&txn, keys, value).await?;
        txn.commit().await?;
    }
    let cleared = cookies::cleared(settings.is_encrypted);
    Ok(with_cookies(cleared, Json(answer)))
}

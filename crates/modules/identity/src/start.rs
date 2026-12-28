// SPDX-License-Identifier: Apache-2.0
//! Starting without an account. The browser first solves a short calculation, so every start costs the caller some
//! work. One network starts at most 3 workspaces an hour and 10 a day, and the operator sets how many start in a day in
//! all. The workspace of a visitor and their session last seven days.
//!
//! A start is one transaction that holds one row while it counts, so the counts hold over every server.

use std::sync::LazyLock;

use axum::body::Bytes;
use axum::http::HeaderMap;
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use ever_pinler_auth::derive::{DerivedKeys, KeyUse};
use ever_pinler_auth::settings::VisitorLimits;
use ever_pinler_core::id::{PersonId, WorkspaceId};
use ever_pinler_core::name::WorkspaceName;
use ever_pinler_core::principal::{Workspace, WorkspaceKind};
use ever_pinler_core::problem::Problem;
use ever_pinler_db::{DbErr, Txn};
use ever_pinler_module_api::{ModuleContext, WorkspaceOrder};
use regex::Regex;
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::OnConflict;
use serde_json::{Map, Value};
use sha2::{Digest as _, Sha256};
use time::{Duration, OffsetDateTime};

use crate::formats::{from_hex, keyed, signature_fits};
use crate::refusals::{
    day_is_full, network_is_full, start_has_ended, start_is_spent, unreadable_start,
    wrong_calculation,
};
use crate::sessions::{self, Client, Opened, Opening};
use crate::tables::person::{self, Kind};
use crate::tables::{rate_window, visitor_start};

/// How long a calculation may be sent back. At the moment of its end it still counts.
const CALCULATION_LASTS: Duration = Duration::minutes(5);
/// How long the workspace of a visitor and their session last.
pub(crate) const VISITOR_LASTS: Duration = Duration::days(7);
/// How many workspaces one network starts in an hour.
const PER_NETWORK_HOUR: u64 = 3;
/// How many workspaces one network starts in a day.
const PER_NETWORK_DAY: u64 = 10;
/// What a person without an account is called.
const VISITOR_NAME: &str = "Visitor";
/// The members a start may carry.
const MEMBERS: [&str; 2] = ["challenge", "proof"];
/// What the row is derived from that lets starts go one after the other.
const GATE: &[u8] = b"visitor starts";
/// What the key of a network is derived from, so it is no key of a rate window.
const NETWORKS: &[u8] = b"visitor networks";

/// A calculation as it is written: the version, the end in milliseconds, 16 random bytes in hex and the signature.
static CALCULATION: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^(v1\.(\d{13})\.([0-9a-f]{32}))\.([A-Za-z0-9_-]{43})$").ok());
static PROOF: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"^[0-9a-z]{1,32}$").ok());

/// A new calculation that ends five minutes from now, signed so that nobody else can make one.
pub(crate) fn calculation(keys: &DerivedKeys, now: OffsetDateTime, random: [u8; 16]) -> String {
    let ends = (now + CALCULATION_LASTS).unix_timestamp_nanos() / 1_000_000;
    let body = format!("v1.{ends}.{}", hex(&random));
    let signature = keyed(keys, KeyUse::StartWithoutAccount, &[body.as_bytes()]);
    format!("{body}.{}", URL_SAFE_NO_PAD.encode(signature))
}

/// The random part of a calculation that was made here, has not ended and is solved, or the sentence to refuse with.
pub(crate) fn solved(
    keys: &DerivedKeys,
    bits: u32,
    sent: &Map<String, Value>,
    now: OffsetDateTime,
) -> Result<Vec<u8>, Problem> {
    let (Some(Value::String(challenge)), Some(Value::String(proof))) =
        (sent.get("challenge"), sent.get("proof"))
    else {
        return Err(wrong_calculation());
    };
    let proof_fits = PROOF.as_ref().is_some_and(|rule| rule.is_match(proof));
    if !proof_fits {
        return Err(wrong_calculation());
    }
    let random = made_here(keys, challenge, now).ok_or_else(start_has_ended)?;
    let digest = Sha256::digest(format!("{challenge}:{proof}"));
    if leading_zero_bits(&digest) < bits {
        return Err(wrong_calculation());
    }
    Ok(random)
}

/// The random bytes of a calculation this server signed and whose end has not passed.
fn made_here(keys: &DerivedKeys, challenge: &str, now: OffsetDateTime) -> Option<Vec<u8>> {
    let parts = CALCULATION.as_ref()?.captures(challenge)?;
    let body = parts.get(1)?.as_str();
    let ends: i128 = parts.get(2)?.as_str().parse().ok()?;
    let signature = URL_SAFE_NO_PAD.decode(parts.get(4)?.as_str()).ok()?;
    let is_signed = signature_fits(
        keys,
        KeyUse::StartWithoutAccount,
        &[body.as_bytes()],
        &signature,
    );
    let has_ended = ends < now.unix_timestamp_nanos() / 1_000_000;
    if !is_signed || has_ended {
        return None;
    }
    from_hex(parts.get(3)?.as_str())
}

/// How many bits are zero before the first one.
pub(crate) fn leading_zero_bits(digest: &[u8]) -> u32 {
    let mut bits = 0;
    for byte in digest {
        if *byte != 0 {
            return bits + byte.leading_zeros();
        }
        bits += 8;
    }
    bits
}

/// The members of a start, when the body is a JSON object with no others.
pub(crate) fn members(headers: &HeaderMap, sent: &Bytes) -> Result<Map<String, Value>, Problem> {
    let read = serde_json::from_slice::<Value>(sent).ok();
    let read = read.filter(|_| crate::surface::is_json(headers));
    let Some(Value::Object(object)) = read else {
        return Err(unreadable_start());
    };
    let known = object.keys().all(|name| MEMBERS.contains(&name.as_str()));
    if !known {
        return Err(unreadable_start());
    }
    Ok(object)
}

/// What a start needs besides the database.
pub(crate) struct Starting<'a> {
    pub(crate) keys: &'a DerivedKeys,
    pub(crate) limits: VisitorLimits,
    /// The network of the browser, as the limits count it.
    pub(crate) network: &'a str,
    /// The random part of the calculation it solved.
    pub(crate) random: Vec<u8>,
    pub(crate) client: &'a Client,
}

/// A workspace that was opened, with the session of its visitor.
pub(crate) struct Started {
    pub(crate) opened: Opened,
    pub(crate) ends_at: OffsetDateTime,
}

/// Opens the workspace of a new visitor with their session, or gives the sentence that refuses it. Nothing is kept of
/// a start that was refused.
pub(crate) async fn start(
    txn: &Txn,
    cx: &ModuleContext,
    starting: Starting<'_>,
) -> Result<Result<Started, Problem>, DbErr> {
    let now = cx.now();
    wait_for_the_others(txn, starting.keys, now).await?;
    let network = keyed(
        starting.keys,
        KeyUse::NetworkKeys,
        &[NETWORKS, starting.network.as_bytes()],
    );
    if let Some(refusal) = refusal(txn, &network, starting.limits, now).await? {
        return Ok(Err(refusal));
    }
    let used = visitor_start::Entity::find()
        .filter(visitor_start::Column::Challenge.eq(starting.random.clone()))
        .one(txn.conn())
        .await?;
    if used.is_some() {
        return Ok(Err(start_is_spent()));
    }
    let ends_at = now + VISITOR_LASTS;
    let person = new_visitor(txn, cx, network, starting.random, ends_at).await?;
    let opening = Opening {
        id: cx.ids().next(),
        person,
        remembered: true,
        now,
        client: starting.client,
    };
    let opened = sessions::open_for(txn, starting.keys, opening, VISITOR_LASTS).await?;
    Ok(Ok(Started { opened, ends_at }))
}

/// Holds one row until the transaction ends, so that starts count one after the other. It is made the first time.
async fn wait_for_the_others(
    txn: &Txn,
    keys: &DerivedKeys,
    now: OffsetDateTime,
) -> Result<(), DbErr> {
    let gate = rate_window::ActiveModel {
        key: Set(keyed(keys, KeyUse::StartWithoutAccount, &[GATE])),
        count: Set(1),
        began_at: Set(now),
        ends_at: Set(now + Duration::DAY),
    };
    let unchanged = Expr::col((rate_window::Entity, rate_window::Column::Count));
    let hold = OnConflict::column(rate_window::Column::Key)
        .value(rate_window::Column::Count, unchanged)
        .to_owned();
    rate_window::Entity::insert(gate)
        .on_conflict(hold)
        .exec_without_returning(txn.conn())
        .await?;
    Ok(())
}

/// The sentence for a network or a day that had enough starts.
async fn refusal(
    txn: &Txn,
    network: &[u8],
    limits: VisitorLimits,
    now: OffsetDateTime,
) -> Result<Option<Problem>, DbErr> {
    let since = |ago: Duration| visitor_start::Column::CreatedAt.gt(now - ago);
    let of_network = visitor_start::Column::NetworkKey.eq(network.to_vec());
    let hour = visitor_start::Entity::find()
        .filter(of_network.clone())
        .filter(since(Duration::HOUR))
        .count(txn.conn())
        .await?;
    let day = visitor_start::Entity::find()
        .filter(of_network)
        .filter(since(Duration::DAY))
        .count(txn.conn())
        .await?;
    if hour >= PER_NETWORK_HOUR || day >= PER_NETWORK_DAY {
        return Ok(Some(network_is_full()));
    }
    let all = visitor_start::Entity::find()
        .filter(since(Duration::DAY))
        .count(txn.conn())
        .await?;
    if all >= u64::from(limits.daily_limit) {
        return Ok(Some(day_is_full()));
    }
    Ok(None)
}

/// A visitor with the workspace that is theirs and the note of their start.
async fn new_visitor(
    txn: &Txn,
    cx: &ModuleContext,
    network: Vec<u8>,
    random: Vec<u8>,
    ends_at: OffsetDateTime,
) -> Result<PersonId, DbErr> {
    let id = PersonId(cx.ids().next());
    let workspace = WorkspaceId(cx.ids().next());
    let now = cx.now();
    let name = WorkspaceName::parse(format!("user:{}", id.uuid()));
    let name = name.map_err(|error| DbErr::Custom(error.to_string()))?;
    let own = Workspace {
        id: workspace,
        name,
        kind: WorkspaceKind::Visitor,
    };
    cx.workspaces()
        .order(txn, WorkspaceOrder::Ensure(own))
        .await?;
    let person = person::ActiveModel {
        id: Set(id.uuid()),
        kind: Set(Kind::Visitor),
        name: Set(VISITOR_NAME.to_owned()),
        email: Set(None),
        email_proven: Set(false),
        picture: Set(None),
        personal_workspace_id: Set(Some(workspace.uuid())),
        created_at: Set(now),
        updated_at: Set(now),
    };
    person.insert(txn.conn()).await?;
    let start = visitor_start::ActiveModel {
        id: Set(cx.ids().next()),
        person_id: Set(id.uuid()),
        visitor_workspace_id: Set(workspace.uuid()),
        network_key: Set(network),
        challenge: Set(random),
        projects_taken: Set(0),
        runs_taken: Set(0),
        created_at: Set(now),
        ends_at: Set(ends_at),
    };
    start.insert(txn.conn()).await?;
    Ok(id)
}

fn hex(bytes: &[u8]) -> String {
    let hex: Vec<String> = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    hex.concat()
}

#[cfg(test)]
mod tests;

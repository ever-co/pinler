// SPDX-License-Identifier: Apache-2.0
//! `subscribers.signup@1`: the way into an audience for another part of Pinler, such as a form.

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, write_json};
use ever_pinler_core::problem::Problem;
use ever_pinler_core::transaction::Transaction;
use ever_pinler_module_api::ModuleContext;
use ever_pinler_people_api::WrittenAddress;
use ever_pinler_subscribers_api::{
    Agreed, AskConsentTexts, ConsentText, ConsentTextId, Join, SIGNUP_KEY_LENGTH, SubscriberSignup,
    audience_closed, signup_key_in_use, unknown_consent_text,
};
use ever_pinler_vault::fingerprint;
use time::Duration;
use uuid::Uuid;

use crate::record::Traces;
use crate::requests::{Before, Named};
use crate::signup::{Wanted, Yes, check_name, sign_up};
use crate::tables::kinds::Method;
use crate::work::{Halt, Work, begin};
use crate::{audiences, texts};

/// How long a key stands for its sign-up. The contract promises 30 days.
const KEEP: Duration = Duration::days(31);

pub(crate) struct SignupService(pub(crate) ModuleContext);

#[async_trait]
impl SubscriberSignup for SignupService {
    async fn texts(
        &self,
        call: &Call,
        asked: AskConsentTexts,
    ) -> Answer<Result<Vec<ConsentText>, Problem>> {
        let txn = begin(&self.0, call).await?;
        let work = Work::new(&self.0, &txn, call);
        Halt::answer(shown(&work, asked).await)
    }

    async fn join(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        join: Join,
    ) -> Answer<Result<(), Problem>> {
        check_name(&join.key, SIGNUP_KEY_LENGTH)?;
        let work = Work::of_caller(&self.0, call, transaction)?;
        Halt::answer(taken(&work, join).await)
    }
}

async fn shown(work: &Work<'_>, asked: AskConsentTexts) -> Result<Vec<ConsentText>, Halt> {
    let audience = audiences::one(work, asked.project, asked.audience).await?;
    texts::shown(work, audience.id).await
}

/// Takes a sign-up once for its key. What came of it stays here: whoever handed it over learns nothing about the person.
async fn taken(work: &Work<'_>, join: Join) -> Result<(), Halt> {
    let audience = audiences::one(work, join.project, join.audience).await?;
    let named = Named {
        caller: Uuid::nil(),
        name: join.key.clone(),
        content: fingerprint(&write_json(&join)?.to_string()),
        keep: KEEP,
    };
    if is_known(work, &named).await? {
        return Ok(());
    }
    if audience.closed_at.is_some() {
        return Err(audience_closed().into());
    }
    if let Some(text) = join.evidence.agreed.text()
        && !texts::was_shown(work, audience.id, text, join.at).await?
    {
        return Err(unknown_consent_text().into());
    }
    if !named.take(work).await? {
        return is_known(work, &named)
            .await?
            .then_some(())
            .ok_or_else(Halt::overtaken);
    }
    let evidence = &join.evidence;
    let wanted = Wanted {
        address: WrittenAddress(join.address.as_str().to_owned()),
        first_name: join.first_name.clone(),
        last_name: join.last_name.clone(),
        language: join.language.clone(),
        yes: said_yes(evidence.agreed),
        record: Some((&evidence.record, evidence.version)),
        traces: Traces {
            visit: evidence.visit.clone(),
            marks: evidence.marks.clone(),
            came_from: evidence.came_from.clone(),
            country: evidence.country.clone(),
            ..Traces::default()
        },
        at: join.at,
        actor: &join.actor,
    };
    let outcome = sign_up(work, &audience, wanted).await?;
    named.ends(work, outcome).await?;
    Ok(())
}

/// Whether this sign-up was taken before. A key that stood for another one is a mistake of the caller.
async fn is_known(work: &Work<'_>, named: &Named) -> Result<bool, Halt> {
    match named.before(work).await? {
        Before::New => Ok(false),
        Before::Same(_) => Ok(true),
        Before::Other => Err(signup_key_in_use(&named.name).into()),
    }
}

fn said_yes(agreed: Agreed) -> Yes {
    let text = agreed.text().map(ConsentTextId::uuid);
    match agreed {
        Agreed::Tick { set_at_start, .. } => Yes {
            method: Method::Tick,
            text,
            set_at_start: Some(set_at_start),
        },
        Agreed::Button { .. } => Yes {
            method: Method::Button,
            text,
            set_at_start: None,
        },
    }
}

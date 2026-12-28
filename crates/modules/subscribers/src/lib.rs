// SPDX-License-Identifier: Apache-2.0
//! The lists people of a project join, such as a newsletter: who agreed to what and when, and who left.
//!
//! It is the only module that writes a membership or a consent. Who somebody is stands in the module `people`, whom nobody
//! writes to in `delivery`, and the texts of the mails in `templates`. Nothing here sends a mail by itself.
//!
//! Only this module reads its tables.

mod audiences;
mod data;
mod facts;
mod leave;
mod members;
mod migrations;
mod persons;
mod record;
mod requests;
mod service;
mod signup;
mod status;
mod tables;
mod texts;
mod work;

use std::sync::Arc;

use ever_pinler_core::name::ModuleId;
use ever_pinler_db::MigrationSet;
use ever_pinler_delivery_api::DeliverySuppression;
use ever_pinler_events::EventDecl;
use ever_pinler_module_api::{DataPlan, Module, ServiceRegistrar};
use ever_pinler_people_api::{Contacts, Facts, PersonField};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_receivers_api::OutsideEventDecl;
use ever_pinler_subscribers_api::{
    MembershipUnsubscribed, SignupReceived, SubscriberAudiences, SubscriberConsent,
    SubscriberSignup, outside_events,
};

use crate::service::audiences::AudiencesService;
use crate::service::consent::ConsentService;
use crate::service::signup::SignupService;

const ID: ModuleId = ModuleId::from_static("subscribers");

/// The module, as the composition adds it.
#[derive(Debug, Clone, Copy, Default)]
pub struct SubscribersModule;

impl Module for SubscribersModule {
    fn id(&self) -> ModuleId {
        ID
    }

    fn manifest(&self) -> Manifest {
        let summary =
            "Keeps the lists people join: who agreed to what, who confirmed and who left.";
        Manifest::module(ID, "Audiences", summary, Version::new(0, 1, 0))
            .provides::<dyn SubscriberConsent>()
            .provides::<dyn SubscriberAudiences>()
            .provides::<dyn SubscriberSignup>()
            .requires::<dyn Contacts>()
            .requires::<dyn Facts>()
            .uses::<dyn DeliverySuppression>()
            .declares::<PersonField>()
            .declares::<OutsideEventDecl>()
    }

    fn migrations(&self) -> Option<MigrationSet> {
        let set = MigrationSet::of_module(&ID, migrations::all, tables::declared());
        Some(set)
    }

    fn services(&self, registrar: &mut ServiceRegistrar) {
        registrar.provide::<dyn SubscriberConsent>(|cx| Arc::new(ConsentService(cx.clone())));
        registrar.provide::<dyn SubscriberAudiences>(|cx| Arc::new(AudiencesService(cx.clone())));
        registrar.provide::<dyn SubscriberSignup>(|cx| Arc::new(SignupService(cx.clone())));
        for field in facts::declared() {
            registrar.says(field);
        }
        for event in sent_outside() {
            registrar.says(event);
        }
    }

    fn events(&self) -> Vec<EventDecl> {
        vec![
            EventDecl::of::<SignupReceived>(),
            EventDecl::of::<MembershipUnsubscribed>(),
        ]
    }

    fn data_plan(&self) -> Option<Arc<dyn DataPlan>> {
        Some(Arc::new(data::SubscribersPlan))
    }
}

/// How the events this module sends read outside. The contract says it for all of them, also for those it does not send yet.
fn sent_outside() -> Vec<OutsideEventDecl> {
    let sent = SubscribersModule.events();
    let sends = |said: &OutsideEventDecl| sent.iter().any(|event| event.event_type == said.event);
    outside_events().into_iter().filter(sends).collect()
}

#[cfg(test)]
mod tests {
    use ever_pinler_module_api::module_problems;

    use super::*;

    #[test]
    fn the_module_fits_together() {
        let found = module_problems(&SubscribersModule, &Version::new(0, 1, 0));
        assert_eq!(found, Vec::<String>::new());
    }
}

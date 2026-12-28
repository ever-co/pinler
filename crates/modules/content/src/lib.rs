// SPDX-License-Identifier: Apache-2.0
//! The articles of a project: what they cover and avoid, the headlines planned for them, and the order they are written
//! in.
//!
//! A person or an agent says what the articles are about. Every headline goes through the gate of the plan, whoever
//! proposes it. Only this module reads its tables.

mod adding;
mod articles;
mod attempts;
mod brief;
mod checks;
mod data;
mod deliveries;
mod delivering;
mod drafts;
mod gate;
mod headlines;
mod http;
mod migrations;
mod month;
mod planned;
mod publishing;
mod rendering;
mod service;
mod settings;
mod site;
mod slugs;
mod structured;
mod submitting;
mod suggestions;
mod tables;
mod tool_attempts;
mod tooling;
mod views;
mod webhooks;
mod writers;
mod writing;

use std::sync::Arc;

use ever_pinler_connections_api::models::Models;
use ever_pinler_content_api::{ArticlePublished, ArticleUnpublished, ContentPlan};
use ever_pinler_core::env::EnvVar;
use ever_pinler_core::name::{AuditType, ModuleId};
use ever_pinler_db::MigrationSet;
use ever_pinler_events::{AuditDecl, EventDecl};
use ever_pinler_http::ModuleRouter;
use ever_pinler_jobs::JobDecl;
use ever_pinler_model_api::ModelChat;
use ever_pinler_module_api::{DataPlan, Module, ModuleContext, ServiceRegistrar};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_projects_api::Projects;
use ever_pinler_research_data_api::ResearchData;
use ever_pinler_usage_api::Usage;
use ever_pinler_webhook_delivery_api::WebhookDelivery;

const ID: ModuleId = ModuleId::from_static("content");
const ARTICLE_PUBLISHED: AuditType = AuditType::from_static("content.article.published");
const ARTICLE_TAKEN_DOWN: AuditType = AuditType::from_static("content.article.taken-down");
const WEBHOOK_ADDED: AuditType = AuditType::from_static("content.webhook.added");
const WEBHOOK_REMOVED: AuditType = AuditType::from_static("content.webhook.removed");
/// `true` lets webhooks reach sites on the installation's own network, over plain HTTP too. The plugin that sends reads
/// it as well.
const PRIVATE_HOSTS: &str = "PINLER_CONTENT_WEBHOOK_PRIVATE_HOSTS";

/// The module, as the composition adds it.
#[derive(Debug, Clone, Copy, Default)]
pub struct ContentModule;

impl Module for ContentModule {
    fn id(&self) -> ModuleId {
        ID
    }

    fn manifest(&self) -> Manifest {
        let summary = "Plans the articles of a project: what they cover, which headlines come next and in which order.";
        Manifest::module(ID, "Content", summary, Version::new(0, 1, 0))
            .uses::<dyn Projects>()
            .uses::<dyn ModelChat>()
            .uses::<dyn Models>()
            .uses::<dyn ResearchData>()
            .uses::<dyn Usage>()
            .uses::<dyn WebhookDelivery>()
            .provides::<dyn ContentPlan>()
            .env(EnvVar::optional(
                PRIVATE_HOSTS,
                "true lets webhooks reach sites on the installation's own network, over plain HTTP too.",
            ))
    }

    fn migrations(&self) -> Option<MigrationSet> {
        let set = MigrationSet::of_module(&ID, migrations::all, tables::declared());
        Some(set)
    }

    fn data_plan(&self) -> Option<Arc<dyn DataPlan>> {
        Some(Arc::new(data::ContentPlanOfData))
    }

    fn jobs(&self) -> Vec<JobDecl<ModuleContext>> {
        vec![
            writing::declared(),
            tooling::declared(),
            delivering::declared(),
        ]
    }

    fn events(&self) -> Vec<EventDecl> {
        vec![
            EventDecl::of::<ArticlePublished>(),
            EventDecl::of::<ArticleUnpublished>(),
        ]
    }

    fn audit_entries(&self) -> Vec<AuditDecl> {
        vec![
            AuditDecl::new(ARTICLE_PUBLISHED, "Published an article"),
            AuditDecl::new(ARTICLE_TAKEN_DOWN, "Took an article off the site"),
            AuditDecl::new(WEBHOOK_ADDED, "Added a webhook of a site"),
            AuditDecl::new(WEBHOOK_REMOVED, "Removed a webhook of a site"),
        ]
    }

    fn router(&self) -> ModuleRouter<ModuleContext> {
        http::router()
    }

    fn services(&self, registrar: &mut ServiceRegistrar) {
        registrar.provide::<dyn ContentPlan>(|cx| Arc::new(service::ContentService(cx.clone())));
    }
}

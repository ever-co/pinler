// SPDX-License-Identifier: Apache-2.0
//! What is in this build. This is the one file that names modules and plugins; everything else finds them through the
//! registry.
//!
//! A part is one line behind the feature with its name, so a build can leave it out. The features `full` and `desktop`
//! name the two sets that are built and tested.

use ever_pinler_plugin_host::Registry;

/// Every module and every plugin of this build.
#[must_use]
pub fn compose() -> Registry {
    plugins(modules(Registry::default()))
}

fn modules(registry: Registry) -> Registry {
    #[cfg(feature = "audits")]
    let registry = registry.module(ever_pinler_mod_audits::AuditsModule);
    #[cfg(feature = "chat")]
    let registry = registry.module(ever_pinler_mod_chat::ChatModule);
    #[cfg(feature = "connections")]
    let registry = registry.module(ever_pinler_mod_connections::ConnectionsModule);
    #[cfg(feature = "content")]
    let registry = registry.module(ever_pinler_mod_content::ContentModule);
    #[cfg(feature = "delivery")]
    let registry = registry.module(ever_pinler_mod_delivery::DeliveryModule);
    #[cfg(feature = "identity")]
    let registry = registry.module(ever_pinler_mod_identity::IdentityModule);
    #[cfg(feature = "inbox")]
    let registry = registry.module(ever_pinler_mod_inbox::InboxModule);
    #[cfg(feature = "mentions")]
    let registry = registry.module(ever_pinler_mod_mentions::MentionsModule);
    #[cfg(feature = "overview")]
    let registry = registry.module(ever_pinler_mod_overview::OverviewModule);
    #[cfg(feature = "people")]
    let registry = registry.module(ever_pinler_mod_people::PeopleModule);
    #[cfg(feature = "platform")]
    let registry = registry.module(ever_pinler_mod_platform::PlatformModule);
    #[cfg(feature = "projects")]
    let registry = registry.module(ever_pinler_mod_projects::ProjectsModule);
    #[cfg(feature = "public-tools")]
    let registry = registry.module(ever_pinler_mod_public_tools::PublicToolsModule::default());
    #[cfg(feature = "reports")]
    let registry = registry.module(ever_pinler_mod_reports::ReportsModule);
    #[cfg(feature = "research")]
    let registry = registry.module(ever_pinler_mod_research::ResearchModule);
    #[cfg(feature = "usage")]
    let registry = registry.module(ever_pinler_mod_usage::UsageModule);
    #[cfg(feature = "workspaces")]
    let registry = registry.module(ever_pinler_mod_workspaces::WorkspacesModule);
    #[cfg(feature = "visibility")]
    let registry = registry.module(ever_pinler_mod_visibility::VisibilityModule);
    #[cfg(feature = "site-data")]
    let registry = registry.module(ever_pinler_mod_site_data::SiteDataModule);
    #[cfg(feature = "submissions")]
    let registry = registry.module(ever_pinler_mod_submissions::SubmissionsModule);
    #[cfg(feature = "subscribers")]
    let registry = registry.module(ever_pinler_mod_subscribers::SubscribersModule);
    #[cfg(feature = "templates")]
    let registry = registry.module(ever_pinler_mod_templates::TemplatesModule);
    #[cfg(feature = "toolbox")]
    let registry = registry.module(ever_pinler_mod_toolbox::ToolboxModule);
    // Last: the module of alerts takes the kinds of alert that the modules before it declare.
    #[cfg(feature = "alerts")]
    let registry = {
        let kinds = registry.alert_kinds();
        registry.module(ever_pinler_mod_alerts::AlertsModule::new(kinds))
    };
    registry
}

fn plugins(registry: Registry) -> Registry {
    #[cfg(feature = "alert-email")]
    let registry = registry.plugin(ever_pinler_plugin_alert_email::AlertEmail);
    #[cfg(feature = "alert-file")]
    let registry = registry.plugin(ever_pinler_plugin_alert_file::AlertFile);
    #[cfg(feature = "alert-slack")]
    let registry = registry.plugin(ever_pinler_plugin_alert_slack::AlertSlack);
    #[cfg(feature = "alert-telegram")]
    let registry = registry.plugin(ever_pinler_plugin_alert_telegram::AlertTelegram);
    #[cfg(feature = "alert-webhook")]
    let registry = registry.plugin(ever_pinler_plugin_alert_webhook::AlertWebhook);
    #[cfg(feature = "answer-anthropic")]
    let registry = registry.plugin(ever_pinler_plugin_answer_anthropic::Anthropic);
    #[cfg(feature = "answer-gemini")]
    let registry = registry.plugin(ever_pinler_plugin_answer_gemini::Gemini);
    #[cfg(feature = "answer-mistral")]
    let registry = registry.plugin(ever_pinler_plugin_answer_mistral::Mistral);
    #[cfg(feature = "answer-openai-compatible")]
    let registry = registry.plugin(ever_pinler_plugin_answer_openai_compatible::OpenAiCompatible);
    #[cfg(feature = "answer-perplexity")]
    let registry = registry.plugin(ever_pinler_plugin_answer_perplexity::Perplexity);
    #[cfg(feature = "answer-xai")]
    let registry = registry.plugin(ever_pinler_plugin_answer_xai::Xai);
    #[cfg(feature = "audit-rules-core")]
    let registry = registry.plugin(ever_pinler_plugin_audit_rules_core::CoreRules);
    #[cfg(feature = "destination-github")]
    let registry = registry.plugin(ever_pinler_plugin_destination_github::GitHubLists);
    #[cfg(feature = "destination-mcp-registry")]
    let registry = registry.plugin(ever_pinler_plugin_destination_mcp_registry::McpRegistry);
    #[cfg(feature = "destination-web-form")]
    let registry = registry.plugin(ever_pinler_plugin_destination_web_form::WebForms);
    #[cfg(feature = "identity-ever-id")]
    let registry = registry.plugin(ever_pinler_plugin_identity_ever_id::EverId);
    #[cfg(feature = "identity-facebook")]
    let registry = registry.plugin(ever_pinler_plugin_identity_facebook::Facebook);
    #[cfg(feature = "identity-github")]
    let registry = registry.plugin(ever_pinler_plugin_identity_github::GitHub);
    #[cfg(feature = "identity-google")]
    let registry = registry.plugin(ever_pinler_plugin_identity_google::Google);
    #[cfg(feature = "identity-linkedin")]
    let registry = registry.plugin(ever_pinler_plugin_identity_linkedin::LinkedIn);
    let registry = mail_services(registry);
    #[cfg(feature = "mail-smtp")]
    let registry = registry.plugin(ever_pinler_plugin_mail_smtp::MailSmtp);
    #[cfg(feature = "model-anthropic")]
    let registry = registry.plugin(ever_pinler_plugin_model_anthropic::ModelAnthropic);
    #[cfg(feature = "model-openai-compatible")]
    let registry =
        registry.plugin(ever_pinler_plugin_model_openai_compatible::ModelOpenAiCompatible);
    #[cfg(feature = "history-pinler-api")]
    let registry = registry.plugin(ever_pinler_plugin_history_pinler_api::PinlerApi);
    #[cfg(feature = "ownership-dns")]
    let registry = registry.plugin(ever_pinler_plugin_ownership_dns::OwnershipDns);
    #[cfg(feature = "ownership-meta")]
    let registry = registry.plugin(ever_pinler_plugin_ownership_meta::OwnershipMeta);
    let registry = research(registry);
    #[cfg(feature = "site-source-bing")]
    let registry = registry.plugin(ever_pinler_plugin_site_source_bing::Bing);
    #[cfg(feature = "site-source-matomo")]
    let registry = registry.plugin(ever_pinler_plugin_site_source_matomo::Matomo);
    #[cfg(feature = "site-source-plausible")]
    let registry = registry.plugin(ever_pinler_plugin_site_source_plausible::Plausible);
    #[cfg(feature = "site-source-posthog")]
    let registry = registry.plugin(ever_pinler_plugin_site_source_posthog::PostHog);
    #[cfg(feature = "site-source-umami")]
    let registry = registry.plugin(ever_pinler_plugin_site_source_umami::Umami);
    #[cfg(feature = "social-treg")]
    let registry = registry.plugin(ever_pinler_plugin_social_treg::Treg);
    #[cfg(feature = "source-github")]
    let registry = registry.plugin(ever_pinler_plugin_source_github::GitHub);
    #[cfg(feature = "cms-ghost")]
    let registry = registry.plugin(ever_pinler_plugin_cms_ghost::Ghost);
    #[cfg(feature = "cms-wordpress")]
    let registry = registry.plugin(ever_pinler_plugin_cms_wordpress::WordPress);
    #[cfg(feature = "tools-http")]
    let registry = registry.plugin(ever_pinler_plugin_tools_http::ToolsHttp::default());
    #[cfg(feature = "tools-mcp")]
    let registry = registry.plugin(ever_pinler_plugin_tools_mcp::ToolsMcp);
    #[cfg(feature = "tools-native-domain")]
    let registry = registry.plugin(ever_pinler_plugin_tools_native_domain::ToolsDomain::default());
    #[cfg(feature = "tools-native-email")]
    let registry = registry.plugin(ever_pinler_plugin_tools_native_email::ToolsEmail);
    #[cfg(feature = "webhooks-http")]
    let registry = registry.plugin(ever_pinler_plugin_webhooks_http::WebhooksHttp);
    registry
}

/// What sends the mails of a workspace.
fn mail_services(registry: Registry) -> Registry {
    #[cfg(feature = "mail-sender-postmark")]
    let registry = registry.plugin(ever_pinler_plugin_mail_sender_postmark::Postmark);
    #[cfg(feature = "mail-sender-resend")]
    let registry = registry.plugin(ever_pinler_plugin_mail_sender_resend::Resend);
    #[cfg(feature = "mail-sender-ses")]
    let registry = registry.plugin(ever_pinler_plugin_mail_sender_ses::Ses);
    #[cfg(feature = "mail-sender-sendgrid")]
    let registry = registry.plugin(ever_pinler_plugin_mail_sender_sendgrid::SendGrid);
    #[cfg(feature = "mail-sender-mailgun")]
    let registry = registry.plugin(ever_pinler_plugin_mail_sender_mailgun::Mailgun);
    #[cfg(feature = "mail-sender-smtp")]
    let registry = registry.plugin(ever_pinler_plugin_mail_sender_smtp::Smtp);
    registry
}

/// What measures and what judges the findings.
fn research(registry: Registry) -> Registry {
    #[cfg(feature = "rule-answer-structure")]
    let registry = registry.plugin(ever_pinler_plugin_rule_answer_structure::AnswerStructure);
    #[cfg(feature = "rule-structured-page")]
    let registry = registry.plugin(ever_pinler_plugin_rule_structured_page::StructuredPage);
    #[cfg(feature = "rule-broken-inbound-links")]
    let registry =
        registry.plugin(ever_pinler_plugin_rule_broken_inbound_links::BrokenInboundLinks);
    #[cfg(feature = "research-page-audit")]
    let registry = registry.plugin(ever_pinler_plugin_research_page_audit::ResearchPageAudit);
    #[cfg(feature = "research-answer-evidence")]
    let registry =
        registry.plugin(ever_pinler_plugin_research_answer_evidence::ResearchAnswerEvidence);
    #[cfg(feature = "research-dataforseo")]
    let registry = registry.plugin(ever_pinler_plugin_research_dataforseo::DataForSeo);
    #[cfg(feature = "research-answer-services")]
    let registry = ever_pinler_plugin_research_answer_services::AnswerService::ALL
        .into_iter()
        .fold(registry, Registry::plugin);
    #[cfg(feature = "research-prism")]
    let registry = ever_pinler_plugin_research_prism::PrismGateway::ALL
        .into_iter()
        .fold(registry, Registry::plugin);
    #[cfg(feature = "research-searchapi")]
    let registry = registry.plugin(ever_pinler_plugin_research_searchapi::ResearchSearchApi);
    #[cfg(feature = "research-serpapi")]
    let registry = registry.plugin(ever_pinler_plugin_research_serpapi::ResearchSerpApi);
    #[cfg(feature = "research-google")]
    let registry = registry
        .plugin(ever_pinler_plugin_research_google::Google::SearchConsole)
        .plugin(ever_pinler_plugin_research_google::Google::Analytics);
    registry
}

#[cfg(test)]
mod tests {
    use ever_pinler_plugin_api::Version;

    use super::*;

    #[test]
    fn the_parts_of_this_build_fit_together() {
        let platform = Version::parse(ever_pinler_core::PLATFORM_VERSION).expect("a version");
        assert_eq!(compose().problems(&platform), Vec::<String>::new());
    }
}

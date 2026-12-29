// SPDX-License-Identifier: Apache-2.0
//! The short commands of the everyday work: each verb is an operation of the API under a name a person remembers.

use serde_json::json;

use super::api;
use crate::base::failure::{Failure, Outcome};
use crate::base::screen::{Block, Report};
use crate::base::table::Table;
use crate::document::fields::kebab;
use crate::session::Session;

/// One verb: its name, the operation, and the values that may be given without a flag, in their order.
pub(crate) struct Verb {
    name: &'static str,
    operation: &'static str,
    alone: &'static [&'static str],
}

const fn verb(name: &'static str, operation: &'static str) -> Verb {
    Verb {
        name,
        operation,
        alone: &[],
    }
}

const fn taking(
    name: &'static str,
    operation: &'static str,
    alone: &'static [&'static str],
) -> Verb {
    Verb {
        name,
        operation,
        alone,
    }
}

/// `pinler projects`.
pub(crate) const PROJECTS: &[Verb] = &[
    verb("list", "listProjects"),
    verb("show", "getProject"),
    verb("add", "createProject"),
    verb("ownership", "getProjectOwnership"),
    verb("check-ownership", "checkProjectOwnership"),
];

/// `pinler runs`.
pub(crate) const RUNS: &[Verb] = &[
    verb("list", "listRuns"),
    verb("show", "getRun"),
    verb("follow", "getRun"),
    verb("compare", "compareRuns"),
];

/// `pinler mentions`: from the questions buyers ask to the thread of a pitch. Pinler sends no pitch.
pub(crate) const MENTIONS: &[Verb] = &[
    verb("questions", "getBuyerQuestions"),
    verb("save-questions", "saveBuyerQuestions"),
    verb("suggest-questions", "suggestBuyerQuestions"),
    verb("track", "trackBuyerQuestions"),
    verb("pages", "listCitedPages"),
    verb("check-page", "checkCitedPage"),
    verb("prospects", "listProspects"),
    verb("prospect", "getProspect"),
    verb("find", "refreshProspects"),
    taking("import", "importProspects", &["addresses"]),
    verb("check", "checkProspect"),
    verb("change-prospect", "updateProspect"),
    verb("targeting", "getOutreachTargeting"),
    verb("save-targeting", "saveOutreachTargeting"),
    verb("blocked", "listBlockedDomains"),
    taking("block", "blockDomains", &["domains"]),
    taking("unblock", "unblockDomains", &["domains"]),
    verb("contacts", "listProspectContacts"),
    verb("find-contacts", "refreshProspectContacts"),
    verb("sender", "getOutreachSender"),
    verb("save-sender", "saveOutreachSender"),
    verb("pitches", "listPitches"),
    verb("pitch", "getPitch"),
    taking("prepare", "preparePitch", &["prospectId"]),
    verb("change-pitch", "updatePitch"),
    verb("draft", "submitPitchDraft"),
    verb("write", "writePitch"),
    taking("approve", "approvePitch", &["contentHash"]),
    verb("approve-several", "approvePitches"),
    verb("handoff", "getPitchHandoff"),
    verb("sent", "recordPitchSent"),
    verb("skip", "skipPitch"),
    verb("threads", "listOutreachThreads"),
    verb("thread", "getOutreachThread"),
    verb("change-thread", "updateOutreachThread"),
    taking("reply", "recordOutreachReply", &["text"]),
    verb("remove-reply", "deleteOutreachReply"),
    verb("follow-up", "prepareFollowUp"),
    verb("answer", "draftOutreachReply"),
    taking("redirect", "redirectOutreachThread", &["recipient"]),
    verb("check-mention", "checkOutreachPlacement"),
    verb("follow-ups", "getFollowUpSettings"),
    verb("save-follow-ups", "saveFollowUpSettings"),
    verb("report", "getOutreachReport"),
];

/// `pinler submit`.
pub(crate) const SUBMIT: &[Verb] = &[
    verb("list", "listSubmissions"),
    verb("summary", "getSubmissionSummary"),
    verb("readiness", "getSubmissionReadiness"),
    taking("search", "searchDestinations", &["q"]),
    verb("recommend", "recommendDestinations"),
    verb("candidates", "listDestinationCandidates"),
    verb("found", "listFoundDestinations"),
    verb("authority", "getCampaignAuthority"),
    verb("local", "getLocalListings"),
    verb("local-business", "saveBusinessDetails"),
    taking("local-add", "addLocalListing", &["url"]),
    verb("local-check", "checkLocalListings"),
    verb("local-remove", "removeLocalListing"),
    taking("prepare", "prepareSubmission", &["destinationId"]),
    verb("show", "getSubmission"),
    verb("approve", "approveSubmission"),
    verb("send", "sendSubmission"),
    verb("check", "checkSubmission"),
    verb("link-back", "checkSubmissionLinkBack"),
    taking("done", "recordSubmissionResult", &["submissionId", "url"]),
    verb("skip", "skipSubmission"),
    verb("withdraw", "withdrawSubmission"),
    verb("report", "getSubmissionReport"),
    verb("profile", "getProductProfile"),
    verb("campaign", "getSubmissionCampaign"),
    verb("plan", "saveSubmissionCampaign"),
    taking(
        "target",
        "decideCampaignTarget",
        &["destinationId", "decision"],
    ),
    verb("approve-targets", "approveCampaignTargets"),
    taking("copy-campaign", "copySubmissionCampaign", &["projectIds"]),
    verb("overview", "getSubmissionsOverview"),
];

/// `pinler press`: the press releases of a project. Pinler sends none of them.
pub(crate) const PRESS: &[Verb] = &[
    verb("list", "listPressReleases"),
    taking("start", "createPressRelease", &["kind"]),
    verb("show", "getPressRelease"),
    verb("change", "updatePressRelease"),
    verb("approve", "approvePressRelease"),
    verb("export", "exportPressRelease"),
    verb("archive", "archivePressRelease"),
    verb("restore", "restorePressRelease"),
    verb("distribution", "getPressDistribution"),
    taking("pickup-add", "addPressPickup", &["url"]),
    verb("pickups-check", "checkPressPickups"),
    verb("pickup-remove", "removePressPickup"),
    taking("journalists", "findJournalists", &["urls"]),
];

/// `pinler content`.
pub(crate) const CONTENT: &[Verb] = &[
    verb("settings", "getContentSettings"),
    verb("save-settings", "saveContentSettings"),
    verb("queue", "getContentQueue"),
    verb("headlines", "listContentHeadlines"),
    verb("headline", "getContentHeadline"),
    taking("add", "addContentHeadlines", &["headlines"]),
    verb("suggest", "suggestContentHeadlines"),
    verb("change", "updateContentHeadline"),
    verb("schedule", "scheduleContentHeadline"),
    verb("decline", "declineContentHeadline"),
    verb("brief", "getArticleBrief"),
    verb("price", "priceContentArticle"),
    verb("write", "writeContentArticle"),
    verb("writing", "getContentWriting"),
    verb("articles", "listContentArticles"),
    verb("show", "getContentArticle"),
    verb("draft", "submitArticleDraft"),
    verb("edit", "updateContentArticle"),
    verb("versions", "listContentArticleVersions"),
    verb("version", "getContentArticleVersion"),
    verb("restore", "restoreContentArticleVersion"),
    verb("set-tool", "setContentArticleTool"),
    verb("remove-tool", "removeContentArticleTool"),
    verb("price-tool", "priceContentArticleTool"),
    verb("write-tool", "writeContentArticleTool"),
    taking("approve", "approveContentArticle", &["contentHash"]),
    taking("publish", "publishContentArticle", &["contentHash"]),
    verb("unpublish", "unpublishContentArticle"),
    verb("published", "listPublishedContent"),
    verb("read", "getPublishedContent"),
    verb("site", "getContentSite"),
    verb("save-site", "updateContentSite"),
    verb("webhooks", "listContentWebhooks"),
    taking("add-webhook", "createContentWebhook", &["url"]),
    verb("change-webhook", "updateContentWebhook"),
    verb("remove-webhook", "removeContentWebhook"),
    verb("deliveries", "listContentDeliveries"),
    verb("resend", "retryContentDelivery"),
    verb("export", "exportContent"),
    verb("writers", "listContentWriters"),
];

/// `pinler models`: which model does which kind of work. Choosing is for an owner who signed in, never for a key.
pub(crate) const MODELS: &[Verb] = &[
    verb("list", "listModels"),
    verb("choices", "readModelChoices"),
    verb("choose", "saveModelChoices"),
];

/// `pinler report`.
pub(crate) const REPORT: &[Verb] = &[
    verb("overview", "readProjectOverview"),
    verb("portfolio", "readPortfolio"),
    verb("dashboard", "getDashboard"),
    verb("list", "listProjectReports"),
    verb("show", "getProjectReport"),
    verb("actions", "listActions"),
    verb("audits", "listAuditHistory"),
    verb("estimates", "listEstimates"),
    verb("usage", "tenantUsage"),
    verb("submissions", "getSubmissionReport"),
];

/// `pinler site-data`: search, visits and public social accounts of a project.
pub(crate) const SITE_DATA: &[Verb] = &[
    verb("search", "listSearchPerformance"),
    verb("movers", "listSearchMovers"),
    verb("opportunities", "listSearchOpportunities"),
    verb("send-opportunities", "sendSearchOpportunities"),
    verb("visits", "listVisits"),
    verb("answer-engines", "listAnswerEngineVisits"),
    verb("index", "listIndexStates"),
    verb("inspect", "inspectPages"),
    verb("sources", "listSiteDataSources"),
    taking("properties", "listSiteDataProperties", &["pluginId"]),
    taking("connect", "connectSiteData", &["pluginId"]),
    taking("disconnect", "disconnectSiteData", &["pluginId"]),
    verb("import", "startSiteDataImport"),
    verb("status", "getSiteDataStatus"),
    verb("brand-terms", "getSiteDataBrandTerms"),
    verb("save-brand-terms", "saveSiteDataBrandTerms"),
    verb("social", "getSocialReport"),
    verb("discover-social", "discoverSocialAccounts"),
    verb("refresh-due-social", "refreshDueSocialAccounts"),
    verb("add-social", "addSocialAccount"),
    taking("edit-social", "updateSocialAccount", &["profileId"]),
    taking("refresh-social", "refreshSocialAccount", &["profileId"]),
    taking("remove-social", "removeSocialAccount", &["profileId"]),
];

/// `pinler visibility`: what answer engines say about a brand. What only an owner may do in the app is not here.
pub(crate) const VISIBILITY: &[Verb] = &[
    verb("figures", "getVisibilityOverview"),
    verb("trend", "getVisibilityTrend"),
    taking("breakdown", "getVisibilityBreakdown", &["by"]),
    verb("answers", "listVisibilityAnswers"),
    verb("answer", "getVisibilityAnswer"),
    verb("tone", "getVisibilityTone"),
    verb("statements", "listVisibilityStatements"),
    verb("sources", "getVisibilitySources"),
    verb("pages", "listVisibilityCitedPages"),
    verb("source-changes", "listVisibilitySourceChanges"),
    verb("steadiness", "getVisibilitySourceStability"),
    verb("channels", "getVisibilityChannels"),
    verb("flow", "getVisibilitySourceFlow"),
    verb("communities", "listVisibilityCommunities"),
    verb("gaps", "listVisibilityGaps"),
    verb("to-ask", "listVisibilityPagesToAsk"),
    verb("mark-source", "markVisibilityDomain"),
    verb("source-kind", "setVisibilitySourceKind"),
    verb("searches", "getVisibilitySearches"),
    verb("extras", "getVisibilityExtras"),
    verb("setup", "startVisibilitySetup"),
    verb("setup-draft", "getVisibilitySetup"),
    verb("setup-models", "listVisibilitySetupModels"),
    verb("brand", "getVisibilityBrand"),
    verb("save-brand", "saveVisibilityBrand"),
    verb("companies", "listVisibilityCompanies"),
    verb("save-company", "saveVisibilityCompany"),
    verb("merge-companies", "mergeVisibilityCompanies"),
    verb("remove-company", "removeVisibilityCompany"),
    verb("found-companies", "listVisibilityFoundCompanies"),
    verb("personas", "listPersonas"),
    verb("save-persona", "savePersona"),
    verb("markets", "listMarkets"),
    verb("save-markets", "saveMarkets"),
    verb("engines", "listVisibilityEngines"),
    verb("save-engines", "saveVisibilityEngines"),
    verb("month-cost", "projectVisibilityCost"),
    verb("prompts", "listVisibilityPrompts"),
    taking("add-prompt", "addVisibilityPrompt", &["text"]),
    verb("add-variant", "addVisibilityVariant"),
    verb("change-prompt", "updateVisibilityPrompt"),
    verb("paste", "pasteVisibilityPrompts"),
    verb("suggest", "suggestVisibilityPrompts"),
    verb("translate", "translateVisibilityPrompt"),
    verb("volume", "getPromptVolume"),
    verb("price", "priceVisibilityRun"),
    verb("run", "runVisibilityNow"),
    verb("slots", "listVisibilitySlots"),
    verb("status", "getVisibilityStatus"),
    verb("cost", "getVisibilitySpend"),
    verb("judge", "getJudgeReport"),
    verb("judge-cost", "getVisibilityCost"),
    verb("comments", "listVisibilityComments"),
    verb("comment", "addVisibilityComment"),
    verb("change-comment", "changeVisibilityComment"),
    verb("remove-comment", "removeVisibilityComment"),
    verb("settings", "getVisibilitySettings"),
    verb("leaving", "previewVisibilityLeaving"),
    verb("pause", "pauseVisibility"),
    verb("resume", "resumeVisibility"),
    verb("imports", "listVisibilityImports"),
    verb("import", "addVisibilityImport"),
    verb("stop-import", "removeVisibilityImport"),
    verb("export", "exportVisibilityAnswers"),
    verb("feed", "readVisibilityFeed"),
    verb("day-feed", "readVisibilityDayFeed"),
];

/// `pinler toolbox`: what `pinler tools` and `pinler run` leave out.
pub(crate) const TOOLBOX: &[Verb] = &[
    verb("price", "priceTool"),
    verb("runs", "listToolRuns"),
    verb("show-run", "getToolRun"),
    verb("file", "getToolRunFile"),
    verb("run-tool", "runTool"),
    verb("run-job", "runJob"),
    verb("budget", "getToolBudget"),
    verb("set-budget", "setToolBudget"),
    verb("recipes", "listRecipes"),
    verb("recipe", "describeRecipe"),
    verb("plan", "planRecipe"),
    verb("run-recipe", "runRecipe"),
    verb("recipe-runs", "listRecipeRuns"),
    verb("recipe-run", "getRecipeRun"),
    verb("own", "listOwnTools"),
    verb("draft-own", "draftOwnTools"),
    verb("set-own", "setOwnTools"),
    verb("remove-own", "removeOwnTools"),
    verb("connections", "listToolConnections"),
    verb("connection", "getToolConnection"),
    verb("connect", "setToolConnection"),
    verb("check-connection", "checkToolConnection"),
    verb("disconnect", "removeToolConnection"),
    verb("people", "getPeopleSearch"),
    verb("set-people", "setPeopleSearch"),
];

/// `pinler do-not-write`: whom a project never writes to. Only an owner takes somebody off again, in person.
pub(crate) const DO_NOT_WRITE: &[Verb] = &[
    verb("list", "listDoNotWrite"),
    taking("check", "checkDoNotWrite", &["addresses"]),
    taking("add", "addDoNotWrite", &["entries"]),
    verb("lift", "liftDoNotWrite"),
];

/// `pinler chat`: conversations with the model of the workspace, which works with the tools of the caller.
pub(crate) const CHAT: &[Verb] = &[
    verb("setup", "getChatSetup"),
    verb("list", "listChats"),
    verb("new", "createChat"),
    verb("show", "getChat"),
    verb("ask", "sendChatMessage"),
    verb("decide", "decideChatStep"),
    verb("stop", "stopChat"),
    verb("delete", "deleteChat"),
];

/// Runs a verb of a group, or lists the verbs.
pub(crate) fn run(session: &Session, group: &str, verbs: &[Verb], words: &[String]) -> Outcome {
    let Some((first, rest)) = words.split_first() else {
        return session.show(&listed(session, group, verbs));
    };
    if matches!(first.as_str(), "--help" | "-h" | "help") {
        return session.show(&listed(session, group, verbs));
    }
    let Some(verb) = verbs.iter().find(|verb| verb.name == first) else {
        let names = verbs.iter().map(|verb| verb.name);
        let near = crate::document::operation::closest(first, names);
        let failure = Failure::usage(format!("`pinler {group}` has no `{first}`."));
        let failure = match near.first() {
            Some(near) => failure.next(format!("Did you mean `pinler {group} {near}`?")),
            None => failure,
        };
        return Err(failure.next(format!("`pinler {group}` lists what it does.")));
    };
    let words = with_names(verb, rest);
    api::by_name(session, verb.operation, &words)
}

/// Words without a flag become the values the verb takes that way, then the values of the path.
fn with_names(verb: &Verb, words: &[String]) -> Vec<String> {
    let mut typed = Vec::new();
    let mut names = verb.alone.iter();
    let mut words = words.iter();
    while let Some(word) = words.next() {
        if word.starts_with('-') {
            typed.push(word.clone());
            let takes_value = !word.contains('=') && !is_switch(word);
            if takes_value {
                typed.extend(words.next().cloned());
            }
            continue;
        }
        match names.next() {
            Some(name) => typed.push(format!("--field={name}={word}")),
            None => typed.push(word.clone()),
        }
    }
    typed
}

/// Flags of the program that take no value. Other flags of an operation may, and their value is kept beside them.
fn is_switch(word: &str) -> bool {
    matches!(
        word,
        "--all" | "--dry-run" | "--yes" | "-y" | "--help" | "-h"
    )
}

fn listed(session: &Session, group: &str, verbs: &[Verb]) -> Report {
    let summaries = api::summaries(session);
    let mut table = Table::new(&["Command", "What it does"]);
    let mut entries = Vec::new();
    for verb in verbs {
        let summary = summaries
            .iter()
            .find(|(name, _)| name == verb.operation)
            .map_or_default(|(_, summary)| summary.clone());
        table.row([format!("pinler {group} {}", verb.name), summary.clone()]);
        entries.push(json!({
            "command": format!("{group} {}", verb.name),
            "operation": verb.operation,
            "summary": summary,
        }));
    }
    let mut report = Report::list(entries).block(Block::Table(table));
    report.ids = verbs.iter().map(|verb| verb.name.to_owned()).collect();
    report.block(Block::Gap).line(format!(
        "Each takes the values of its operation: `pinler {group} VERB --help`, or `pinler api {} --help`.",
        verbs.first().map_or_default(|verb| kebab(verb.operation))
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::operation::tests::old;

    #[test]
    fn every_verb_is_an_operation_of_the_document() {
        let document = old();
        // An operation the new server added, such as the readiness of the product site, is only in its own document.
        let added = crate::document::operation::tests::new();
        for verbs in [PROJECTS, RUNS, MENTIONS, SUBMIT, PRESS, CONTENT, REPORT] {
            for verb in verbs {
                let found = document
                    .named(verb.operation)
                    .or_else(|| added.named(verb.operation));
                assert!(found.is_some(), "{} is not in the document", verb.operation);
            }
        }
    }

    #[test]
    fn every_verb_of_the_parts_that_came_later_is_an_operation_of_the_new_document() {
        let document = crate::document::operation::tests::new();
        let groups = [TOOLBOX, SITE_DATA, CHAT, MODELS, VISIBILITY, DO_NOT_WRITE];
        for verb in groups.into_iter().flatten() {
            let found = document.named(verb.operation);
            assert!(found.is_some(), "{} is not in the document", verb.operation);
        }
    }

    #[test]
    fn every_operation_of_the_visibility_module_has_a_verb_or_is_for_an_owner_in_the_app() {
        // How long answers are kept, and that all of them go, is decided by an owner on the settings page.
        let in_the_app = ["saveVisibilitySettings", "deleteVisibility"];
        let document = crate::document::operation::tests::new();
        let operations = document.operations.iter();
        let of_module = operations.filter(|one| one.path.contains("/visibility"));
        let mut without: Vec<&str> = of_module
            .map(|one| one.name.as_str())
            .filter(|name| !in_the_app.contains(name))
            .filter(|name| !VISIBILITY.iter().any(|verb| verb.operation == *name))
            .collect();
        without.sort_unstable();
        assert_eq!(without, Vec::<&str>::new());
    }

    #[test]
    fn words_without_a_flag_take_the_names_of_the_verb() {
        let prepare = SUBMIT
            .iter()
            .find(|verb| verb.name == "prepare")
            .expect("there");
        let words: Vec<String> = ["awesome-list", "--section", "Tools", "--yes"]
            .iter()
            .map(|word| (*word).to_owned())
            .collect();
        assert_eq!(
            with_names(prepare, &words),
            [
                "--field=destinationId=awesome-list",
                "--section",
                "Tools",
                "--yes"
            ]
        );
    }
}

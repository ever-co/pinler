// SPDX-License-Identifier: Apache-2.0
// Made from contracts/openapi/pinler-api.v1.json. Change the document, then run "pnpm --filter @ever-pinler/runtime-api-generator generate".
import { file, operation } from '../operation.ts';
import type { operations } from './schema.ts';

/** Join a workspace with an invitation link */
export const acceptWorkspaceInvitation = /* @__PURE__ */ operation<operations['acceptWorkspaceInvitation']>('POST', '/v1/invitations/accept');

/** Add a company */
export const addCompany = /* @__PURE__ */ operation<operations['addCompany']>('POST', '/v1/projects/{id}/companies');

/** Write a note about a company */
export const addCompanyNote = /* @__PURE__ */ operation<operations['addCompanyNote']>('POST', '/v1/projects/{id}/companies/{companyId}/notes');

/** Add headlines to the writing queue */
export const addContentHeadlines = /* @__PURE__ */ operation<operations['addContentHeadlines']>('POST', '/v1/projects/{id}/content/headlines');

/** Put people or companies on the list */
export const addDoNotWrite = /* @__PURE__ */ operation<operations['addDoNotWrite']>('POST', '/v1/projects/{id}/do-not-write');

/** Add a local listing of the business */
export const addLocalListing = /* @__PURE__ */ operation<operations['addLocalListing']>('POST', '/v1/projects/{id}/local-listings');

/** Add a field to a project */
export const addPeopleField = /* @__PURE__ */ operation<operations['addPeopleField']>('POST', '/v1/projects/{id}/people/fields');

/** Add a person */
export const addPerson = /* @__PURE__ */ operation<operations['addPerson']>('POST', '/v1/projects/{id}/people');

/** Write a note about a person */
export const addPersonNote = /* @__PURE__ */ operation<operations['addPersonNote']>('POST', '/v1/projects/{id}/people/{personId}/notes');

/** Add a source to a person */
export const addPersonSource = /* @__PURE__ */ operation<operations['addPersonSource']>('POST', '/v1/projects/{id}/people/{personId}/sources');

/** Adds an account of a plugin beside the first one, such as the account of another client. */
export const addPluginAccount = /* @__PURE__ */ operation<operations['addPluginAccount']>('POST', '/v1/platform/plugins/{id}/accounts');

/** Follow a page where a press release went live */
export const addPressPickup = /* @__PURE__ */ operation<operations['addPressPickup']>('POST', '/v1/projects/{id}/press-releases/{releaseId}/pickups');

/** Track a public profile for the project or a named competitor. Starts paid daily reads within the workspace limit. */
export const addSocialAccount = /* @__PURE__ */ operation<operations['addSocialAccount']>('POST', '/v1/projects/{projectId}/site-data/social');

/** Write a comment on a prompt or an answer */
export const addVisibilityComment = /* @__PURE__ */ operation<operations['addVisibilityComment']>('POST', '/v1/projects/{id}/visibility/comments');

/** Start to import the answers a source keeps of a project */
export const addVisibilityImport = /* @__PURE__ */ operation<operations['addVisibilityImport']>('POST', '/v1/projects/{id}/visibility/imports');

/** Add a prompt to a project */
export const addVisibilityPrompt = /* @__PURE__ */ operation<operations['addVisibilityPrompt']>('POST', '/v1/projects/{id}/visibility/prompts');

/** Add a variant to a prompt */
export const addVisibilityVariant = /* @__PURE__ */ operation<operations['addVisibilityVariant']>('POST', '/v1/projects/{id}/visibility/prompts/{promptId}/variants');

/** Save missing watch checks without running a measurement */
export const applyResearchPack = /* @__PURE__ */ operation<operations['applyResearchPack']>('POST', '/v1/projects/{id}/packs/{packId}/apply');

/** Authorize this project's counts under an explicit shareable label */
export const approveAgencySource = /* @__PURE__ */ operation<operations['approveAgencySource']>('POST', '/v1/projects/{id}/agency-approvals');

/** Approve every proposed target of the campaign */
export const approveCampaignTargets = /* @__PURE__ */ operation<operations['approveCampaignTargets']>('POST', '/v1/projects/{id}/submission-campaign/approve-all');

/** Approve the article content that was read */
export const approveContentArticle = /* @__PURE__ */ operation<operations['approveContentArticle']>('POST', '/v1/projects/{id}/content/articles/{articleId}/approve');

/** Approve a pitch */
export const approvePitch = /* @__PURE__ */ operation<operations['approvePitch']>('POST', '/v1/projects/{id}/pitches/{pitchId}/approve');

/** Approve several pitches at once */
export const approvePitches = /* @__PURE__ */ operation<operations['approvePitches']>('POST', '/v1/projects/{id}/pitches/approve');

/** Approve the exact release that was read */
export const approvePressRelease = /* @__PURE__ */ operation<operations['approvePressRelease']>('POST', '/v1/projects/{id}/press-releases/{releaseId}/approve');

/** Approve the exact version a person reviewed */
export const approveSubmission = /* @__PURE__ */ operation<operations['approveSubmission']>('POST', '/v1/projects/{id}/submissions/{submissionId}/approve');

/** Approve the versions of a template that were read */
export const approveTemplate = /* @__PURE__ */ operation<operations['approveTemplate']>('POST', '/v1/projects/{id}/templates/{templateId}/approve');

/** Archive a press release */
export const archivePressRelease = /* @__PURE__ */ operation<operations['archivePressRelease']>('POST', '/v1/projects/{id}/press-releases/{releaseId}/archive');

/** Take templates out of the list */
export const archiveTemplates = /* @__PURE__ */ operation<operations['archiveTemplates']>('POST', '/v1/projects/{id}/templates/archive');

/** Block domains */
export const blockDomains = /* @__PURE__ */ operation<operations['blockDomains']>('POST', '/v1/projects/{id}/outreach/blocked-domains');

/** Read the configured browser sign-in methods */
export const browserSignInMethods = /* @__PURE__ */ operation<operations['browserSignInMethods']>('GET', '/v1/auth/methods');

/** Read the active browser account and its workspace assignment */
export const browserWorkspaceMember = /* @__PURE__ */ operation<operations['browserWorkspaceMember']>('GET', '/v1/auth/session');

/** Change a comment */
export const changeVisibilityComment = /* @__PURE__ */ operation<operations['changeVisibilityComment']>('PUT', '/v1/projects/{id}/visibility/comments/{commentId}');

/** Change the role of someone who joined the current workspace */
export const changeWorkspaceMemberRole = /* @__PURE__ */ operation<operations['changeWorkspaceMemberRole']>('PATCH', '/v1/workspace/members/{userId}');

/** Read a cited page */
export const checkCitedPage = /* @__PURE__ */ operation<operations['checkCitedPage']>('POST', '/v1/projects/{id}/cited-pages/{pageId}/check');

/** Ask whether somebody may be written to */
export const checkDoNotWrite = /* @__PURE__ */ operation<operations['checkDoNotWrite']>('POST', '/v1/projects/{id}/do-not-write/check');

/** Check the local listings of the business */
export const checkLocalListings = /* @__PURE__ */ operation<operations['checkLocalListings']>('POST', '/v1/projects/{id}/local-listings/check');

/** Check the placement page */
export const checkOutreachPlacement = /* @__PURE__ */ operation<operations['checkOutreachPlacement']>('POST', '/v1/projects/{id}/outreach/{threadId}/check');

/** Check the pages where a press release went live */
export const checkPressPickups = /* @__PURE__ */ operation<operations['checkPressPickups']>('POST', '/v1/projects/{id}/press-releases/{releaseId}/pickups/check');

/** Look for the ownership record and tag again */
export const checkProjectOwnership = /* @__PURE__ */ operation<operations['checkProjectOwnership']>('POST', '/v1/projects/{id}/ownership/check');

/** Read a mention prospect */
export const checkProspect = /* @__PURE__ */ operation<operations['checkProspect']>('POST', '/v1/projects/{id}/prospects/{prospectId}/check');

/** Check the saved keys of a provider */
export const checkProvider = /* @__PURE__ */ operation<operations['checkProvider']>('POST', '/v1/providers/{providerId}/check');

/** Check where a sent entry stands on GitHub, on the MCP registry or on a listing page */
export const checkSubmission = /* @__PURE__ */ operation<operations['checkSubmission']>('POST', '/v1/projects/{id}/submissions/{submissionId}/check');

/** Read the product's own page for the badge or link back a destination wants */
export const checkSubmissionLinkBack = /* @__PURE__ */ operation<operations['checkSubmissionLinkBack']>('POST', '/v1/projects/{id}/submissions/{submissionId}/link-back');

/** Check the text of a template in one language */
export const checkTemplateText = /* @__PURE__ */ operation<operations['checkTemplateText']>('POST', '/v1/projects/{id}/templates/{templateId}/texts/{language}/check');

/** Check the connection to a service */
export const checkToolConnection = /* @__PURE__ */ operation<operations['checkToolConnection']>('POST', '/v1/toolbox/connections/{service}/check');

/** Keep which plan of the destination the person picked */
export const chooseSubmissionPlan = /* @__PURE__ */ operation<operations['chooseSubmissionPlan']>('PUT', '/v1/projects/{id}/submissions/{submissionId}/plan');

/** Compare observed answer cohorts across two UTC date windows */
export const compareAnswerCohorts = /* @__PURE__ */ operation<operations['compareAnswerCohorts']>('GET', '/v1/projects/{id}/answer-cohorts');

/** Compare two audits of the same scope */
export const compareAuditHistory = /* @__PURE__ */ operation<operations['compareAuditHistory']>('GET', '/v1/projects/{id}/audit-history/{baselineId}/compare/{currentId}');

/** Compare two completed measurements */
export const compareRuns = /* @__PURE__ */ operation<operations['compareRuns']>('GET', '/v1/projects/{id}/runs/{runId}/compare/{baselineId}');

/** Compare a version of a template with an older one */
export const compareTemplateVersions = /* @__PURE__ */ operation<operations['compareTemplateVersions']>('GET', '/v1/projects/{id}/templates/{templateId}/versions/{versionId}/compare');

/** Connect a GitHub account with a classic token */
export const connectGitHub = /* @__PURE__ */ operation<operations['connectGitHub']>('PUT', '/v1/github-connection');

/** Connect a property of a source to a project */
export const connectSiteData = /* @__PURE__ */ operation<operations['connectSiteData']>('PUT', '/v1/projects/{projectId}/site-data/connections/{pluginId}');

/** Copy the product's campaign to other projects */
export const copySubmissionCampaign = /* @__PURE__ */ operation<operations['copySubmissionCampaign']>('POST', '/v1/projects/{id}/submission-campaign/copies');

/** Copy a template in its project */
export const copyTemplate = /* @__PURE__ */ operation<operations['copyTemplate']>('POST', '/v1/projects/{id}/templates/{templateId}/copy');

/** Copy templates of another project into this one */
export const copyTemplatesFromProject = /* @__PURE__ */ operation<operations['copyTemplatesFromProject']>('POST', '/v1/projects/{id}/templates/copy-from');

/** Create a report without any source approvals */
export const createAgencyReport = /* @__PURE__ */ operation<operations['createAgencyReport']>('POST', '/v1/projects/{id}/agency-reports');

/** Opt into future qualifying checks for a trigger and sink */
export const createAlertRule = /* @__PURE__ */ operation<operations['createAlertRule']>('POST', '/v1/projects/{id}/alert-rules');

/** Save an evidence-linked brief from a completed run */
export const createBrief = /* @__PURE__ */ operation<operations['createBrief']>('POST', '/v1/projects/{id}/briefs');

/** Begin a conversation */
export const createChat = /* @__PURE__ */ operation<operations['createChat']>('POST', '/v1/chats');

/** Add a webhook */
export const createContentWebhook = /* @__PURE__ */ operation<operations['createContentWebhook']>('POST', '/v1/projects/{id}/content/webhooks');

/** Start a press release */
export const createPressRelease = /* @__PURE__ */ operation<operations['createPressRelease']>('POST', '/v1/projects/{id}/press-releases');

/** Create a research project */
export const createProject = /* @__PURE__ */ operation<operations['createProject']>('POST', '/v1/projects');

/** Save a named report with validated filters */
export const createSavedView = /* @__PURE__ */ operation<operations['createSavedView'], 'optional'>('POST', '/v1/projects/{id}/saved-views');

/** Schedule a research operation */
export const createSchedule = /* @__PURE__ */ operation<operations['createSchedule'], 'optional'>('POST', '/v1/projects/{id}/schedules');

/** Make an empty template */
export const createTemplate = /* @__PURE__ */ operation<operations['createTemplate']>('POST', '/v1/projects/{id}/templates');

/** Approve or drop one campaign target */
export const decideCampaignTarget = /* @__PURE__ */ operation<operations['decideCampaignTarget']>('POST', '/v1/projects/{id}/submission-campaign/targets');

/** Say yes or no to a step that waits */
export const decideChatStep = /* @__PURE__ */ operation<operations['decideChatStep']>('POST', '/v1/chats/{id}/steps/{step}');

/** Take a suggested or scheduled headline out of the plan */
export const declineContentHeadline = /* @__PURE__ */ operation<operations['declineContentHeadline']>('POST', '/v1/projects/{id}/content/headlines/{headlineId}/decline');

/** Delete one conversation */
export const deleteChat = /* @__PURE__ */ operation<operations['deleteChat']>('DELETE', '/v1/chats/{id}');

/** Delete a crawl that is over */
export const deleteCrawl = /* @__PURE__ */ operation<operations['deleteCrawl']>('DELETE', '/v1/crawls/{crawlId}');

/** Delete a pasted reply */
export const deleteOutreachReply = /* @__PURE__ */ operation<operations['deleteOutreachReply']>('DELETE', '/v1/projects/{id}/outreach/{threadId}/replies/{replyId}');

/** Delete a template with its drafts */
export const deleteTemplate = /* @__PURE__ */ operation<operations['deleteTemplate']>('DELETE', '/v1/projects/{id}/templates/{templateId}');

/** Delete what a project tracked */
export const deleteVisibility = /* @__PURE__ */ operation<operations['deleteVisibility']>('DELETE', '/v1/projects/{id}/visibility');

/** Read the roles a visitor can open on a demo installation */
export const demoRoles = /* @__PURE__ */ operation<operations['demoRoles']>('GET', '/v1/demo');

/** Read one job */
export const describeJob = /* @__PURE__ */ operation<operations['describeJob']>('GET', '/v1/toolbox/jobs/{id}');

/** Read one recipe */
export const describeRecipe = /* @__PURE__ */ operation<operations['describeRecipe']>('GET', '/v1/toolbox/recipes/{id}');

/** Read one tool */
export const describeTool = /* @__PURE__ */ operation<operations['describeTool']>('GET', '/v1/toolbox/tools/{id}');

/** Turn off the public listing badge at once */
export const disableListingBadge = /* @__PURE__ */ operation<operations['disableListingBadge']>('DELETE', '/v1/projects/{id}/submissions/badge');

/** Discard the draft of a template in one language */
export const discardTemplateText = /* @__PURE__ */ operation<operations['discardTemplateText']>('DELETE', '/v1/projects/{id}/templates/{templateId}/texts/{language}');

/** Forget the connected GitHub account */
export const disconnectGitHub = /* @__PURE__ */ operation<operations['disconnectGitHub']>('DELETE', '/v1/github-connection');

/** Disable a tenant connection and forget its stored credentials */
export const disconnectProvider = /* @__PURE__ */ operation<operations['disconnectProvider']>('DELETE', '/v1/providers/{providerId}/settings');

/** Disconnect a source from a project */
export const disconnectSiteData = /* @__PURE__ */ operation<operations['disconnectSiteData']>('DELETE', '/v1/projects/{projectId}/site-data/connections/{pluginId}');

/** Find candidate social profiles on a public website without starting tracking. */
export const discoverSocialAccounts = /* @__PURE__ */ operation<operations['discoverSocialAccounts']>('POST', '/v1/projects/{projectId}/site-data/social/discover');

/** Prepare an answer to a reply */
export const draftOutreachReply = /* @__PURE__ */ operation<operations['draftOutreachReply']>('POST', '/v1/projects/{id}/outreach/{threadId}/reply-draft');

/** Draft the files of a service from its OpenAPI document */
export const draftOwnTools = /* @__PURE__ */ operation<operations['draftOwnTools']>('POST', '/v1/toolbox/own-tools/{service}/draft');

/** Turn on the public listing badge, or replace its address */
export const enableListingBadge = /* @__PURE__ */ operation<operations['enableListingBadge']>('POST', '/v1/projects/{id}/submissions/badge');

/** Save a project estimate of the planned supplier usage */
export const estimateCost = /* @__PURE__ */ operation<operations['estimateCost']>('POST', '/v1/projects/{id}/estimates');

/** Export a press release as Markdown, HTML or plain text */
export const exportPressRelease = /* @__PURE__ */ operation<operations['exportPressRelease']>('GET', '/v1/projects/{id}/press-releases/{releaseId}/export');

/** Export the answers of a project */
export const exportVisibilityAnswers = /* @__PURE__ */ operation<operations['exportVisibilityAnswers']>('GET', '/v1/projects/{id}/visibility/export');

/** Find companies of a project */
export const findCompanies = /* @__PURE__ */ operation<operations['findCompanies']>('POST', '/v1/projects/{id}/companies/search');

/** Find jobs */
export const findJobs = /* @__PURE__ */ operation<operations['findJobs']>('GET', '/v1/toolbox/jobs');

/** Find the journalists of news articles */
export const findJournalists = /* @__PURE__ */ operation<operations['findJournalists']>('POST', '/v1/projects/{id}/journalists');

/** Find people of a project */
export const findPeople = /* @__PURE__ */ operation<operations['findPeople']>('POST', '/v1/projects/{id}/people/search');

/** Find tools */
export const findTools = /* @__PURE__ */ operation<operations['findTools']>('GET', '/v1/toolbox/tools');

/** Read aggregate coverage for active project approvals */
export const getAgencyCoverage = /* @__PURE__ */ operation<operations['getAgencyCoverage']>('GET', '/v1/projects/{id}/agency-reports/{reportId}/summary');

/** Read what an article for this headline must follow */
export const getArticleBrief = /* @__PURE__ */ operation<operations['getArticleBrief']>('GET', '/v1/projects/{id}/content/headlines/{headlineId}/brief');

/** Read the campaign of an audit */
export const getAuditCampaign = /* @__PURE__ */ operation<operations['getAuditCampaign']>('GET', '/v1/projects/{id}/audit-campaign');

/** Read the buyer questions */
export const getBuyerQuestions = /* @__PURE__ */ operation<operations['getBuyerQuestions']>('GET', '/v1/projects/{id}/buyer-questions');

/** Follow the product site since the campaign started */
export const getCampaignAuthority = /* @__PURE__ */ operation<operations['getCampaignAuthority']>('GET', '/v1/projects/{id}/submissions/campaign/authority');

/** Read one conversation */
export const getChat = /* @__PURE__ */ operation<operations['getChat']>('GET', '/v1/chats/{id}');

/** Where you keep the chat */
export const getChatPanel = /* @__PURE__ */ operation<operations['getChatPanel']>('GET', '/v1/chat/panel');

/** What the chat can do here */
export const getChatSetup = /* @__PURE__ */ operation<operations['getChatSetup']>('GET', '/v1/chat/setup');

/** Get a company */
export const getCompany = /* @__PURE__ */ operation<operations['getCompany']>('GET', '/v1/projects/{id}/companies/{companyId}');

/** Read an article with its body, checks and structured data */
export const getContentArticle = /* @__PURE__ */ operation<operations['getContentArticle']>('GET', '/v1/projects/{id}/content/articles/{articleId}');

/** Open the page the mini-tool of an article runs in */
export const getContentArticleToolPage = /* @__PURE__ */ file<operations['getContentArticleToolPage']>('/v1/projects/{id}/content/articles/{articleId}/tool/page');

/** Read one saved version of an article */
export const getContentArticleVersion = /* @__PURE__ */ operation<operations['getContentArticleVersion']>('GET', '/v1/projects/{id}/content/articles/{articleId}/versions/{revision}');

/** Read one headline */
export const getContentHeadline = /* @__PURE__ */ operation<operations['getContentHeadline']>('GET', '/v1/projects/{id}/content/headlines/{headlineId}');

/** Read the writing queue in the order articles will be written */
export const getContentQueue = /* @__PURE__ */ operation<operations['getContentQueue']>('GET', '/v1/projects/{id}/content/queue');

/** Read what articles cover, what they avoid and how often they are written */
export const getContentSettings = /* @__PURE__ */ operation<operations['getContentSettings']>('GET', '/v1/projects/{id}/content/settings');

/** Read where the site shows its articles */
export const getContentSite = /* @__PURE__ */ operation<operations['getContentSite']>('GET', '/v1/projects/{id}/content/site');

/** Read how Pinler's writing of this headline is going */
export const getContentWriting = /* @__PURE__ */ operation<operations['getContentWriting']>('GET', '/v1/projects/{id}/content/headlines/{headlineId}/writing');

/** Read one crawl */
export const getCrawl = /* @__PURE__ */ operation<operations['getCrawl']>('GET', '/v1/crawls/{crawlId}');

/** Read one page of a crawl with its links and issues */
export const getCrawlPage = /* @__PURE__ */ operation<operations['getCrawlPage']>('GET', '/v1/crawls/{crawlId}/pages/{place}');

/** Read aggregate project evidence */
export const getDashboard = /* @__PURE__ */ operation<operations['getDashboard']>('GET', '/v1/projects/{id}/dashboard');

/** Get how a project sends mail */
export const getDeliverySettings = /* @__PURE__ */ operation<operations['getDeliverySettings']>('GET', '/v1/projects/{id}/delivery/settings');

/** Read one destination with its full playbook */
export const getDestination = /* @__PURE__ */ operation<operations['getDestination']>('GET', '/v1/destinations/lookup');

/** Read the follow-up settings */
export const getFollowUpSettings = /* @__PURE__ */ operation<operations['getFollowUpSettings']>('GET', '/v1/projects/{id}/outreach/follow-up-settings');

/** Read which GitHub account sends this workspace's approved entries */
export const getGitHubConnection = /* @__PURE__ */ operation<operations['getGitHubConnection']>('GET', '/v1/github-connection');

/** How to fix one issue */
export const getIssueFix = /* @__PURE__ */ operation<operations['getIssueFix']>('GET', '/v1/crawls/{crawlId}/issues/fix');

/** The judge of a project and its report on the labelled set. */
export const getJudgeReport = /* @__PURE__ */ operation<operations['getJudgeReport']>('GET', '/v1/projects/{id}/visibility/judge-report');

/** Say whether the product's public listing badge is on */
export const getListingBadge = /* @__PURE__ */ operation<operations['getListingBadge']>('GET', '/v1/projects/{id}/submissions/badge');

/** Show the business on local directories */
export const getLocalListings = /* @__PURE__ */ operation<operations['getLocalListings']>('GET', '/v1/projects/{id}/local-listings');

/** List every outreach thread for a results report, oldest first */
export const getOutreachReport = /* @__PURE__ */ operation<operations['getOutreachReport']>('GET', '/v1/projects/{id}/outreach/report');

/** Read who pitches are from */
export const getOutreachSender = /* @__PURE__ */ operation<operations['getOutreachSender']>('GET', '/v1/projects/{id}/outreach/sender');

/** Read the outreach targeting */
export const getOutreachTargeting = /* @__PURE__ */ operation<operations['getOutreachTargeting']>('GET', '/v1/projects/{id}/outreach/targeting');

/** Read an outreach thread */
export const getOutreachThread = /* @__PURE__ */ operation<operations['getOutreachThread']>('GET', '/v1/projects/{id}/outreach/{threadId}');

/** Count the people of a project */
export const getPeopleNumbers = /* @__PURE__ */ operation<operations['getPeopleNumbers']>('GET', '/v1/projects/{id}/people/numbers');

/** Read the switch of people search */
export const getPeopleSearch = /* @__PURE__ */ operation<operations['getPeopleSearch']>('GET', '/v1/toolbox/people-search');

/** Get a person */
export const getPerson = /* @__PURE__ */ operation<operations['getPerson']>('GET', '/v1/projects/{id}/people/{personId}');

/** Read a pitch */
export const getPitch = /* @__PURE__ */ operation<operations['getPitch']>('GET', '/v1/projects/{id}/pitches/{pitchId}');

/** Get the approved pitch to send */
export const getPitchHandoff = /* @__PURE__ */ operation<operations['getPitchHandoff']>('GET', '/v1/projects/{id}/pitches/{pitchId}/handoff');

/** Show where a press release goes */
export const getPressDistribution = /* @__PURE__ */ operation<operations['getPressDistribution']>('GET', '/v1/projects/{id}/press-releases/{releaseId}/distribution');

/** Read a press release and its checks */
export const getPressRelease = /* @__PURE__ */ operation<operations['getPressRelease']>('GET', '/v1/projects/{id}/press-releases/{releaseId}');

/** Read the product profile that submissions are built from */
export const getProductProfile = /* @__PURE__ */ operation<operations['getProductProfile']>('GET', '/v1/projects/{id}/profile');

/** Read one project */
export const getProject = /* @__PURE__ */ operation<operations['getProject']>('GET', '/v1/projects/{id}');

/** Read whether the site's owner proved they set it up in this project */
export const getProjectOwnership = /* @__PURE__ */ operation<operations['getProjectOwnership']>('GET', '/v1/projects/{id}/ownership');

/** Read a report of a project */
export const getProjectReport = /* @__PURE__ */ operation<operations['getProjectReport']>('GET', '/v1/projects/{id}/reports/{reportId}');

/** Read the time zone of a project */
export const getProjectTimeZone = /* @__PURE__ */ operation<operations['getProjectTimeZone']>('GET', '/v1/projects/{id}/time-zone');

/** Read the rough volume of a prompt */
export const getPromptVolume = /* @__PURE__ */ operation<operations['getPromptVolume']>('GET', '/v1/projects/{id}/visibility/prompts/{promptId}/volume');

/** Read a mention prospect */
export const getProspect = /* @__PURE__ */ operation<operations['getProspect']>('GET', '/v1/projects/{id}/prospects/{prospectId}');

/** Read tenant provider configuration metadata */
export const getProviderSettings = /* @__PURE__ */ operation<operations['getProviderSettings']>('GET', '/v1/providers/{providerId}/settings');

/** Read a published article by its slug */
export const getPublishedContent = /* @__PURE__ */ operation<operations['getPublishedContent']>('GET', '/v1/projects/{id}/content/published/{slug}');

/** Read one run of a recipe */
export const getRecipeRun = /* @__PURE__ */ operation<operations['getRecipeRun']>('GET', '/v1/toolbox/recipe-runs/{id}');

/** Read a research run */
export const getRun = /* @__PURE__ */ operation<operations['getRun']>('GET', '/v1/projects/{id}/runs/{runId}');

/** Read saved filters and their project-scoped audit references */
export const getSavedView = /* @__PURE__ */ operation<operations['getSavedView']>('GET', '/v1/projects/{id}/saved-views/{viewId}');

/** Read the brand terms of a project */
export const getSiteDataBrandTerms = /* @__PURE__ */ operation<operations['getSiteDataBrandTerms']>('GET', '/v1/projects/{projectId}/site-data/brand-terms');

/** Read how far each source of a project read */
export const getSiteDataStatus = /* @__PURE__ */ operation<operations['getSiteDataStatus']>('GET', '/v1/projects/{projectId}/site-data/status');

/** Read the health of a project's site */
export const getSiteHealth = /* @__PURE__ */ operation<operations['getSiteHealth']>('GET', '/v1/projects/{id}/site-health');

/** Read the social accounts, daily followers, post activity, latest post metrics and brand comparisons for a project. Filter by network or account and rank posts by engagement or views. */
export const getSocialReport = /* @__PURE__ */ operation<operations['getSocialReport']>('GET', '/v1/projects/{projectId}/site-data/social');

/** Read one submission with its latest events */
export const getSubmission = /* @__PURE__ */ operation<operations['getSubmission']>('GET', '/v1/projects/{id}/submissions/{submissionId}');

/** Read the product's campaign, its targets and the entries due now */
export const getSubmissionCampaign = /* @__PURE__ */ operation<operations['getSubmissionCampaign']>('GET', '/v1/projects/{id}/submission-campaign');

/** Read what an agent needs to send an approved entry */
export const getSubmissionHandoff = /* @__PURE__ */ operation<operations['getSubmissionHandoff']>('GET', '/v1/projects/{id}/submissions/{submissionId}/handoff');

/** Check the product site before submitting */
export const getSubmissionReadiness = /* @__PURE__ */ operation<operations['getSubmissionReadiness']>('GET', '/v1/projects/{id}/submissions/readiness');

/** List every entry for a results report, oldest first */
export const getSubmissionReport = /* @__PURE__ */ operation<operations['getSubmissionReport']>('GET', '/v1/projects/{id}/submissions/report');

/** Say whether a read-only link to the report is live, and until when */
export const getSubmissionReportShare = /* @__PURE__ */ operation<operations['getSubmissionReportShare']>('GET', '/v1/projects/{id}/submissions/report/share');

/** Read one report for all the projects */
export const getSubmissionsOverview = /* @__PURE__ */ operation<operations['getSubmissionsOverview']>('GET', '/v1/submissions/overview');

/** Count submissions by stage */
export const getSubmissionSummary = /* @__PURE__ */ operation<operations['getSubmissionSummary']>('GET', '/v1/projects/{id}/submissions/summary');

/** Read one template */
export const getTemplate = /* @__PURE__ */ operation<operations['getTemplate']>('GET', '/v1/projects/{id}/templates/{templateId}');

/** Read the text of a template in one language */
export const getTemplateText = /* @__PURE__ */ operation<operations['getTemplateText']>('GET', '/v1/projects/{id}/templates/{templateId}/texts/{language}');

/** Read a saved version with its words */
export const getTemplateVersion = /* @__PURE__ */ operation<operations['getTemplateVersion']>('GET', '/v1/projects/{id}/templates/{templateId}/versions/{versionId}');

/** Read the budget of tools */
export const getToolBudget = /* @__PURE__ */ operation<operations['getToolBudget']>('GET', '/v1/toolbox/budget');

/** Read the connection to a service */
export const getToolConnection = /* @__PURE__ */ operation<operations['getToolConnection']>('GET', '/v1/toolbox/connections/{service}');

/** Read one run of a tool */
export const getToolRun = /* @__PURE__ */ operation<operations['getToolRun']>('GET', '/v1/toolbox/runs/{id}');

/** Download the result of a run */
export const getToolRunFile = /* @__PURE__ */ file<operations['getToolRunFile']>('/v1/toolbox/runs/{id}/file');

/** Read one answer */
export const getVisibilityAnswer = /* @__PURE__ */ operation<operations['getVisibilityAnswer']>('GET', '/v1/projects/{id}/visibility/answers/{answer}');

/** Read the brand a project tracks */
export const getVisibilityBrand = /* @__PURE__ */ operation<operations['getVisibilityBrand']>('GET', '/v1/projects/{id}/visibility/brand');

/** Read the brand's figures by prompt, tag, persona, intent, country or engine */
export const getVisibilityBreakdown = /* @__PURE__ */ operation<operations['getVisibilityBreakdown']>('GET', '/v1/projects/{id}/visibility/breakdown');

/** Read which kinds of sources stand behind answers that name each company */
export const getVisibilityChannels = /* @__PURE__ */ operation<operations['getVisibilityChannels']>('GET', '/v1/projects/{id}/visibility/sources/channels');

/** Read what a project spent on a day */
export const getVisibilityCost = /* @__PURE__ */ operation<operations['getVisibilityCost']>('GET', '/v1/projects/{id}/visibility/cost');

/** Read the product cards and the sponsored blocks inside the answers */
export const getVisibilityExtras = /* @__PURE__ */ operation<operations['getVisibilityExtras']>('GET', '/v1/projects/{id}/visibility/extras');

/** Read the figures of a project in a period */
export const getVisibilityOverview = /* @__PURE__ */ operation<operations['getVisibilityOverview']>('GET', '/v1/projects/{id}/visibility/overview');

/** Read what engines searched for */
export const getVisibilitySearches = /* @__PURE__ */ operation<operations['getVisibilitySearches']>('GET', '/v1/projects/{id}/visibility/searches');

/** Read what a project sets for its answers */
export const getVisibilitySettings = /* @__PURE__ */ operation<operations['getVisibilitySettings']>('GET', '/v1/projects/{id}/visibility/settings');

/** Read the newest set-up research */
export const getVisibilitySetup = /* @__PURE__ */ operation<operations['getVisibilitySetup']>('GET', '/v1/projects/{id}/visibility/setup');

/** Read the way from the engines to the pages of a domain */
export const getVisibilitySourceFlow = /* @__PURE__ */ operation<operations['getVisibilitySourceFlow']>('GET', '/v1/projects/{id}/visibility/sources/{domain}/flow');

/** Read what the answers cite */
export const getVisibilitySources = /* @__PURE__ */ operation<operations['getVisibilitySources']>('GET', '/v1/projects/{id}/visibility/sources');

/** Read how settled the sources of each prompt are */
export const getVisibilitySourceStability = /* @__PURE__ */ operation<operations['getVisibilitySourceStability']>('GET', '/v1/projects/{id}/visibility/sources/stability');

/** Read what a project spent in a month */
export const getVisibilitySpend = /* @__PURE__ */ operation<operations['getVisibilitySpend']>('GET', '/v1/projects/{id}/visibility/spend');

/** How the schedule of a project is doing. */
export const getVisibilityStatus = /* @__PURE__ */ operation<operations['getVisibilityStatus']>('GET', '/v1/projects/{id}/visibility/status');

/** Read how answers speak of the brand */
export const getVisibilityTone = /* @__PURE__ */ operation<operations['getVisibilityTone']>('GET', '/v1/projects/{id}/visibility/tone');

/** Read a measure over time */
export const getVisibilityTrend = /* @__PURE__ */ operation<operations['getVisibilityTrend']>('GET', '/v1/projects/{id}/visibility/trend');

/** Import mention prospects */
export const importProspects = /* @__PURE__ */ operation<operations['importProspects']>('POST', '/v1/projects/{id}/prospects/import');

/** Check pages in the index */
export const inspectPages = /* @__PURE__ */ operation<operations['inspectPages']>('POST', '/v1/projects/{projectId}/site-data/index/inspections');

/** Make a one-time link to join the current workspace */
export const inviteToWorkspace = /* @__PURE__ */ operation<operations['inviteToWorkspace']>('POST', '/v1/workspace/invitations');

/** Issue or replace the seven-day source invitation */
export const issueAgencyInvitation = /* @__PURE__ */ operation<operations['issueAgencyInvitation']>('POST', '/v1/projects/{id}/agency-reports/{reportId}/invitation');

/** Issue a time-limited bearer link for explicitly selected active approval IDs */
export const issueAgencyShare = /* @__PURE__ */ operation<operations['issueAgencyShare']>('POST', '/v1/projects/{id}/agency-reports/{reportId}/share');

/** Keep two apart */
export const keepApart = /* @__PURE__ */ operation<operations['keepApart']>('POST', '/v1/projects/{id}/people/duplicates/{pairId}/different');

/** Keep where the chat stands */
export const keepChatPanel = /* @__PURE__ */ operation<operations['keepChatPanel']>('PUT', '/v1/chat/panel');

/** Take one entry off the list */
export const liftDoNotWrite = /* @__PURE__ */ operation<operations['liftDoNotWrite']>('POST', '/v1/projects/{id}/do-not-write/{entryId}/lift');

/** List prioritized project recommendations */
export const listActions = /* @__PURE__ */ operation<operations['listActions']>('GET', '/v1/projects/{id}/actions');

/** List agency reports managed by this authorized project */
export const listAgencyReports = /* @__PURE__ */ operation<operations['listAgencyReports']>('GET', '/v1/projects/{id}/agency-reports');

/** List active, individually approved sources for this report */
export const listAgencySources = /* @__PURE__ */ operation<operations['listAgencySources']>('GET', '/v1/projects/{id}/agency-reports/{reportId}/sources');

/** List enabled and paused project rules */
export const listAlertRules = /* @__PURE__ */ operation<operations['listAlertRules']>('GET', '/v1/projects/{id}/alert-rules');

/** List alert destinations granted to the tenant */
export const listAlertSinks = /* @__PURE__ */ operation<operations['listAlertSinks']>('GET', '/v1/projects/{id}/alert-sinks');

/** Read the visits from answer engines */
export const listAnswerEngineVisits = /* @__PURE__ */ operation<operations['listAnswerEngineVisits']>('GET', '/v1/projects/{projectId}/site-data/visits/answer-engines');

/** List a project's saved audits */
export const listAuditHistory = /* @__PURE__ */ operation<operations['listAuditHistory']>('GET', '/v1/projects/{id}/audit-history');

/** List the rules of the site audit */
export const listAuditRules = /* @__PURE__ */ operation<operations['listAuditRules']>('GET', '/v1/audit-rules');

/** List blocked domains */
export const listBlockedDomains = /* @__PURE__ */ operation<operations['listBlockedDomains']>('GET', '/v1/projects/{id}/outreach/blocked-domains');

/** Retrieve project briefs for planning and handoff */
export const listBriefs = /* @__PURE__ */ operation<operations['listBriefs']>('GET', '/v1/projects/{id}/briefs');

/** List your conversations */
export const listChats = /* @__PURE__ */ operation<operations['listChats']>('GET', '/v1/chats');

/** List cited pages */
export const listCitedPages = /* @__PURE__ */ operation<operations['listCitedPages']>('GET', '/v1/projects/{id}/cited-pages');

/** List the notes about a company */
export const listCompanyNotes = /* @__PURE__ */ operation<operations['listCompanyNotes']>('GET', '/v1/projects/{id}/companies/{companyId}/notes');

/** List articles */
export const listContentArticles = /* @__PURE__ */ operation<operations['listContentArticles']>('GET', '/v1/projects/{id}/content/articles');

/** List the saved versions of an article */
export const listContentArticleVersions = /* @__PURE__ */ operation<operations['listContentArticleVersions']>('GET', '/v1/projects/{id}/content/articles/{articleId}/versions');

/** List what a webhook heard */
export const listContentDeliveries = /* @__PURE__ */ operation<operations['listContentDeliveries']>('GET', '/v1/projects/{id}/content/webhooks/{webhookId}/deliveries');

/** List headlines */
export const listContentHeadlines = /* @__PURE__ */ operation<operations['listContentHeadlines']>('GET', '/v1/projects/{id}/content/headlines');

/** List the webhooks */
export const listContentWebhooks = /* @__PURE__ */ operation<operations['listContentWebhooks']>('GET', '/v1/projects/{id}/content/webhooks');

/** List the writing models a workspace can connect */
export const listContentWriters = /* @__PURE__ */ operation<operations['listContentWriters']>('GET', '/v1/writers');

/** List the issues a crawl found */
export const listCrawlIssues = /* @__PURE__ */ operation<operations['listCrawlIssues']>('GET', '/v1/crawls/{crawlId}/issues');

/** List the pages a crawl read */
export const listCrawlPages = /* @__PURE__ */ operation<operations['listCrawlPages']>('GET', '/v1/crawls/{crawlId}/pages');

/** List the crawls of a project */
export const listCrawls = /* @__PURE__ */ operation<operations['listCrawls']>('GET', '/v1/projects/{id}/crawls');

/** List cited sites the catalog has no playbook for */
export const listDestinationCandidates = /* @__PURE__ */ operation<operations['listDestinationCandidates']>('GET', '/v1/projects/{id}/destination-candidates');

/** List the destinations this workspace proposed for the catalog */
export const listDestinationProposals = /* @__PURE__ */ operation<operations['listDestinationProposals']>('GET', '/v1/destination-proposals');

/** List whom nobody writes to */
export const listDoNotWrite = /* @__PURE__ */ operation<operations['listDoNotWrite']>('POST', '/v1/projects/{id}/do-not-write/search');

/** List duplicates */
export const listDuplicates = /* @__PURE__ */ operation<operations['listDuplicates']>('GET', '/v1/projects/{id}/people/duplicates');

/** Read saved cost estimates for the project, newest first */
export const listEstimates = /* @__PURE__ */ operation<operations['listEstimates']>('GET', '/v1/projects/{id}/estimates');

/** List the destinations found on the weekly look */
export const listFoundDestinations = /* @__PURE__ */ operation<operations['listFoundDestinations']>('GET', '/v1/projects/{id}/destination-candidates/found');

/** List the index states of pages */
export const listIndexStates = /* @__PURE__ */ operation<operations['listIndexStates']>('GET', '/v1/projects/{projectId}/site-data/index');

/** Ideas for links within the site */
export const listInternalLinkIdeas = /* @__PURE__ */ operation<operations['listInternalLinkIdeas']>('GET', '/v1/crawls/{crawlId}/link-ideas');

/** List GitHub lists that prepared lists link to */
export const listLinkedLists = /* @__PURE__ */ operation<operations['listLinkedLists']>('GET', '/v1/projects/{id}/destination-candidates/lists');

/** List the markets of a project */
export const listMarkets = /* @__PURE__ */ operation<operations['listMarkets']>('GET', '/v1/projects/{id}/visibility/markets');

/** List merges */
export const listMerges = /* @__PURE__ */ operation<operations['listMerges']>('GET', '/v1/projects/{id}/people/merges');

/** List the connected models */
export const listModels = /* @__PURE__ */ operation<operations['listModels']>('GET', '/v1/models');

/** Lists the modules that run here. */
export const listModules = /* @__PURE__ */ operation<operations['listModules']>('GET', '/v1/platform/modules');

/** List outreach threads */
export const listOutreachThreads = /* @__PURE__ */ operation<operations['listOutreachThreads']>('GET', '/v1/projects/{id}/outreach');

/** List the services of the workspace */
export const listOwnTools = /* @__PURE__ */ operation<operations['listOwnTools']>('GET', '/v1/toolbox/own-tools');

/** List the fields a project has of its own */
export const listPeopleFields = /* @__PURE__ */ operation<operations['listPeopleFields']>('GET', '/v1/projects/{id}/people/fields');

/** List the tags of a project */
export const listPeopleTags = /* @__PURE__ */ operation<operations['listPeopleTags']>('GET', '/v1/projects/{id}/people/tags');

/** List the personas of a project */
export const listPersonas = /* @__PURE__ */ operation<operations['listPersonas']>('GET', '/v1/projects/{id}/visibility/personas');

/** List what is known about a person */
export const listPersonFacts = /* @__PURE__ */ operation<operations['listPersonFacts']>('GET', '/v1/projects/{id}/people/{personId}/facts');

/** List the notes about a person */
export const listPersonNotes = /* @__PURE__ */ operation<operations['listPersonNotes']>('GET', '/v1/projects/{id}/people/{personId}/notes');

/** List pitches */
export const listPitches = /* @__PURE__ */ operation<operations['listPitches']>('GET', '/v1/projects/{id}/pitches');

/** Lists the plugins that run here. */
export const listPlugins = /* @__PURE__ */ operation<operations['listPlugins']>('GET', '/v1/platform/plugins');

/** List press releases */
export const listPressReleases = /* @__PURE__ */ operation<operations['listPressReleases']>('GET', '/v1/projects/{id}/press-releases');

/** Read active approvals issued by this project */
export const listProjectAgencyApprovals = /* @__PURE__ */ operation<operations['listProjectAgencyApprovals']>('GET', '/v1/projects/{id}/agency-approvals');

/** List the reports of a project */
export const listProjectReports = /* @__PURE__ */ operation<operations['listProjectReports']>('GET', '/v1/projects/{id}/reports');

/** List accessible projects */
export const listProjects = /* @__PURE__ */ operation<operations['listProjects']>('GET', '/v1/projects');

/** List the contact points of a prospect */
export const listProspectContacts = /* @__PURE__ */ operation<operations['listProspectContacts']>('GET', '/v1/projects/{id}/prospects/{prospectId}/contacts');

/** List mention prospects */
export const listProspects = /* @__PURE__ */ operation<operations['listProspects']>('GET', '/v1/projects/{id}/prospects');

/** Discover operations and tenant configuration */
export const listProviders = /* @__PURE__ */ operation<operations['listProviders']>('GET', '/v1/providers');

/** List what is published */
export const listPublishedContent = /* @__PURE__ */ operation<operations['listPublishedContent']>('GET', '/v1/projects/{id}/content/published');

/** List the runs of recipes */
export const listRecipeRuns = /* @__PURE__ */ operation<operations['listRecipeRuns']>('GET', '/v1/toolbox/recipe-runs');

/** List the recipes */
export const listRecipes = /* @__PURE__ */ operation<operations['listRecipes']>('GET', '/v1/toolbox/recipes');

/** Read project alerts and their source run identifiers */
export const listResearchAlerts = /* @__PURE__ */ operation<operations['listResearchAlerts']>('GET', '/v1/projects/{id}/alerts');

/** List available packs and project compatibility */
export const listResearchPacks = /* @__PURE__ */ operation<operations['listResearchPacks']>('GET', '/v1/projects/{id}/packs');

/** List research runs */
export const listRuns = /* @__PURE__ */ operation<operations['listRuns']>('GET', '/v1/projects/{id}/runs');

/** List a project's named active or archived report views */
export const listSavedViews = /* @__PURE__ */ operation<operations['listSavedViews']>('GET', '/v1/projects/{id}/saved-views');

/** List schedules */
export const listSchedules = /* @__PURE__ */ operation<operations['listSchedules']>('GET', '/v1/projects/{id}/schedules');

/** List what won or lost clicks */
export const listSearchMovers = /* @__PURE__ */ operation<operations['listSearchMovers']>('GET', '/v1/projects/{projectId}/site-data/search/movers');

/** List what to do next */
export const listSearchOpportunities = /* @__PURE__ */ operation<operations['listSearchOpportunities']>('GET', '/v1/projects/{projectId}/site-data/search/opportunities');

/** Read the search performance of a project */
export const listSearchPerformance = /* @__PURE__ */ operation<operations['listSearchPerformance']>('GET', '/v1/projects/{projectId}/site-data/search');

/** The properties the account of a source can read */
export const listSiteDataProperties = /* @__PURE__ */ operation<operations['listSiteDataProperties']>('GET', '/v1/projects/{projectId}/site-data/sources/{pluginId}/properties');

/** The sources of a project, by plugin */
export const listSiteDataSources = /* @__PURE__ */ operation<operations['listSiteDataSources']>('GET', '/v1/projects/{projectId}/site-data/sources');

/** Suggest destinations in place of a removed or declined entry */
export const listSubmissionReplacements = /* @__PURE__ */ operation<operations['listSubmissionReplacements']>('GET', '/v1/projects/{id}/submissions/{submissionId}/replacements');

/** List prepared and sent submissions */
export const listSubmissions = /* @__PURE__ */ operation<operations['listSubmissions']>('GET', '/v1/projects/{id}/submissions');

/** List the fields a text may name */
export const listTemplateFields = /* @__PURE__ */ operation<operations['listTemplateFields']>('GET', '/v1/projects/{id}/templates/fields');

/** List the templates of a project */
export const listTemplates = /* @__PURE__ */ operation<operations['listTemplates']>('GET', '/v1/projects/{id}/templates');

/** List the saved versions of a template */
export const listTemplateVersions = /* @__PURE__ */ operation<operations['listTemplateVersions']>('GET', '/v1/projects/{id}/templates/{templateId}/versions');

/** List the connections to services */
export const listToolConnections = /* @__PURE__ */ operation<operations['listToolConnections']>('GET', '/v1/toolbox/connections');

/** List the runs of tools */
export const listToolRuns = /* @__PURE__ */ operation<operations['listToolRuns']>('GET', '/v1/toolbox/runs');

/** List the answers behind the figures */
export const listVisibilityAnswers = /* @__PURE__ */ operation<operations['listVisibilityAnswers']>('GET', '/v1/projects/{id}/visibility/answers');

/** List the cited pages of a domain */
export const listVisibilityCitedPages = /* @__PURE__ */ operation<operations['listVisibilityCitedPages']>('GET', '/v1/projects/{id}/visibility/sources/{domain}/pages');

/** List the comments of a project */
export const listVisibilityComments = /* @__PURE__ */ operation<operations['listVisibilityComments']>('GET', '/v1/projects/{id}/visibility/comments');

/** List the communities the answers cite */
export const listVisibilityCommunities = /* @__PURE__ */ operation<operations['listVisibilityCommunities']>('GET', '/v1/projects/{id}/visibility/sources/communities');

/** List the competitors a project tracks */
export const listVisibilityCompanies = /* @__PURE__ */ operation<operations['listVisibilityCompanies']>('GET', '/v1/projects/{id}/visibility/companies');

/** List the engines of a project */
export const listVisibilityEngines = /* @__PURE__ */ operation<operations['listVisibilityEngines']>('GET', '/v1/projects/{id}/visibility/engines');

/** Find companies that answers name and the project does not track */
export const listVisibilityFoundCompanies = /* @__PURE__ */ operation<operations['listVisibilityFoundCompanies']>('GET', '/v1/projects/{id}/visibility/companies/found');

/** List the prompts that lead to competitors and never to the brand */
export const listVisibilityGaps = /* @__PURE__ */ operation<operations['listVisibilityGaps']>('GET', '/v1/projects/{id}/visibility/gaps');

/** The sources a project imports answers asked before from */
export const listVisibilityImports = /* @__PURE__ */ operation<operations['listVisibilityImports']>('GET', '/v1/projects/{id}/visibility/imports');

/** List the pages worth asking for a mention */
export const listVisibilityPagesToAsk = /* @__PURE__ */ operation<operations['listVisibilityPagesToAsk']>('GET', '/v1/projects/{id}/visibility/sources/to-ask');

/** List the prompts of a project */
export const listVisibilityPrompts = /* @__PURE__ */ operation<operations['listVisibilityPrompts']>('GET', '/v1/projects/{id}/visibility/prompts');

/** List the writing models for set-up research */
export const listVisibilitySetupModels = /* @__PURE__ */ operation<operations['listVisibilitySetupModels']>('GET', '/v1/projects/{id}/visibility/setup/models');

/** List the slots of a prompt */
export const listVisibilitySlots = /* @__PURE__ */ operation<operations['listVisibilitySlots']>('GET', '/v1/projects/{id}/visibility/prompts/{promptId}/slots');

/** List the sources that are new and those that are gone */
export const listVisibilitySourceChanges = /* @__PURE__ */ operation<operations['listVisibilitySourceChanges']>('GET', '/v1/projects/{id}/visibility/sources/changes');

/** List what the engines say of the brand again and again */
export const listVisibilityStatements = /* @__PURE__ */ operation<operations['listVisibilityStatements']>('GET', '/v1/projects/{id}/visibility/statements');

/** Read the visits of a project */
export const listVisits = /* @__PURE__ */ operation<operations['listVisits']>('GET', '/v1/projects/{projectId}/site-data/visits');

/** List the watchlist */
export const listWatch = /* @__PURE__ */ operation<operations['listWatch']>('GET', '/v1/projects/{id}/watchlist');

/** List the invitations of the current workspace */
export const listWorkspaceInvitations = /* @__PURE__ */ operation<operations['listWorkspaceInvitations']>('GET', '/v1/workspace/invitations');

/** List the people in the current workspace */
export const listWorkspaceMembers = /* @__PURE__ */ operation<operations['listWorkspaceMembers']>('GET', '/v1/workspace/members');

/** List the workspaces the signed-in person can work in */
export const listWorkspaces = /* @__PURE__ */ operation<operations['listWorkspaces']>('GET', '/v1/workspaces');

/** Mark an alert read for the project */
export const markResearchAlertRead = /* @__PURE__ */ operation<operations['markResearchAlertRead']>('POST', '/v1/projects/{id}/alerts/{alertId}/read');

/** Mark a domain as the brand's or a competitor's */
export const markVisibilityDomain = /* @__PURE__ */ operation<operations['markVisibilityDomain']>('PUT', '/v1/projects/{id}/visibility/sources/{domain}');

/** Merge two people */
export const mergePeople = /* @__PURE__ */ operation<operations['mergePeople']>('POST', '/v1/projects/{id}/people/merge');

/** Merge competitors into another company */
export const mergeVisibilityCompanies = /* @__PURE__ */ operation<operations['mergeVisibilityCompanies']>('POST', '/v1/projects/{id}/visibility/companies/merge');

/** Add many prompts to a project at once */
export const pasteVisibilityPrompts = /* @__PURE__ */ operation<operations['pasteVisibilityPrompts']>('POST', '/v1/projects/{id}/visibility/prompts/paste');

/** Change active state or credential fields */
export const patchProviderSettings = /* @__PURE__ */ operation<operations['patchProviderSettings']>('PATCH', '/v1/providers/{providerId}/settings');

/** Pause a crawl */
export const pauseCrawl = /* @__PURE__ */ operation<operations['pauseCrawl']>('POST', '/v1/crawls/{crawlId}/pause');

/** Pause the tracking of a project */
export const pauseVisibility = /* @__PURE__ */ operation<operations['pauseVisibility']>('POST', '/v1/projects/{id}/visibility/pause');

/** Plan a recipe */
export const planRecipe = /* @__PURE__ */ operation<operations['planRecipe']>('POST', '/v1/toolbox/recipes/{id}/plan');

/** Prepare a follow-up */
export const prepareFollowUp = /* @__PURE__ */ operation<operations['prepareFollowUp']>('POST', '/v1/projects/{id}/outreach/{threadId}/follow-up');

/** Prepare a rank watch */
export const prepareKeywordRankWatch = /* @__PURE__ */ operation<operations['prepareKeywordRankWatch']>('GET', '/v1/projects/{id}/runs/{runId}/observations/{index}/rank-watch');

/** Prepare a pitch */
export const preparePitch = /* @__PURE__ */ operation<operations['preparePitch']>('POST', '/v1/projects/{id}/pitches');

/** Prepare an entry for one destination */
export const prepareSubmission = /* @__PURE__ */ operation<operations['prepareSubmission'], 'optional'>('POST', '/v1/projects/{id}/submissions');

/** Review the report title and dataset before approving a source */
export const previewAgencyInvitation = /* @__PURE__ */ operation<operations['previewAgencyInvitation']>('POST', '/v1/projects/{id}/agency-invitations/preview');

/** Preview a merge */
export const previewMerge = /* @__PURE__ */ operation<operations['previewMerge']>('POST', '/v1/projects/{id}/people/merge/preview');

/** Preview resolved input, connection status and existing checks */
export const previewResearchPack = /* @__PURE__ */ operation<operations['previewResearchPack']>('GET', '/v1/projects/{id}/packs/{packId}');

/** Ask which answers would leave under a number of months */
export const previewVisibilityLeaving = /* @__PURE__ */ operation<operations['previewVisibilityLeaving']>('GET', '/v1/projects/{id}/visibility/settings/leaving');

/** Read what an invitation link offers before joining */
export const previewWorkspaceInvitation = /* @__PURE__ */ operation<operations['previewWorkspaceInvitation']>('POST', '/v1/invitations/preview');

/** Read what writing the article of a headline uses */
export const priceContentArticle = /* @__PURE__ */ operation<operations['priceContentArticle']>('GET', '/v1/projects/{id}/content/headlines/{headlineId}/writing/price');

/** Read what writing the mini-tool of an article uses */
export const priceContentArticleTool = /* @__PURE__ */ operation<operations['priceContentArticleTool']>('GET', '/v1/projects/{id}/content/articles/{articleId}/tool/price');

/** Price a research run */
export const priceResearch = /* @__PURE__ */ operation<operations['priceResearch']>('POST', '/v1/projects/{id}/runs/price');

/** Price a run of a tool */
export const priceTool = /* @__PURE__ */ operation<operations['priceTool']>('POST', '/v1/toolbox/tools/{id}/price');

/** Read what asking a prompt now costs */
export const priceVisibilityRun = /* @__PURE__ */ operation<operations['priceVisibilityRun']>('GET', '/v1/projects/{id}/visibility/prompts/{promptId}/run');

/** Work out what a choice of engines costs */
export const projectVisibilityCost = /* @__PURE__ */ operation<operations['projectVisibilityCost']>('POST', '/v1/projects/{id}/visibility/engines/projection');

/** Propose a destination for the catalog */
export const proposeDestination = /* @__PURE__ */ operation<operations['proposeDestination']>('POST', '/v1/destination-proposals');

/** Publish the approved version that was read */
export const publishContentArticle = /* @__PURE__ */ operation<operations['publishContentArticle']>('POST', '/v1/projects/{id}/content/articles/{articleId}/publish');

/** Read which model does what */
export const readModelChoices = /* @__PURE__ */ operation<operations['readModelChoices']>('GET', '/v1/models/choices');

/** Compare the projects of the workspace */
export const readPortfolio = /* @__PURE__ */ operation<operations['readPortfolio']>('GET', '/v1/portfolio');

/** Read how a project is found */
export const readProjectOverview = /* @__PURE__ */ operation<operations['readProjectOverview']>('GET', '/v1/projects/{id}/overview');

/** Read what waits for approval in a template */
export const readTemplateForApproval = /* @__PURE__ */ operation<operations['readTemplateForApproval']>('GET', '/v1/projects/{id}/templates/{templateId}/approval');

/** Read how much room the texts and their saved versions take */
export const readTemplateRoom = /* @__PURE__ */ operation<operations['readTemplateRoom']>('GET', '/v1/templates/room');

/** Read the daily counts as a data feed */
export const readVisibilityDayFeed = /* @__PURE__ */ operation<operations['readVisibilityDayFeed']>('GET', '/v1/projects/{id}/visibility/feed/days');

/** Read the answers as a data feed */
export const readVisibilityFeed = /* @__PURE__ */ operation<operations['readVisibilityFeed']>('GET', '/v1/projects/{id}/visibility/feed');

/** Rank destinations for the product profile */
export const recommendDestinations = /* @__PURE__ */ operation<operations['recommendDestinations']>('GET', '/v1/projects/{id}/destination-recommendations');

/** Record a reply in a thread */
export const recordOutreachReply = /* @__PURE__ */ operation<operations['recordOutreachReply']>('POST', '/v1/projects/{id}/outreach/{threadId}/replies');

/** Record a pitch as sent */
export const recordPitchSent = /* @__PURE__ */ operation<operations['recordPitchSent']>('POST', '/v1/projects/{id}/pitches/{pitchId}/sent');

/** Record where an approved submission was sent */
export const recordSubmissionResult = /* @__PURE__ */ operation<operations['recordSubmissionResult']>('POST', '/v1/projects/{id}/submissions/{submissionId}/result');

/** Redirect a thread to another address */
export const redirectOutreachThread = /* @__PURE__ */ operation<operations['redirectOutreachThread']>('POST', '/v1/projects/{id}/outreach/{threadId}/redirect');

/** Read project accounts that have not had an attempt today */
export const refreshDueSocialAccounts = /* @__PURE__ */ operation<operations['refreshDueSocialAccounts']>('POST', '/v1/projects/{projectId}/site-data/social/refresh-due');

/** Read the contact points of a prospect */
export const refreshProspectContacts = /* @__PURE__ */ operation<operations['refreshProspectContacts']>('POST', '/v1/projects/{id}/prospects/{prospectId}/contacts/refresh');

/** Find mention prospects */
export const refreshProspects = /* @__PURE__ */ operation<operations['refreshProspects']>('POST', '/v1/projects/{id}/prospects/refresh');

/** Read public facts about the product's GitHub repository */
export const refreshRepositoryFacts = /* @__PURE__ */ operation<operations['refreshRepositoryFacts']>('POST', '/v1/projects/{id}/profile/facts');

/** Request new public figures for this account, at most once an hour and within the daily spending limit. */
export const refreshSocialAccount = /* @__PURE__ */ operation<operations['refreshSocialAccount']>('POST', '/v1/projects/{projectId}/site-data/social/{profileId}/refresh');

/** Prepare a draft again against the destination as it is now */
export const refreshSubmission = /* @__PURE__ */ operation<operations['refreshSubmission']>('POST', '/v1/projects/{id}/submissions/{submissionId}/refresh');

/** Remove the mini-tool of an article */
export const removeContentArticleTool = /* @__PURE__ */ operation<operations['removeContentArticleTool']>('DELETE', '/v1/projects/{id}/content/articles/{articleId}/tool');

/** Remove a webhook */
export const removeContentWebhook = /* @__PURE__ */ operation<operations['removeContentWebhook']>('DELETE', '/v1/projects/{id}/content/webhooks/{webhookId}');

/** Remove a proposed destination */
export const removeDestinationProposal = /* @__PURE__ */ operation<operations['removeDestinationProposal']>('DELETE', '/v1/destination-proposals/{id}');

/** Stop following a local listing */
export const removeLocalListing = /* @__PURE__ */ operation<operations['removeLocalListing']>('DELETE', '/v1/projects/{id}/local-listings/{listingId}');

/** Remove a note */
export const removeNote = /* @__PURE__ */ operation<operations['removeNote']>('DELETE', '/v1/projects/{id}/people/notes/{noteId}');

/** Remove the old versions that nobody approved */
export const removeOldTemplateVersions = /* @__PURE__ */ operation<operations['removeOldTemplateVersions']>('POST', '/v1/templates/remove-old-versions');

/** Take away a service of the workspace */
export const removeOwnTools = /* @__PURE__ */ operation<operations['removeOwnTools']>('DELETE', '/v1/toolbox/own-tools/{service}');

/** Remove a field from a project */
export const removePeopleField = /* @__PURE__ */ operation<operations['removePeopleField']>('DELETE', '/v1/projects/{id}/people/fields/{field}');

/** Remove a tag */
export const removePeopleTag = /* @__PURE__ */ operation<operations['removePeopleTag']>('DELETE', '/v1/projects/{id}/people/tags/{tagId}');

/** Removes the account of a plugin. */
export const removePluginAccount = /* @__PURE__ */ operation<operations['removePluginAccount']>('DELETE', '/v1/platform/plugins/{id}/account');

/** Removes an account of a plugin saved beside the first one */
export const removePluginMoreAccount = /* @__PURE__ */ operation<operations['removePluginMoreAccount']>('DELETE', '/v1/platform/plugins/{id}/accounts/{accountId}');

/** Stop following a page where a press release went live */
export const removePressPickup = /* @__PURE__ */ operation<operations['removePressPickup']>('DELETE', '/v1/projects/{id}/press-releases/{releaseId}/pickups/{pickupId}');

/** Stop reading a social account and hide it in reports. Adding it again restores its history. */
export const removeSocialAccount = /* @__PURE__ */ operation<operations['removeSocialAccount']>('POST', '/v1/projects/{projectId}/site-data/social/{profileId}/remove');

/** Remove the connection to a service */
export const removeToolConnection = /* @__PURE__ */ operation<operations['removeToolConnection']>('DELETE', '/v1/toolbox/connections/{service}');

/** Take a comment away */
export const removeVisibilityComment = /* @__PURE__ */ operation<operations['removeVisibilityComment']>('DELETE', '/v1/projects/{id}/visibility/comments/{commentId}');

/** Stop tracking a competitor */
export const removeVisibilityCompany = /* @__PURE__ */ operation<operations['removeVisibilityCompany']>('DELETE', '/v1/projects/{id}/visibility/companies/{companyId}');

/** Stop importing from a source */
export const removeVisibilityImport = /* @__PURE__ */ operation<operations['removeVisibilityImport']>('DELETE', '/v1/projects/{id}/visibility/imports/{importId}');

/** Remove someone from the current workspace, or leave it */
export const removeWorkspaceMember = /* @__PURE__ */ operation<operations['removeWorkspaceMember']>('DELETE', '/v1/workspace/members/{userId}');

/** Rename a project */
export const renameProject = /* @__PURE__ */ operation<operations['renameProject']>('PATCH', '/v1/projects/{id}');

/** Bring an earlier version of an article back */
export const restoreContentArticleVersion = /* @__PURE__ */ operation<operations['restoreContentArticleVersion']>('POST', '/v1/projects/{id}/content/articles/{articleId}/restore');

/** Restore an archived press release */
export const restorePressRelease = /* @__PURE__ */ operation<operations['restorePressRelease']>('POST', '/v1/projects/{id}/press-releases/{releaseId}/restore');

/** Bring archived templates back into the list */
export const restoreTemplates = /* @__PURE__ */ operation<operations['restoreTemplates']>('POST', '/v1/projects/{id}/templates/restore');

/** Resume a paused crawl */
export const resumeCrawl = /* @__PURE__ */ operation<operations['resumeCrawl']>('POST', '/v1/crawls/{crawlId}/resume');

/** Resume the tracking of a project */
export const resumeVisibility = /* @__PURE__ */ operation<operations['resumeVisibility']>('POST', '/v1/projects/{id}/visibility/resume');

/** Retry a failed delivery using the same event identifier */
export const retryAlertDelivery = /* @__PURE__ */ operation<operations['retryAlertDelivery']>('POST', '/v1/projects/{id}/alerts/{alertId}/retry');

/** Send an event again */
export const retryContentDelivery = /* @__PURE__ */ operation<operations['retryContentDelivery']>('POST', '/v1/projects/{id}/content/deliveries/{deliveryId}/retry');

/** Write the words of a version into the draft again */
export const reuseTemplateVersion = /* @__PURE__ */ operation<operations['reuseTemplateVersion']>('POST', '/v1/projects/{id}/templates/{templateId}/versions/{versionId}/reuse');

/** Withdraw the ability to accept new approvals with the current invitation */
export const revokeAgencyInvitation = /* @__PURE__ */ operation<operations['revokeAgencyInvitation']>('DELETE', '/v1/projects/{id}/agency-reports/{reportId}/invitation');

/** Revoke the live link for this report */
export const revokeAgencyShare = /* @__PURE__ */ operation<operations['revokeAgencyShare']>('DELETE', '/v1/projects/{id}/agency-reports/{reportId}/share');

/** Stop the read-only link to the report at once */
export const revokeSubmissionReportShare = /* @__PURE__ */ operation<operations['revokeSubmissionReportShare']>('DELETE', '/v1/projects/{id}/submissions/report/share');

/** Revoke an invitation that nobody used yet */
export const revokeWorkspaceInvitation = /* @__PURE__ */ operation<operations['revokeWorkspaceInvitation']>('DELETE', '/v1/workspace/invitations/{invitationId}');

/** Run a job */
export const runJob = /* @__PURE__ */ operation<operations['runJob']>('POST', '/v1/toolbox/jobs/{id}/runs');

/** Run a recipe */
export const runRecipe = /* @__PURE__ */ operation<operations['runRecipe']>('POST', '/v1/toolbox/recipes/{id}/runs');

/** Run a tool */
export const runTool = /* @__PURE__ */ operation<operations['runTool']>('POST', '/v1/toolbox/tools/{id}/runs');

/** Ask a prompt now */
export const runVisibilityNow = /* @__PURE__ */ operation<operations['runVisibilityNow']>('POST', '/v1/projects/{id}/visibility/prompts/{promptId}/run');

/** Run a saved check */
export const runWatch = /* @__PURE__ */ operation<operations['runWatch'], 'optional'>('POST', '/v1/projects/{id}/watchlist/{itemId}/runs');

/** Save the business details for local directories */
export const saveBusinessDetails = /* @__PURE__ */ operation<operations['saveBusinessDetails']>('PUT', '/v1/projects/{id}/local-listings/business');

/** Save the buyer questions */
export const saveBuyerQuestions = /* @__PURE__ */ operation<operations['saveBuyerQuestions']>('PUT', '/v1/projects/{id}/buyer-questions');

/** Write what is known about a company */
export const saveCompanyFacts = /* @__PURE__ */ operation<operations['saveCompanyFacts']>('PUT', '/v1/projects/{id}/companies/{companyId}/facts');

/** Save the content settings */
export const saveContentSettings = /* @__PURE__ */ operation<operations['saveContentSettings']>('PUT', '/v1/projects/{id}/content/settings');

/** Change how a project sends mail */
export const saveDeliverySettings = /* @__PURE__ */ operation<operations['saveDeliverySettings']>('PUT', '/v1/projects/{id}/delivery/settings');

/** Save the follow-up settings */
export const saveFollowUpSettings = /* @__PURE__ */ operation<operations['saveFollowUpSettings']>('PUT', '/v1/projects/{id}/outreach/follow-up-settings');

/** Save a rank watch */
export const saveKeywordRankWatch = /* @__PURE__ */ operation<operations['saveKeywordRankWatch']>('POST', '/v1/projects/{id}/runs/{runId}/observations/{index}/rank-watch');

/** Set the markets of a project */
export const saveMarkets = /* @__PURE__ */ operation<operations['saveMarkets']>('PUT', '/v1/projects/{id}/visibility/markets');

/** Choose which model does what */
export const saveModelChoices = /* @__PURE__ */ operation<operations['saveModelChoices']>('PUT', '/v1/models/choices');

/** Save who pitches are from */
export const saveOutreachSender = /* @__PURE__ */ operation<operations['saveOutreachSender']>('PUT', '/v1/projects/{id}/outreach/sender');

/** Save the outreach targeting */
export const saveOutreachTargeting = /* @__PURE__ */ operation<operations['saveOutreachTargeting']>('PUT', '/v1/projects/{id}/outreach/targeting');

/** Add a persona to a project, or write one anew */
export const savePersona = /* @__PURE__ */ operation<operations['savePersona']>('POST', '/v1/projects/{id}/visibility/personas');

/** Write values into the fields of a person */
export const savePersonFacts = /* @__PURE__ */ operation<operations['savePersonFacts']>('PUT', '/v1/projects/{id}/people/{personId}/facts');

/** Write where a person works and worked */
export const savePersonPositions = /* @__PURE__ */ operation<operations['savePersonPositions']>('PUT', '/v1/projects/{id}/people/{personId}/positions');

/** Write what a person looks after and who introduced them */
export const savePersonRelations = /* @__PURE__ */ operation<operations['savePersonRelations']>('PUT', '/v1/projects/{id}/people/{personId}/relations');

/** Saves fields of the account of a plugin. One that is not named keeps its value, and null empties one. */
export const savePluginAccount = /* @__PURE__ */ operation<operations['savePluginAccount']>('PATCH', '/v1/platform/plugins/{id}/account');

/** Saves the label and fields of an account of a plugin beside the first one */
export const savePluginMoreAccount = /* @__PURE__ */ operation<operations['savePluginMoreAccount']>('PATCH', '/v1/platform/plugins/{id}/accounts/{accountId}');

/** Saves every setting of a plugin. One that is missing goes back to its default. */
export const savePluginSettings = /* @__PURE__ */ operation<operations['savePluginSettings']>('PUT', '/v1/platform/plugins/{id}/settings');

/** Create or replace the product profile */
export const saveProductProfile = /* @__PURE__ */ operation<operations['saveProductProfile']>('PUT', '/v1/projects/{id}/profile');

/** Save the brand terms of a project */
export const saveSiteDataBrandTerms = /* @__PURE__ */ operation<operations['saveSiteDataBrandTerms']>('PUT', '/v1/projects/{projectId}/site-data/brand-terms');

/** Create or replace the product's campaign */
export const saveSubmissionCampaign = /* @__PURE__ */ operation<operations['saveSubmissionCampaign']>('PUT', '/v1/projects/{id}/submission-campaign');

/** Save the text of a template in one language */
export const saveTemplateText = /* @__PURE__ */ operation<operations['saveTemplateText']>('PUT', '/v1/projects/{id}/templates/{templateId}/texts/{language}');

/** Save the drafts of a template as versions */
export const saveTemplateVersion = /* @__PURE__ */ operation<operations['saveTemplateVersion']>('POST', '/v1/projects/{id}/templates/{templateId}/versions');

/** Set the brand of a project */
export const saveVisibilityBrand = /* @__PURE__ */ operation<operations['saveVisibilityBrand']>('PUT', '/v1/projects/{id}/visibility/brand');

/** Add or change a competitor */
export const saveVisibilityCompany = /* @__PURE__ */ operation<operations['saveVisibilityCompany']>('POST', '/v1/projects/{id}/visibility/companies');

/** Choose the engines of a project */
export const saveVisibilityEngines = /* @__PURE__ */ operation<operations['saveVisibilityEngines']>('PUT', '/v1/projects/{id}/visibility/engines');

/** Choose how long a project keeps its answers */
export const saveVisibilitySettings = /* @__PURE__ */ operation<operations['saveVisibilitySettings']>('PUT', '/v1/projects/{id}/visibility/settings');

/** Save a check to the watchlist */
export const saveWatch = /* @__PURE__ */ operation<operations['saveWatch']>('POST', '/v1/projects/{id}/watchlist');

/** Put a suggested or declined headline in the writing queue */
export const scheduleContentHeadline = /* @__PURE__ */ operation<operations['scheduleContentHeadline']>('POST', '/v1/projects/{id}/content/headlines/{headlineId}/schedule');

/** Schedule a saved check */
export const scheduleWatch = /* @__PURE__ */ operation<operations['scheduleWatch'], 'optional'>('POST', '/v1/projects/{id}/watchlist/{itemId}/schedules');

/** Search the destination catalog */
export const searchDestinations = /* @__PURE__ */ operation<operations['searchDestinations']>('GET', '/v1/destinations');

/** Ask a question */
export const sendChatMessage = /* @__PURE__ */ operation<operations['sendChatMessage']>('POST', '/v1/chats/{id}/messages');

/** Send rows of the opportunities */
export const sendSearchOpportunities = /* @__PURE__ */ operation<operations['sendSearchOpportunities']>('POST', '/v1/projects/{projectId}/site-data/search/opportunities/send');

/** Send an approved entry with the workspace's GitHub account */
export const sendSubmission = /* @__PURE__ */ operation<operations['sendSubmission']>('POST', '/v1/projects/{id}/submissions/{submissionId}/send');

/** Enable or pause a project rule */
export const setAlertRuleState = /* @__PURE__ */ operation<operations['setAlertRuleState']>('POST', '/v1/projects/{id}/alert-rules/{ruleId}/state');

/** Set the tags of a company */
export const setCompanyTags = /* @__PURE__ */ operation<operations['setCompanyTags']>('PUT', '/v1/projects/{id}/companies/{companyId}/tags');

/** Set the mini-tool of an article */
export const setContentArticleTool = /* @__PURE__ */ operation<operations['setContentArticleTool']>('PUT', '/v1/projects/{id}/content/articles/{articleId}/tool');

/** Describe a service of the workspace */
export const setOwnTools = /* @__PURE__ */ operation<operations['setOwnTools']>('PUT', '/v1/toolbox/own-tools/{service}');

/** Turn people search on or off */
export const setPeopleSearch = /* @__PURE__ */ operation<operations['setPeopleSearch']>('PUT', '/v1/toolbox/people-search');

/** Set the tags of a person */
export const setPersonTags = /* @__PURE__ */ operation<operations['setPersonTags']>('PUT', '/v1/projects/{id}/people/{personId}/tags');

/** Choose the time zone of a project */
export const setProjectTimeZone = /* @__PURE__ */ operation<operations['setProjectTimeZone']>('PUT', '/v1/projects/{id}/time-zone');

/** Say whether projects are separate clients */
export const setSeparateClients = /* @__PURE__ */ operation<operations['setSeparateClients']>('PUT', '/v1/projects/{id}/delivery/separate-clients');

/** Set the workspace daily spending limit for public profile reads in US cents. Zero pauses collection. */
export const setSocialBudget = /* @__PURE__ */ operation<operations['setSocialBudget']>('POST', '/v1/projects/{projectId}/site-data/social/budget');

/** Set the budget of tools */
export const setToolBudget = /* @__PURE__ */ operation<operations['setToolBudget']>('PUT', '/v1/toolbox/budget');

/** Connect a service */
export const setToolConnection = /* @__PURE__ */ operation<operations['setToolConnection']>('PUT', '/v1/toolbox/connections/{service}');

/** Say what kind of site a domain is */
export const setVisibilitySourceKind = /* @__PURE__ */ operation<operations['setVisibilitySourceKind']>('PUT', '/v1/projects/{id}/visibility/sources/{domain}/kind');

/** Issue a read-only link to the results report */
export const shareSubmissionReport = /* @__PURE__ */ operation<operations['shareSubmissionReport']>('POST', '/v1/projects/{id}/submissions/report/share');

/** Skip a pitch */
export const skipPitch = /* @__PURE__ */ operation<operations['skipPitch']>('POST', '/v1/projects/{id}/pitches/{pitchId}/skip');

/** Skip a draft submission */
export const skipSubmission = /* @__PURE__ */ operation<operations['skipSubmission']>('POST', '/v1/projects/{id}/submissions/{submissionId}/skip');

/** Start a crawl of a project's site */
export const startCrawl = /* @__PURE__ */ operation<operations['startCrawl']>('POST', '/v1/projects/{id}/crawls');

/** Queue a research operation */
export const startRun = /* @__PURE__ */ operation<operations['startRun'], 'optional'>('POST', '/v1/projects/{id}/runs');

/** Read days of a source again */
export const startSiteDataImport = /* @__PURE__ */ operation<operations['startSiteDataImport']>('POST', '/v1/projects/{projectId}/site-data/imports');

/** Start set-up research */
export const startVisibilitySetup = /* @__PURE__ */ operation<operations['startVisibilitySetup']>('POST', '/v1/projects/{id}/visibility/setup');

/** Ask no more for approval of saved versions */
export const stopAskingForTemplateApproval = /* @__PURE__ */ operation<operations['stopAskingForTemplateApproval']>('POST', '/v1/projects/{id}/templates/{templateId}/stop-asking');

/** Stop the answer being written */
export const stopChat = /* @__PURE__ */ operation<operations['stopChat']>('POST', '/v1/chats/{id}/stop');

/** Stop a crawl */
export const stopCrawl = /* @__PURE__ */ operation<operations['stopCrawl']>('POST', '/v1/crawls/{crawlId}/stop');

/** Strike a source */
export const strikePersonSource = /* @__PURE__ */ operation<operations['strikePersonSource']>('POST', '/v1/projects/{id}/people/sources/{sourceId}/strike');

/** Submit the article for a scheduled headline */
export const submitArticleDraft = /* @__PURE__ */ operation<operations['submitArticleDraft']>('POST', '/v1/projects/{id}/content/headlines/{headlineId}/article');

/** Hand over a pitch an agent wrote */
export const submitPitchDraft = /* @__PURE__ */ operation<operations['submitPitchDraft']>('POST', '/v1/projects/{id}/pitches/{pitchId}/draft');

/** Suggest buyer questions */
export const suggestBuyerQuestions = /* @__PURE__ */ operation<operations['suggestBuyerQuestions']>('POST', '/v1/projects/{id}/buyer-questions/suggestions');

/** Suggest headlines from the project's keyword research */
export const suggestContentHeadlines = /* @__PURE__ */ operation<operations['suggestContentHeadlines']>('POST', '/v1/projects/{id}/content/suggestions');

/** Ask the workspace's writing model for a summary that fits the destination */
export const suggestSubmissionSummary = /* @__PURE__ */ operation<operations['suggestSubmissionSummary']>('POST', '/v1/projects/{id}/submissions/{submissionId}/summary-suggestion');

/** Suggest new prompts */
export const suggestVisibilityPrompts = /* @__PURE__ */ operation<operations['suggestVisibilityPrompts']>('POST', '/v1/projects/{id}/visibility/prompts/suggestions');

/** Switches a module on or off for the workspace. Its data stays. */
export const switchModule = /* @__PURE__ */ operation<operations['switchModule']>('PATCH', '/v1/platform/modules/{id}');

/** Switches a plugin on or off for the workspace. Its settings and its account stay. */
export const switchPlugin = /* @__PURE__ */ operation<operations['switchPlugin']>('PATCH', '/v1/platform/plugins/{id}');

/** Read the current monthly execution allowance */
export const tenantUsage = /* @__PURE__ */ operation<operations['tenantUsage']>('GET', '/v1/usage');

/** Track the buyer questions */
export const trackBuyerQuestions = /* @__PURE__ */ operation<operations['trackBuyerQuestions']>('POST', '/v1/projects/{id}/buyer-questions/track');

/** Translate a prompt into other languages */
export const translateVisibilityPrompt = /* @__PURE__ */ operation<operations['translateVisibilityPrompt']>('POST', '/v1/projects/{id}/visibility/prompts/{promptId}/translations');

/** Try the links of a template in one language */
export const tryTemplateLinks = /* @__PURE__ */ operation<operations['tryTemplateLinks']>('POST', '/v1/projects/{id}/templates/{templateId}/texts/{language}/try-links');

/** Unblock domains */
export const unblockDomains = /* @__PURE__ */ operation<operations['unblockDomains']>('POST', '/v1/projects/{id}/outreach/blocked-domains/unblock');

/** Undo a merge */
export const undoMerge = /* @__PURE__ */ operation<operations['undoMerge']>('POST', '/v1/projects/{id}/people/merges/{mergeId}/undo');

/** Take a published article off the site */
export const unpublishContentArticle = /* @__PURE__ */ operation<operations['unpublishContentArticle']>('POST', '/v1/projects/{id}/content/articles/{articleId}/unpublish');

/** Record a decision or attach a verification run */
export const updateAction = /* @__PURE__ */ operation<operations['updateAction']>('PATCH', '/v1/projects/{id}/actions/{actionId}');

/** Change a company */
export const updateCompany = /* @__PURE__ */ operation<operations['updateCompany']>('PATCH', '/v1/projects/{id}/companies/{companyId}');

/** Save a new version of an article */
export const updateContentArticle = /* @__PURE__ */ operation<operations['updateContentArticle']>('PATCH', '/v1/projects/{id}/content/articles/{articleId}');

/** Reword, brief or prioritize a suggested or scheduled headline */
export const updateContentHeadline = /* @__PURE__ */ operation<operations['updateContentHeadline']>('PATCH', '/v1/projects/{id}/content/headlines/{headlineId}');

/** Save where the site shows its articles */
export const updateContentSite = /* @__PURE__ */ operation<operations['updateContentSite']>('PATCH', '/v1/projects/{id}/content/site');

/** Turn a webhook on or off */
export const updateContentWebhook = /* @__PURE__ */ operation<operations['updateContentWebhook']>('PATCH', '/v1/projects/{id}/content/webhooks/{webhookId}');

/** Change a note */
export const updateNote = /* @__PURE__ */ operation<operations['updateNote']>('PATCH', '/v1/projects/{id}/people/notes/{noteId}');

/** Change an outreach thread */
export const updateOutreachThread = /* @__PURE__ */ operation<operations['updateOutreachThread']>('PATCH', '/v1/projects/{id}/outreach/{threadId}');

/** Change a field of a project */
export const updatePeopleField = /* @__PURE__ */ operation<operations['updatePeopleField']>('PATCH', '/v1/projects/{id}/people/fields/{field}');

/** Rename or join a tag */
export const updatePeopleTag = /* @__PURE__ */ operation<operations['updatePeopleTag']>('PATCH', '/v1/projects/{id}/people/tags/{tagId}');

/** Change a person */
export const updatePerson = /* @__PURE__ */ operation<operations['updatePerson']>('PATCH', '/v1/projects/{id}/people/{personId}');

/** Change a pitch */
export const updatePitch = /* @__PURE__ */ operation<operations['updatePitch']>('PATCH', '/v1/projects/{id}/pitches/{pitchId}');

/** Change a press release */
export const updatePressRelease = /* @__PURE__ */ operation<operations['updatePressRelease']>('PATCH', '/v1/projects/{id}/press-releases/{releaseId}');

/** Shortlist or skip a mention prospect */
export const updateProspect = /* @__PURE__ */ operation<operations['updateProspect']>('PATCH', '/v1/projects/{id}/prospects/{prospectId}');

/** Rename, revise, archive or restore a named view */
export const updateSavedView = /* @__PURE__ */ operation<operations['updateSavedView']>('PATCH', '/v1/projects/{id}/saved-views/{viewId}');

/** Pause or resume a schedule */
export const updateSchedule = /* @__PURE__ */ operation<operations['updateSchedule']>('PATCH', '/v1/projects/{id}/schedules/{scheduleId}');

/** Edit a social profile or its competitor. Saving reactivates a paused account. A different handle has its own history. */
export const updateSocialAccount = /* @__PURE__ */ operation<operations['updateSocialAccount']>('POST', '/v1/projects/{projectId}/site-data/social/{profileId}');

/** Choose the section or rewrite the entry of a draft */
export const updateSubmissionDraft = /* @__PURE__ */ operation<operations['updateSubmissionDraft']>('PATCH', '/v1/projects/{id}/submissions/{submissionId}');

/** Rename a template or change its description, goal or main language */
export const updateTemplate = /* @__PURE__ */ operation<operations['updateTemplate']>('PATCH', '/v1/projects/{id}/templates/{templateId}');

/** Change a prompt */
export const updateVisibilityPrompt = /* @__PURE__ */ operation<operations['updateVisibilityPrompt']>('PATCH', '/v1/projects/{id}/visibility/prompts/{promptId}');

/** Revoke this project's approval and remove its counts from live reports */
export const withdrawAgencyApproval = /* @__PURE__ */ operation<operations['withdrawAgencyApproval']>('DELETE', '/v1/projects/{id}/agency-approvals/{approvalId}');

/** Withdraw a submission that was not sent */
export const withdrawSubmission = /* @__PURE__ */ operation<operations['withdrawSubmission']>('POST', '/v1/projects/{id}/submissions/{submissionId}/withdraw');

/** Stop using an approved version */
export const withdrawTemplateApproval = /* @__PURE__ */ operation<operations['withdrawTemplateApproval']>('POST', '/v1/projects/{id}/templates/{templateId}/versions/{versionId}/withdraw');

/** Ask Pinler to write the article for a scheduled headline */
export const writeContentArticle = /* @__PURE__ */ operation<operations['writeContentArticle'], 'optional'>('POST', '/v1/projects/{id}/content/headlines/{headlineId}/write');

/** Ask Pinler to write the mini-tool of an article */
export const writeContentArticleTool = /* @__PURE__ */ operation<operations['writeContentArticleTool'], 'optional'>('POST', '/v1/projects/{id}/content/articles/{articleId}/tool/write');

/** Ask Pinler to write a pitch */
export const writePitch = /* @__PURE__ */ operation<operations['writePitch']>('POST', '/v1/projects/{id}/pitches/{pitchId}/write');

import { applyRecommendations } from './rules.js';
export { registerPageRule, registerRecommendationRule } from './rules.js';
export { loadResearchPacks, packMatchesProject, resolvePackCheck } from './packs.js';
import { createRequire } from 'node:module';
import { pageAudit } from './audit.js';
import { answerEvidence } from './answers.js';
import { dataforseo } from './dataforseo.js';
import { brave, exa, grok, you } from './answer-services.js';
import { serpapi } from './serpapi.js';
import { searchapi } from './searchapi.js';
import { prismForums, prismPlaces } from './prism.js';
import { googleSource } from './google.js';
import type { fetchPublic } from './crawler.js';
import { Headers } from 'undici';
export { searchConsoleProperty, propertyCoversDomain } from './google-property.js';
export { keywordDataConfigured, keywordOverview, keywordOverviewLimit } from './dataforseo.js';
export {
  brokenLinks, canonicalCheck, describeFailure, pageOutline, publicCheckLimits, PublicCheckError, publicTarget, readRobotsTxt, sitemapUrls,
} from './public-checks.js';
export { InspectionError, inspectUrl, propertyCoversUrl, urlInspectionEndpoint, type InspectionOptions,
  type UrlInspection } from './google-inspection.js';
export { searchAnalyticsEndpoint, searchConsolePages, searchConsolePagesUnder, type DateRange, type SearchPage } from './google-pages.js';
export { commonsApi, OpenImageError, openImage, openLicense, searchOpenImages, type OpenImage } from './commons-images.js';
export { describeWriter, hasWriter, listWriters, registerWriter, runWriter } from './writers.js';
export { defaultClaudeModel } from './anthropic-writer.js';
export { pinnedAgent, postPublic, requestPublic, type PinnedAgentOptions, type PostOptions,
  type RequestPublicOptions } from './outbound.js';
export { articleHtml, escapeHtml, mdxLinesInBlocks, mdxMarks, toolDocument, toolFrame, toolFrameAttributes, toolOffset,
  youtubeVideoId, youtubeWatchAddress, type ArticleHtmlOptions, type ArticleTool, type MdxMarks,
  type ToolFrameAttribute } from './article-html.js';
export { readVideo, VideoLookupError, youtubeOembed, type VideoDetails, type VideoLookupOptions } from './video-lookup.js';
export { videoThumbnail } from './video-search.js';
export { readStory, StoryReadError, storyText, storyTextLimit, visibleText, type StoryReadOptions, type StoryText } from './story-reader.js';
export { contactPoints, isRoleAddress, type ContactKind, type ContactPoint } from './contact-points.js';
export { transcriptText, transcriptTextLimit } from './video-transcript.js';
export { checkSiteOwnership, ownershipMetaTag, ownershipMetaValues, ownershipName, ownershipRecord, type OwnershipCheck,
  type OwnershipMethod, type OwnershipOptions } from './site-ownership.js';
export { CmsError, cmsKinds, ghostClient, ghostKeyValid, ghostToken, wordpressClient, type CmsAccount, type CmsClient,
  type CmsCover, type CmsKind, type CmsOptions, type CmsPost, type CmsPostStatus, type CmsSaved } from './cms.js';
export { checkIndexNowKey, indexNowEndpoint, indexNowKeyLocation, indexNowOutcome, newIndexNowKey, submitToIndexNow,
  type IndexNowOptions, type IndexNowOutcome, type IndexNowSubmission, type KeyFileCheck } from './indexnow.js';
export { matchesHost } from './contracts.js';
export { crawlerToken, crawlerUserAgent, fetchPublic } from './crawler.js';
export { sitemapPages, type SitemapPagesOptions } from './sitemaps.js';
import type { AccountContext, Context, Input, ProjectScope, ResearchPlugin } from './contracts.js';
export type * from './contracts.js';

const providers = new Map<string, ResearchPlugin>();
export function registerProvider(plugin: ResearchPlugin): void {
  if (
    !plugin ||
    plugin.version !== 1 ||
    !/^[a-z][a-z0-9-]{1,63}$/.test(plugin.id) ||
    typeof plugin.name !== 'string' ||
    typeof plugin.run !== 'function' ||
    typeof plugin.configured !== 'function' ||
    !plugin.operations ||
    !Object.keys(plugin.operations).length
  )
    throw new Error('Incompatible research provider manifest.');
  if (providers.has(plugin.id)) throw new Error('Duplicate research provider: ' + plugin.id);
  if (Object.values(plugin.operations).some(op => op.metering === 'per-call' &&
    (!op.metered || typeof plugin.planMeteredCalls !== 'function')))
    throw new Error('A per-call operation must declare metering and implement a local call estimate.');
  providers.set(plugin.id, plugin);
}
for (const plugin of [
  pageAudit,
  answerEvidence,
  dataforseo,
  serpapi,
  searchapi,
  prismPlaces,
  prismForums,
  brave,
  exa,
  grok,
  you,
  googleSource(false),
  googleSource(true),
])
  registerProvider(plugin);
// Operator-installed modules execute with the API process permissions. Tenant inputs never select module paths.
const require = createRequire(import.meta.url);
for (const path of (process.env.PINLER_PROVIDER_MODULES || '')
  .split(',')
  .map((s) => s.trim())
  .filter(Boolean)) {
  const loaded = require(path);
  registerProvider(loaded.default ?? loaded);
}
export function describeProvider(id: string, context: AccountContext = {}) {
  const p = providers.get(id);
  if (!p) throw new Error('Unknown provider.');
  return {
    id: p.id,
    name: p.name,
    capabilities: Object.keys(p.operations),
    configured: p.configured(context),
    credentialFields: p.credentialFields ?? [],
    operations: p.operations,
  };
}
export function listProviders(context: AccountContext = {}) {
  return [...providers.keys()].map((id) => describeProvider(id, context));
}
export function planMetering(id: string, capability: string, input: Input, project?: ProjectScope) {
  const plugin = providers.get(id);
  if (!plugin || !Object.hasOwn(plugin.operations, capability)) throw new Error('Unknown research operation.');
  const operation = plugin.operations[capability];
  plugin.validateInput?.(capability, input);
  const meteredRuns = operation.metered ? 1 : 0;
  const plannedCalls = operation.metering === 'per-call' ? plugin.planMeteredCalls!(capability, input, project) : null;
  if (plannedCalls !== null && (!Number.isSafeInteger(plannedCalls) || plannedCalls < 1 || plannedCalls > 2147483646))
    throw new Error('The provider returned an invalid metered call count.');
  return { meteredRuns, plannedCalls, units: plannedCalls ?? meteredRuns };
}
export type PageFetcher = typeof fetchPublic;
export function servedResponse(status: number, body: string, contentType: string) {
  return { status, body, headers: new Headers({ 'content-type': contentType }) };
}
// Audits pages the caller serves instead of fetching them, such as the invented sites of a demonstration workspace.
export async function auditServedPages(input: Input, context: Context, fetchResource: PageFetcher) {
  const { credentials: _, ...publicContext } = context;
  return applyRecommendations(await pageAudit.run('audit', input, context, fetchResource), publicContext);
}
export async function runProvider(id: string, capability: string, input: Input, context: Context) {
  const provider = providers.get(id);
  if (!provider || !Object.hasOwn(provider.operations, capability))
    throw new Error('Unsupported provider or operation.');
  if (!provider.configured(context))
    throw new Error('The selected provider needs credentials for this deployment or tenant.');
  const { credentials: _, ...publicContext } = context;
  return applyRecommendations(await provider.run(capability, input, context), publicContext);
}

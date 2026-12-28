// SPDX-License-Identifier: Apache-2.0
// Made from packages/runtime/api-client/src/audits/document.json. Change the document, then run "pnpm --filter @ever-pinler/runtime-api-generator generate".
import { operation } from '../../operation.ts';
import type { operations } from './schema.ts';

/** Compare two audits of the same scope */
export const compareAuditHistory = /* @__PURE__ */ operation<operations['compareAuditHistory']>('GET', '/v1/projects/{id}/audit-history/{baselineId}/compare/{currentId}');

/** Delete a crawl that is over */
export const deleteCrawl = /* @__PURE__ */ operation<operations['deleteCrawl']>('DELETE', '/v1/crawls/{crawlId}');

/** Read the campaign of an audit */
export const getAuditCampaign = /* @__PURE__ */ operation<operations['getAuditCampaign']>('GET', '/v1/projects/{id}/audit-campaign');

/** Read one crawl */
export const getCrawl = /* @__PURE__ */ operation<operations['getCrawl']>('GET', '/v1/crawls/{crawlId}');

/** Read one page of a crawl with its links and issues */
export const getCrawlPage = /* @__PURE__ */ operation<operations['getCrawlPage']>('GET', '/v1/crawls/{crawlId}/pages/{place}');

/** How to fix one issue */
export const getIssueFix = /* @__PURE__ */ operation<operations['getIssueFix']>('GET', '/v1/crawls/{crawlId}/issues/fix');

/** Read the health of a project's site */
export const getSiteHealth = /* @__PURE__ */ operation<operations['getSiteHealth']>('GET', '/v1/projects/{id}/site-health');

/** List a project's saved audits */
export const listAuditHistory = /* @__PURE__ */ operation<operations['listAuditHistory']>('GET', '/v1/projects/{id}/audit-history');

/** List the rules of the site audit */
export const listAuditRules = /* @__PURE__ */ operation<operations['listAuditRules']>('GET', '/v1/audit-rules');

/** List the issues a crawl found */
export const listCrawlIssues = /* @__PURE__ */ operation<operations['listCrawlIssues']>('GET', '/v1/crawls/{crawlId}/issues');

/** List the pages a crawl read */
export const listCrawlPages = /* @__PURE__ */ operation<operations['listCrawlPages']>('GET', '/v1/crawls/{crawlId}/pages');

/** List the crawls of a project */
export const listCrawls = /* @__PURE__ */ operation<operations['listCrawls']>('GET', '/v1/projects/{id}/crawls');

/** Ideas for links within the site */
export const listInternalLinkIdeas = /* @__PURE__ */ operation<operations['listInternalLinkIdeas']>('GET', '/v1/crawls/{crawlId}/link-ideas');

/** Pause a crawl */
export const pauseCrawl = /* @__PURE__ */ operation<operations['pauseCrawl']>('POST', '/v1/crawls/{crawlId}/pause');

/** Resume a paused crawl */
export const resumeCrawl = /* @__PURE__ */ operation<operations['resumeCrawl']>('POST', '/v1/crawls/{crawlId}/resume');

/** Start a crawl of a project's site */
export const startCrawl = /* @__PURE__ */ operation<operations['startCrawl']>('POST', '/v1/projects/{id}/crawls');

/** Stop a crawl */
export const stopCrawl = /* @__PURE__ */ operation<operations['stopCrawl']>('POST', '/v1/crawls/{crawlId}/stop');

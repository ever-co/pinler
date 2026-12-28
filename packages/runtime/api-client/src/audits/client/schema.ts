// SPDX-License-Identifier: Apache-2.0
// Made from packages/runtime/api-client/src/audits/document.json. Change the document, then run "pnpm --filter @ever-pinler/runtime-api-generator generate".
export interface paths {
    "/v1/audit-rules": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * List the rules of the site audit
         * @description Every rule of the sets of rules that are on for the workspace: its group, severity, why it matters and how to fix it.
         */
        get: operations["listAuditRules"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/crawls/{crawlId}": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Read one crawl */
        get: operations["getCrawl"];
        put?: never;
        post?: never;
        /**
         * Delete a crawl that is over
         * @description Its pages, links and issues go with it. The next crawl is compared with the one before it.
         */
        delete: operations["deleteCrawl"];
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/crawls/{crawlId}/issues": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * List the issues a crawl found
         * @description Each issue names its rule, its page and what was found. Without a filter of the change: the new and open ones.
         */
        get: operations["listCrawlIssues"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/crawls/{crawlId}/issues/fix": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * How to fix one issue
         * @description What the rule says about it, and a ready task for an agent that can change the site.
         */
        get: operations["getIssueFix"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/crawls/{crawlId}/link-ideas": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * Ideas for links within the site
         * @description For every page that may be shown in search results and that fewer than two pages link to: pages about the same
         *     thing, by the words of their titles, that could link to it. They are found when the crawl ends.
         */
        get: operations["listInternalLinkIdeas"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/crawls/{crawlId}/pages": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** List the pages a crawl read */
        get: operations["listCrawlPages"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/crawls/{crawlId}/pages/{place}": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Read one page of a crawl with its links and issues */
        get: operations["getCrawlPage"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/crawls/{crawlId}/pause": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /**
         * Pause a crawl
         * @description The round that runs ends and writes its pages. Resume goes on where it stopped.
         */
        post: operations["pauseCrawl"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/crawls/{crawlId}/resume": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /** Resume a paused crawl */
        post: operations["resumeCrawl"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/crawls/{crawlId}/stop": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /**
         * Stop a crawl
         * @description No more pages are read. The issues are found for the pages it read, and it ends as stopped.
         */
        post: operations["stopCrawl"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/projects/{id}/audit-campaign": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * Read the campaign of an audit
         * @description Every audit with the scope of the anchor, newest first. A completed one is compared with the newest earlier
         *     completed audit of the campaign inside the dates.
         */
        get: operations["getAuditCampaign"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/projects/{id}/audit-history": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * List a project's saved audits
         * @description Newest first. `from` and `to` are calendar days in UTC, both included.
         */
        get: operations["listAuditHistory"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/projects/{id}/audit-history/{baselineId}/compare/{currentId}": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * Compare two audits of the same scope
         * @description One entry per address of either audit, in the order of the addresses, with the state of the page in each audit and
         *     the findings of both.
         */
        get: operations["compareAuditHistory"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/projects/{id}/crawls": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** List the crawls of a project */
        get: operations["listCrawls"];
        put?: never;
        /**
         * Start a crawl of a project's site
         * @description Reads the rules for crawlers and the sitemaps, then the pages, in rounds that go on after a restart. One crawl of a
         *     workspace runs at a time.
         */
        post: operations["startCrawl"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/projects/{id}/site-health": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Read the health of a project's site */
        get: operations["getSiteHealth"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
}
export type webhooks = Record<string, never>;
export interface components {
    schemas: {
        /** @description The audits with the scope of the anchor. */
        AuditCampaign: {
            /** Format: uuid */
            anchorRunId: string;
            hasMore: boolean;
            items: components["schemas"]["CampaignItem"][];
            /** Format: int64 */
            limit: number;
            /** Format: int64 */
            offset: number;
            scope: components["schemas"]["AuditScope"];
        };
        /** @description Two audits compared page by page. */
        AuditComparison: {
            baseline: components["schemas"]["AuditSummary"];
            current: components["schemas"]["AuditSummary"];
            /** Format: int64 */
            limit: number;
            /** Format: int64 */
            offset: number;
            pages: components["schemas"]["PageChange"][];
            totalPages: number;
        };
        /** @description A page of the history. */
        AuditHistory: {
            hasMore: boolean;
            items: components["schemas"]["AuditSummary"][];
            /** Format: int64 */
            limit: number;
            /** Format: int64 */
            offset: number;
        };
        /** @description What an audit covered: where it began, how it found pages, how many it could read. */
        AuditScope: {
            /** @description `sitemaps` or `links`. */
            discovery: string;
            /** Format: int32 */
            pageLimit?: number | null;
            series?: string | null;
            sitemapUrl?: string | null;
            startUrl: string;
        };
        /** @description One audit, as the history lists it. */
        AuditSummary: {
            /** @description `unavailable`, `partial` or `recorded-scope`. */
            coverage: string;
            createdAt: string;
            /** Format: int32 */
            findings?: number | null;
            /** Format: uuid */
            id: string;
            /** Format: int32 */
            inspected?: number | null;
            reasons: string[];
            /** Format: int32 */
            remaining?: number | null;
            scope: components["schemas"]["AuditScope"];
            /** @description `running`, `completed` or `failed`. */
            status: string;
            /** Format: int32 */
            unavailable?: number | null;
        };
        /** @description The counts of one audit of a campaign against the audit before it. */
        CampaignComparison: {
            /** Format: uuid */
            baselineRunId: string;
            comparablePages: number;
            newlyReported?: number | null;
            noLongerReported?: number | null;
            unknown: number;
        };
        /** @description One audit of a campaign. */
        CampaignItem: {
            comparison?: components["schemas"]["CampaignComparison"] | null;
            coverage: string;
            createdAt: string;
            /** Format: int32 */
            findingCount?: number | null;
            /** Format: int32 */
            inspectedPages?: number | null;
            /** Format: uuid */
            runId: string;
            status: string;
        };
        /** @description How to crawl a site. Every field may be left out. */
        CrawlInput: {
            /**
             * Format: int32
             * @description The most links from the start: 20 when left out.
             */
            deepest?: number | null;
            /** @description No address that fits one of these patterns. */
            exclude?: string[] | null;
            /** @description Only addresses that fit one of these patterns, `*` for any text and `$` for the end. */
            include?: string[] | null;
            /**
             * Format: int32
             * @description The most pages to read: 500 when left out.
             */
            mostPages?: number | null;
            /**
             * Format: int32
             * @description Requests to one host at once: 2 when left out.
             */
            parallel?: number | null;
            /**
             * Format: int32
             * @description The pause between two requests to one host in milliseconds: 500 when left out.
             */
            pauseMs?: number | null;
            /** @description Whether the pages the sitemaps name are read too: yes when left out. */
            readsSitemaps?: boolean | null;
            /**
             * Format: uri
             * @description The first address. Without it: the home page of the project's domain.
             */
            start?: string | null;
            /** @description Whether the other names below the domain, such as its blog, belong to the site: no when left out. */
            withNamesBelow?: boolean | null;
        };
        /** @description One crawl. */
        CrawlView: {
            /** Format: date-time */
            createdAt: string;
            /** Format: date-time */
            endedAt?: string | null;
            /** Format: int32 */
            errors: number;
            /**
             * Format: int32
             * @description From 0 to 100, once the crawl is over.
             */
            health?: number | null;
            /** Format: uuid */
            id: string;
            /** @description Why it failed. */
            message?: string | null;
            /** Format: int32 */
            notices: number;
            /**
             * Format: int32
             * @description Addresses read so far.
             */
            pages: number;
            plan: components["schemas"]["Plan"];
            /** Format: uuid */
            projectId?: string | null;
            start: string;
            /** @description `running`, `paused`, `stopping`, `done`, `stopped` or `failed`. */
            state: string;
            /** Format: int32 */
            warnings: number;
        };
        /** @description One finding of a page in two audits. */
        FindingChange: {
            baselineEvidence: number[];
            currentEvidence: number[];
            key: string;
            reason?: string | null;
            /** @description `both`, `no-longer-reported`, `newly-reported` or `unknown`. */
            state: string;
            title: string;
        };
        /** @description The issues of one group in the last crawl. */
        GroupCount: {
            /** Format: int32 */
            errors: number;
            group: string;
            /** Format: int32 */
            notices: number;
            /** Format: int32 */
            warnings: number;
        };
        /** @description One point of the trend. */
        HealthPoint: {
            /** Format: date-time */
            at: string;
            /** Format: uuid */
            crawl: string;
            /** Format: int32 */
            errors: number;
            /** Format: int32 */
            health?: number | null;
            /** Format: int32 */
            notices: number;
            /** Format: int32 */
            pages: number;
            /** Format: int32 */
            warnings: number;
        };
        /** @description How to fix one issue, for a person and for an agent. */
        IssueFix: {
            /** @description How to fix it. */
            fix: string;
            issue: components["schemas"]["IssueRow"];
            /** @description A task to give an agent that can change the site: the page, what was found, what to do and what to expect. */
            prompt: string;
            /** @description Why it matters. */
            why: string;
        };
        /** @description A page of the issues. */
        IssueList: {
            items: components["schemas"]["IssueRow"][];
            /** Format: int64 */
            total: number;
        };
        /** @description One issue with what its rule says. */
        IssueRow: {
            address: string;
            /** @description `new`, `open` or `fixed`, against the crawl before. */
            change: string;
            evidence: string;
            group?: string | null;
            /** @description Rule, page and part: the same in every crawl. */
            key: string;
            part?: string | null;
            related: string[];
            rule: string;
            /** @description `error`, `warning` or `notice`. */
            severity: string;
            title?: string | null;
        };
        /** @description A link that could help a page. */
        LinkIdea: {
            /**
             * Format: uri
             * @description The page that could link.
             */
            from: string;
            /** @description The words their titles share. */
            shared: string[];
            /**
             * Format: uri
             * @description The page it could link to, which few pages link to.
             */
            to: string;
        };
        /** @description A link of one page. */
        LinkRow: {
            /** @description The other end: where the link goes, or the page it comes from. */
            address: string;
            anchor: string;
            inside: boolean;
            nofollow: boolean;
            /** @description `body`, `navigation`, `header`, `footer` or `aside`. */
            place: string;
        };
        /** @description One address in two audits. */
        PageChange: {
            /** @description `inspected`, `unavailable`, `discovered` or `unobserved`. */
            baseline: string;
            current: string;
            findings: components["schemas"]["FindingChange"][];
            url: string;
        };
        /** @description One page with its links and its issues. */
        PageDetail: {
            issues: components["schemas"]["IssueRow"][];
            linksIn: components["schemas"]["LinkRow"][];
            linksOut: components["schemas"]["LinkRow"][];
            page: components["schemas"]["PageRow"];
        };
        /** @description A page of the pages table. */
        PageList: {
            items: components["schemas"]["PageRow"][];
            /**
             * Format: int64
             * @description Pages that fit the filters.
             */
            total: number;
        };
        /** @description One address a crawl read. */
        PageRow: {
            address: string;
            asked: string;
            /** Format: int64 */
            bytes?: number | null;
            /** Format: int32 */
            depth?: number | null;
            /** Format: int32 */
            firstByteMs?: number | null;
            /** Format: int32 */
            linksIn: number;
            /** Format: int32 */
            linksOut: number;
            /**
             * @description `read`, `not_html`, `refused`, `leads_away`, `redirect_loop`, `too_many_redirects`, `redirected`,
             *     `broken_redirect`, `robots_refused` or `no_answer`.
             */
            outcome: string;
            /**
             * Format: int32
             * @description Its place in the crawl.
             */
            place: number;
            /** Format: int32 */
            status?: number | null;
            title?: string | null;
            /** Format: int32 */
            words: number;
        };
        /** @description How a person wants a site crawled. */
        Plan: {
            /**
             * Format: int32
             * @description The most links from the start.
             */
            deepest: number;
            /** @description No address that fits one of these patterns. */
            exclude?: string[];
            /** @description Only addresses that fit one of these patterns, `*` for any text and `$` for the end. Empty: every address. */
            include?: string[];
            /**
             * Format: int32
             * @description The most pages to read.
             */
            mostPages: number;
            /**
             * Format: int32
             * @description Requests to one host at once.
             */
            parallel: number;
            /**
             * Format: int32
             * @description The pause between two requests to one host, in milliseconds.
             */
            pauseMs: number;
            /** @description Whether the pages the sitemaps name are read too. */
            readsSitemaps: boolean;
            /**
             * Format: uri
             * @description The first address.
             */
            start: string;
            /** @description Whether the other names below the host of the start belong to the site, such as `blog.` of the start's host. */
            withNamesBelow?: boolean;
        };
        /** @description One rule of the site audit. */
        RuleView: {
            /** @description How to fix it. */
            fix: string;
            /**
             * @description `answers`, `redirects`, `indexing`, `titles`, `descriptions`, `headings`, `content`, `links`, `images`,
             *     `languages`, `sitemaps`, `data`, `speed` or `experience`.
             */
            group: string;
            /** @description Its id, the same in every crawl. */
            id: string;
            /** @description `page` when it looks at one page, `site` when it compares pages. */
            reach: string;
            /** @description `error`, `warning` or `notice`. */
            severity: string;
            title: string;
            /** @description Why it matters. */
            why: string;
        };
        /** @description The health of a project's site. */
        SiteHealth: {
            /** @description How the health is counted. */
            formula: string;
            /** @description The issues of the last crawl by group. */
            groups: components["schemas"]["GroupCount"][];
            last?: components["schemas"]["CrawlView"] | null;
            running?: components["schemas"]["CrawlView"] | null;
            /** @description The crawls that ended, the oldest first, at most the last 30. */
            trend: components["schemas"]["HealthPoint"][];
        };
    };
    responses: never;
    parameters: never;
    requestBodies: never;
    headers: never;
    pathItems: never;
}
export type $defs = Record<string, never>;
export interface operations {
    listAuditRules: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description The rules, by id. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["RuleView"][];
                };
            };
        };
    };
    getCrawl: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description The crawl. */
                crawlId: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description The crawl. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["CrawlView"];
                };
            };
        };
    };
    deleteCrawl: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description The crawl. */
                crawlId: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description The crawl that was deleted. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["CrawlView"];
                };
            };
        };
    };
    listCrawlIssues: {
        parameters: {
            query?: {
                /** @description Only issues of this page. */
                address?: string;
                /** @description Only `new`, `open` or `fixed` issues. Without it: new and open. */
                change?: string;
                /** @description Only issues of the rules of this group. */
                group?: string;
                /** @description How many entries to return */
                limit?: number;
                /** @description How many entries to skip */
                offset?: number;
                /** @description Only issues of this rule. */
                rule?: string;
                /** @description Only issues of this severity. */
                severity?: string;
            };
            header?: never;
            path: {
                /** @description The crawl. */
                crawlId: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description The issues that fit, errors first, with their number. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["IssueList"];
                };
            };
        };
    };
    getIssueFix: {
        parameters: {
            query: {
                /** @description The key of the issue. */
                key: string;
            };
            header?: never;
            path: {
                /** @description The crawl. */
                crawlId: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Why it matters, how to fix it, and the task for an agent. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["IssueFix"];
                };
            };
        };
    };
    listInternalLinkIdeas: {
        parameters: {
            query?: {
                /** @description Only the ideas of the page at this address that could link. */
                from?: string;
                /** @description How many entries to return */
                limit?: number;
                /** @description How many entries to skip */
                offset?: number;
                /** @description Only the ideas of the page at this address that could be linked to. */
                to?: string;
            };
            header?: never;
            path: {
                /** @description The crawl. */
                crawlId: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description The ideas: the page that could link, the page it could link to, and the words they share. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["LinkIdea"][];
                };
            };
        };
    };
    listCrawlPages: {
        parameters: {
            query?: {
                /** @description How many entries to return */
                limit?: number;
                /** @description How many entries to skip */
                offset?: number;
                order?: "place" | "slowest" | "fewestWords" | "fewestLinksIn" | "deepest";
                /** @description Only pages with this outcome. */
                outcome?: string;
                /** @description A piece of the address or the title. */
                search?: string;
                /** @description Only pages with this status. */
                status?: number;
            };
            header?: never;
            path: {
                /** @description The crawl. */
                crawlId: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description The pages that fit, with their number. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["PageList"];
                };
            };
        };
    };
    getCrawlPage: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description The crawl. */
                crawlId: string;
                /** @description The place of the page in the crawl. */
                place: number;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description The page, the links on it, the pages that link to it, its issues. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["PageDetail"];
                };
            };
        };
    };
    pauseCrawl: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description The crawl. */
                crawlId: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description The crawl, paused. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["CrawlView"];
                };
            };
        };
    };
    resumeCrawl: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description The crawl. */
                crawlId: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description The crawl, running again. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["CrawlView"];
                };
            };
        };
    };
    stopCrawl: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description The crawl. */
                crawlId: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description The crawl, stopping. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["CrawlView"];
                };
            };
        };
    };
    getAuditCampaign: {
        parameters: {
            query: {
                /** @description The audit whose scope makes the campaign. */
                anchorRunId: string;
                /** @description The first day, YYYY-MM-DD in UTC. */
                from?: string;
                /** @description From 1 to 50, 10 when left out. */
                limit?: number;
                /** @description Audits before the first one. */
                offset?: number;
                /** @description The last day, YYYY-MM-DD in UTC. */
                to?: string;
            };
            header?: never;
            path: {
                /** @description The project. */
                id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description A page of the campaign. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["AuditCampaign"];
                };
            };
        };
    };
    listAuditHistory: {
        parameters: {
            query?: {
                /** @description The first day, YYYY-MM-DD in UTC. */
                from?: string;
                /** @description From 1 to 50, 10 when left out. */
                limit?: number;
                /** @description Audits before the first one. */
                offset?: number;
                /** @description The last day, YYYY-MM-DD in UTC. */
                to?: string;
            };
            header?: never;
            path: {
                /** @description The project. */
                id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description A page of audits. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["AuditHistory"];
                };
            };
        };
    };
    compareAuditHistory: {
        parameters: {
            query?: {
                /** @description Pages, from 1 to 50, 10 when left out. */
                limit?: number;
                /** @description Pages before the first one. */
                offset?: number;
            };
            header?: never;
            path: {
                /** @description The earlier audit. */
                baselineId: string;
                /** @description The later audit. */
                currentId: string;
                /** @description The project. */
                id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Both audits and a page of addresses. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["AuditComparison"];
                };
            };
        };
    };
    listCrawls: {
        parameters: {
            query?: {
                /** @description How many entries to return */
                limit?: number;
                /** @description How many entries to skip */
                offset?: number;
            };
            header?: never;
            path: {
                /** @description The project. */
                id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description The crawls, the newest first. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["CrawlView"][];
                };
            };
        };
    };
    startCrawl: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description The project. */
                id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["CrawlInput"];
            };
        };
        responses: {
            /** @description The crawl, running. */
            201: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["CrawlView"];
                };
            };
        };
    };
    getSiteHealth: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description The project. */
                id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description The formula, the last crawl, the trend and the issues by group. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["SiteHealth"];
                };
            };
        };
    };
}

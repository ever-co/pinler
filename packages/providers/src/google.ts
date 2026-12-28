import { z } from 'zod';
import {
  matchesHost,
  projectHost,
  textField,
  type Context,
  type ResearchPlugin,
  type Result,
} from './contracts.js';
import { jsonRequest, num, rows, str } from './vendor-utils.js';
import { propertyCoversDomain, searchConsoleProperty } from './google-property.js';

const connection = z.object({
  domain: z.hostname(),
  siteUrl: z.string().optional(),
  propertyId: z.string().regex(/^\d{1,20}$/).optional(),
  accessToken: z.string().min(1).optional(),
  refreshToken: z.string().optional(),
  clientId: z.string().optional(),
  clientSecret: z.string().optional(),
});
function account(tenantId?: string, credentials?: Record<string, string>) {
  if (credentials !== undefined) {
    const parsed = connection.safeParse(credentials);
    return parsed.success ? parsed.data : undefined;
  }
  if (!tenantId || !process.env.PINLER_GOOGLE_CONNECTIONS) return undefined;
  let config: Record<string, unknown>;
  try {
    config = z.record(z.string(), z.unknown()).parse(JSON.parse(process.env.PINLER_GOOGLE_CONNECTIONS));
  } catch {
    throw new Error('Invalid Google connection configuration.');
  }
  if (!Object.hasOwn(config, tenantId)) return undefined;
  const parsed = connection.safeParse(config[tenantId]);
  return parsed.success ? parsed.data : undefined;
}
async function token(c: z.infer<typeof connection>) {
  if (c.refreshToken && c.clientId && c.clientSecret) {
    const raw = await jsonRequest(
      'https://oauth2.googleapis.com/token',
      {
        method: 'POST',
        body: new URLSearchParams({
          grant_type: 'refresh_token',
          refresh_token: c.refreshToken,
          client_id: c.clientId,
          client_secret: c.clientSecret,
        }),
      },
      'Google authorization',
    );
    if (!raw.access_token) throw new Error('Google did not return an access token.');
    return str(raw.access_token);
  }
  if (c.accessToken) return c.accessToken;
  throw new Error('Configure OAuth credentials for this tenant.');
}
// The saved Search Console property and a way to get a fresh access token, for calls made outside a research run.
export function searchConsoleAccess(credentials: Record<string, string>) {
  const c = account(undefined, credentials);
  if (!c?.siteUrl) return undefined;
  const property = searchConsoleProperty(c.siteUrl);
  if (!property) return undefined;
  const hasAccessToken = Boolean(c.accessToken);
  const canRefresh = Boolean(c.refreshToken && c.clientId && c.clientSecret);
  if (!hasAccessToken && !canRefresh) return undefined;
  return { siteUrl: c.siteUrl, property, token: () => token(c) };
}
export function googleSource(analytics: boolean): ResearchPlugin {
  const id = analytics ? 'google-analytics' : 'search-console',
    cap = analytics ? 'traffic' : 'performance';
  return {
    id,
    name: analytics ? 'Google Analytics 4' : 'Google Search Console',
    version: 1,
    credentialFields: [
      { name: 'domain', label: 'Project domain', secret: false, required: true },
      analytics
        ? { name: 'propertyId', label: 'GA4 property ID', secret: false, required: true }
        : { name: 'siteUrl', label: 'Search Console property', secret: false, required: true },
      { name: 'accessToken', label: 'Temporary access token', secret: true },
      { name: 'clientId', label: 'OAuth client ID', secret: false },
      { name: 'clientSecret', label: 'OAuth client secret', secret: true },
      { name: 'refreshToken', label: 'OAuth refresh token', secret: true },
    ],
    configured: (ctx) => {
      const c = account(ctx.tenantId, ctx.credentials);
      const property = c?.siteUrl && searchConsoleProperty(c.siteUrl);
      return Boolean(
        c &&
        (c.accessToken || (c.clientId && c.clientSecret && c.refreshToken)) &&
        (analytics ? c.propertyId : property && propertyCoversDomain(property, c.domain.toLowerCase())),
      );
    },
    operations: {
      [cap]: {
        description: analytics
          ? 'Read landing page sessions and active users.'
          : 'Read Google clicks and impressions by query and page.',
        fields: [
          textField('startDate', 'Start date (YYYY-MM-DD)', true),
          textField('endDate', 'End date (YYYY-MM-DD)', true),
        ],
      },
    },
    async run(_cap, input, ctx: Context): Promise<Result> {
      const { startDate, endDate } = z
        .object({ startDate: z.iso.date(), endDate: z.iso.date() })
        .parse(input);
      if (endDate < startDate) throw new Error('The end date must follow the start date.');
      const c = account(ctx.tenantId, ctx.credentials);
      const host = projectHost(ctx);
      const property = !analytics && c?.siteUrl ? searchConsoleProperty(c.siteUrl) : undefined;
      if (
        !c ||
        !matchesHost(host, c.domain.toLowerCase()) ||
        (!analytics && (!property || !propertyCoversDomain(property, host)))
      )
        throw new Error('The selected property is not configured for this tenant and project domain.');
      const hostPattern = '([a-z0-9-]+\\.)*' + host.replaceAll('.', '\\.');
      const bearer = await token(c),
        headers = {
          authorization: 'Bearer ' + bearer,
          'content-type': 'application/json',
        };
      const result: Result = { observations: [], recommendations: [] };
      const pageSize = 500,
        limit = 5000;
      for (let offset = 0; offset < limit; offset += pageSize) {
        const url = analytics
          ? 'https://analyticsdata.googleapis.com/v1beta/properties/' + c.propertyId + ':runReport'
          : 'https://www.googleapis.com/webmasters/v3/sites/' +
            encodeURIComponent(c.siteUrl!) +
            '/searchAnalytics/query';
        const body = analytics
          ? {
              dateRanges: [{ startDate, endDate }],
              dimensions: [{ name: 'landingPagePlusQueryString' }],
              dimensionFilter: {
                filter: {
                  fieldName: 'hostName',
                  stringFilter: {
                    matchType: 'FULL_REGEXP',
                    value: hostPattern,
                    caseSensitive: false,
                  },
                },
              },
              metrics: [{ name: 'sessions' }, { name: 'activeUsers' }],
              limit: String(pageSize),
              offset: String(offset),
              orderBys: [{ dimension: { dimensionName: 'landingPagePlusQueryString' } }],
            }
          : {
              startDate,
              endDate,
              dimensions: ['query', 'page'],
              rowLimit: pageSize,
              startRow: offset,
              dimensionFilterGroups: [
                {
                  filters: [
                    {
                      dimension: 'page',
                      operator: 'includingRegex',
                      expression: '(?i)^https?://' + hostPattern + '(:[0-9]+)?(/|$)',
                    },
                  ],
                },
              ],
            };
        const data = await jsonRequest(
            url,
            { method: 'POST', headers, body: JSON.stringify(body) },
            'Google reporting',
          ),
          batch = rows(data.rows);
        for (const r of batch) {
          if (analytics) {
            const label = str(rows(r.dimensionValues)[0]?.value),
              metrics = rows(r.metricValues);
            const metric = (index: number) => {
              const value = str(metrics[index]?.value);
              return /^\d+$/.test(value) ? Number(value) : null;
            };
            result.observations.push({
              kind: 'analytics-sessions',
              label,
              value: metric(0),
              details: {
                property: c.propertyId,
                startDate,
                endDate,
                activeUsers: metric(1),
              },
            });
          } else {
            const [query, page] = Array.isArray(r.keys) ? r.keys : ['', ''];
            const target = typeof page === 'string' ? URL.parse(page) : null;
            if (
              !target ||
              !['http:', 'https:'].includes(target.protocol) ||
              target.username ||
              target.password ||
              !matchesHost(target.hostname, host) ||
              (property?.prefix && !target.href.startsWith(property.prefix.href))
            )
              continue;
            result.observations.push({
              kind: 'search-clicks',
              label: str(query),
              url: str(page),
              value: num(r.clicks),
              details: {
                property: c.siteUrl,
                startDate,
                endDate,
                impressions: r.impressions,
                ctr: r.ctr,
                averagePosition: r.position,
              },
            });
          }
        }
        if (
          batch.length < pageSize ||
          (analytics && typeof data.rowCount === 'number' && data.rowCount <= offset + batch.length)
        )
          break;
        if (offset + pageSize === limit)
          result.observations.push({
            kind: 'collection-limit',
            label: 'Row limit reached',
            value: limit,
            details: { startDate, endDate },
          });
      }
      return result;
    },
  };
}

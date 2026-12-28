import { isIP } from 'node:net';
import { z } from 'zod';
import {
  credential, matchesHost, projectHost, textField,
  type Context, type Field, type Input, type Observation, type ResearchPlugin,
} from './contracts.js';
import { jsonRequest, num, obj, safeLink, str, type Row } from './vendor-utils.js';

// Gateway origins are supplied by the operator during provisioning. Tenant input selects only search parameters.
function gatewayOrigin(variable: string): URL | undefined {
  try {
    const url = new URL(process.env[variable] ?? '');
    const host = url.hostname;
    if (url.protocol !== 'https:' || url.username || url.password || url.port || url.pathname !== '/' ||
        url.search || url.hash || !host.includes('.') || host.endsWith('.localhost') || host.endsWith('.local') ||
        isIP(host.replace(/^\[|\]$/g, ''))) return undefined;
    return url;
  } catch {
    return undefined;
  }
}

function website(value: unknown) {
  const raw = str(value).trim();
  if (!raw) return undefined;
  if (/^https?:\/\//i.test(raw)) return safeLink(raw);
  return /^[\w.-]+\.[a-z]{2,}(?:\/[^\s]*)?$/i.test(raw) ? safeLink('https://' + raw) : undefined;
}

function place(row: Row, project: Context): Observation | undefined {
  const id = str(row.place_id);
  const name = str(row.name);
  if (!id || !name) return;
  const url = website(row.website);
  return {
    kind: 'local-listing', label: name, value: num(row.rating), url,
    details: {
      placeId: id, reviewCount: num(row.reviews), latitude: num(row.lat), longitude: num(row.lng),
      openNow: typeof row.open_now === 'boolean' ? row.open_now : null,
      projectWebsite: url ? matchesHost(new URL(url).hostname, projectHost(project)) : null,
    },
  };
}

function post(row: Row): Observation | undefined {
  const id = str(row.id);
  const title = str(row.title);
  if (!id || !title) return;
  return {
    kind: 'forum-discussion', label: title, value: num(row.score),
    details: { postId: id, forum: str(row.forum) || null, comments: num(row.num_comments), createdUtc: num(row.created_utc) },
  };
}

interface Gateway {
  id: string;
  name: string;
  operation: string;
  description: string;
  path: string;
  keyVariable: string;
  originVariable: string;
  continuation: string;
  fields: Field[];
  parseRow(row: Row, project: Context): Observation | undefined;
}

const query = z.string().trim().min(1).max(500);
const resultLimit = z.union([z.number(), z.string().regex(/^\d+$/).transform(Number)])
  .pipe(z.number().int().min(1).max(20)).default(2);
const limitField: Field = { name: 'limit', label: 'Results per request (1–20)', type: 'number', placeholder: '2' };

function pageInput(operation: string, input: Input) {
  return {
    q: query.parse(input.query),
    limit: resultLimit.parse(input.limit),
    near: operation === 'places' ? query.parse(input.near) : undefined,
  };
}

function prism(gateway: Gateway): ResearchPlugin {
  return {
    id: gateway.id, name: gateway.name, version: 1,
    credentialFields: [{ name: 'apiKey', label: 'Gateway API key', secret: true, required: true }],
    configured: (ctx) => Boolean(gatewayOrigin(gateway.originVariable) && credential(ctx, 'apiKey', gateway.keyVariable)),
    operations: { [gateway.operation]: { metered: true, metering: 'per-call', description: gateway.description, fields: gateway.fields } },
    planMeteredCalls(_capability, input) {
      pageInput(gateway.operation, input);
      return 1;
    },
    async run(_capability, input, ctx) {
      const endpoint = gatewayOrigin(gateway.originVariable);
      if (!endpoint) throw new Error('Configure the provisioned HTTPS gateway origin on the server.');
      const { q, limit, near } = pageInput(gateway.operation, input);
      const url = new URL(gateway.path, endpoint);
      url.searchParams.set('q', q);
      url.searchParams.set('limit', String(limit));
      if (near) url.searchParams.set('near', near);
      else url.searchParams.set('sort', 'new');
      const data = await jsonRequest(url, { headers: { 'X-API-Key': credential(ctx, 'apiKey', gateway.keyVariable)! } }, gateway.name);
      if (data.error || !Array.isArray(data.data)) throw new Error('The gateway returned no usable results envelope.');
      const meta = obj(data.meta);
      const page = data.data.slice(0, limit);
      const observations: Observation[] = [];
      for (const [index, entry] of page.entries()) {
        const observation = gateway.parseRow(obj(entry), ctx);
        if (observation) observations.push({ ...observation, details: { ...observation.details, resultOrder: index + 1 } });
      }
      const next = meta[gateway.continuation];
      const moreAvailable = next === null ? false : typeof next === 'string' && next.length > 0 ? true : null;
      const coverage = {
        kind: 'research-page', label: q, value: observations.length,
        details: {
          method: gateway.operation, near: url.searchParams.get('near'), requestedLimit: limit,
          returned: data.data.length, unusable: page.length - observations.length,
          reportedCount: num(meta.count), moreAvailable,
          coverage: observations.length === data.data.length ? 'supplied' : 'partial', supplierRequests: 1,
        },
      };
      return { observations: [coverage, ...observations], recommendations: [] };
    },
  };
}

export const prismPlaces = prism({
  id: 'prism-places', name: 'Prism Places', operation: 'places', path: '/v1/places/search',
  description: 'Inspect businesses, websites, locations and review counts returned for a local query.',
  keyVariable: 'PRISM_PLACES_API_KEY', originVariable: 'PRISM_PLACES_API_ORIGIN', continuation: 'next_page',
  fields: [textField('query', 'Business or category', true), textField('near', 'City or area', true), limitField],
  parseRow: place,
});
export const prismForums = prism({
  id: 'prism-forums', name: 'Prism Forums', operation: 'discussions', path: '/v1/posts/search',
  description: 'Research recent community discussions, observed wording and engagement for a topic.',
  keyVariable: 'PRISM_FORUMS_API_KEY', originVariable: 'PRISM_FORUMS_API_ORIGIN', continuation: 'after',
  fields: [textField('query', 'Topic or buyer question', true), limitField],
  parseRow: post,
});

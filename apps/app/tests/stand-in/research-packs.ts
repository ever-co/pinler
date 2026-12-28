// SPDX-License-Identifier: Apache-2.0
// The research packs of the stand-in server: one for shops in English, one for search in Spain. Harbor Cafe already
// keeps the site audit of the first, with fewer pages than the pack asks for.
import type { Project } from '@ever-pinler/runtime-api-client';
import type { ConnectionsProvider, PackCheck, PackPreview, WatchItem } from '@ever-pinler/runtime-api-client/api';
import { type Found, idOf, notFound, now, problem, type ResearchState } from './research-state.ts';

const packPath = /^\/api\/v1\/projects\/[^/]+\/packs(?:\/([^/]+)(\/apply)?)?$/;

export const isPackAddress = (pathname: string) => packPath.test(pathname);

type Part = Pick<PackCheck, 'name' | 'kind' | 'providerId' | 'capability' | 'fieldLabels'> & {
  place: number;
  inputOf: (project: Project) => PackCheck['input'];
};
type Pack = Omit<PackPreview, 'compatible' | 'created' | 'checks'> & { parts: readonly Part[] };

const packs: readonly Pack[] = [
  {
    schemaVersion: 1,
    id: 'retail-discovery',
    revision: 1,
    category: 'industry',
    language: 'en',
    name: 'Retail discovery',
    description: 'Track return-policy search results, buyer questions and the storefront’s technical health.',
    parts: [
      {
        place: 1,
        name: 'Return policy search',
        kind: 'keyword',
        providerId: 'made-up-keywords',
        capability: 'rank',
        fieldLabels: { keyword: 'Keyword', device: 'Device', country: 'Country' },
        inputOf: ({ domain, market }) => ({ keyword: `${domain} return policy`, device: 'desktop', country: market }),
      },
      {
        place: 2,
        name: 'Returns in AI answers',
        kind: 'prompt',
        providerId: 'made-up-answers',
        capability: 'answers',
        fieldLabels: { prompt: 'Buyer question', brand: 'Brand' },
        inputOf: ({ domain }) => ({ prompt: `How do I return an order from ${domain}?`, brand: domain }),
      },
      {
        place: 3,
        name: 'Storefront site audit',
        kind: 'page',
        providerId: 'made-up-audit',
        capability: 'audit',
        fieldLabels: { url: 'Page address', maxPages: 'Pages to read' },
        inputOf: ({ domain }) => ({ url: `https://${domain}/`, maxPages: 3 }),
      },
    ],
  },
  {
    schemaVersion: 1,
    id: 'search-es',
    revision: 1,
    category: 'locale',
    market: 'ES',
    language: 'es',
    name: 'Spanish search',
    description: 'Track how the brand is found in Spain.',
    parts: [
      {
        place: 4,
        name: 'Búsqueda de marca',
        kind: 'keyword',
        providerId: 'made-up-keywords',
        capability: 'rank',
        fieldLabels: { keyword: 'Keyword', device: 'Device', country: 'Country' },
        inputOf: ({ domain, market }) => ({ keyword: `${domain} opiniones`, device: 'mobile', country: market }),
      },
    ],
  },
];

const checkIdOf = (place: number) => idOf(0x7a00 + place);

/** The check of the first pack that Harbor Cafe keeps, as somebody changed it. */
export const changedCheck = (project: string): WatchItem => ({
  id: checkIdOf(3),
  projectId: project,
  name: 'Storefront site audit',
  kind: 'page',
  providerId: 'made-up-audit',
  capability: 'audit',
  input: { url: 'https://harbor-cafe.example.com/', maxPages: 1 },
  createdAt: '2026-12-02T09:00:00.000Z',
});

const fits = (pack: Pack, project: Project) =>
  (!pack.market || pack.market === project.market) && (!pack.language || pack.language === project.language);

function stateOf(kept: WatchItem | undefined, input: PackCheck['input']): PackCheck['state'] {
  if (!kept) return 'new';
  return JSON.stringify(kept.input) === JSON.stringify(input) ? 'saved' : 'different';
}

function previewOf(state: ResearchState, project: Project, providers: readonly ConnectionsProvider[], pack: Pack, created: number): PackPreview {
  const { parts, ...info } = pack;
  const checks = parts.map(({ place, inputOf, ...part }): PackCheck => {
    const supplier = providers.find(({ id }) => id === part.providerId);
    const input = inputOf(project);
    const kept = state.watches.find((one) => one.id === checkIdOf(place) && one.projectId === project.id);
    return {
      ...part,
      id: checkIdOf(place),
      projectId: project.id,
      providerName: supplier?.name ?? part.providerId,
      input,
      ready: supplier?.configured ?? false,
      state: stateOf(kept, input),
    };
  });
  return { ...info, compatible: fits(pack, project), created, checks };
}

/** Puts the missing checks of a pack on the watchlist, once each. */
function apply(state: ResearchState, project: Project, providers: readonly ConnectionsProvider[], pack: Pack, body: unknown): Found {
  const { revision } = (body ?? {}) as { revision?: unknown };
  if (revision !== pack.revision) return problem(409, 'conflict', 'Pack revision changed. Preview again.');
  if (!fits(pack, project)) return problem(409, 'conflict', 'Pack locale differs from the project.');
  const missing = previewOf(state, project, providers, pack, 0).checks.filter((check) => check.state === 'new');
  for (const { id, name, kind, providerId, capability, input } of missing)
    state.watches.unshift({ id, projectId: project.id, name, kind, providerId, capability, input, createdAt: now });
  return { status: 200, value: previewOf(state, project, providers, pack, missing.length) };
}

export function answerPacks(state: ResearchState, project: Project, providers: readonly ConnectionsProvider[], pathname: string, body: unknown): Found {
  const [, id, then] = packPath.exec(pathname) ?? [];
  if (!id) return { status: 200, value: packs.map(({ parts, ...info }) => ({ ...info, compatible: fits({ parts, ...info }, project), count: parts.length })) };
  const pack = packs.find((one) => one.id === id);
  if (!pack) return notFound('Research pack not found.');
  if (then) return apply(state, project, providers, pack, body);
  return { status: 200, value: previewOf(state, project, providers, pack, 0) };
}

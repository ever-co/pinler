// SPDX-License-Identifier: Apache-2.0
// Where a press release of the stand-in goes and where it went live: two made-up news services, and the pages the person
// adds, read the way the server reads them. A page on gone.example.com is gone, one on walled.example.com refuses to be
// read, one on quiet.test does not name the release, and any other carries it, with a nofollow link on news-wire. The
// referring domains and the citations in AI answers come from fixed lists of sites. Nothing is fetched.
import type { PressDistribution, PressOutlet, PressPickup } from '@ever-pinler/runtime-api-client/api';

interface Answer {
  status: number;
  value: unknown;
}

const readAt = '2026-12-18T09:00:00Z';
const ok = (value: unknown): Answer => ({ status: 200, value });
const refused = (status: number, message: string): Answer => ({ status, value: { message } });

const outlets: PressOutlet[] = [
  {
    destinationId: 'directory:news-wire',
    name: 'News Wire',
    url: 'https://news-wire.example.com/send',
    cost: 'paid',
    plans: [{ name: 'One release', price: 99, currency: 'USD', period: 'once', from: false, linkKind: null }],
    generatedText: 'disclose',
    rulesUrl: 'https://news-wire.example.com/rules',
    checklist: ['One release a day.', 'Say when a tool wrote the text.'],
  },
  {
    destinationId: 'directory:open-press',
    name: 'Open Press',
    url: 'https://open-press.example.com/submit',
    cost: 'free',
    plans: [],
    generatedText: 'allowed',
    rulesUrl: null,
    checklist: [],
  },
];

/** Referring domains of the sites the stand-in knows. */
const domains: Record<string, number> = { 'daily.test': 900, 'news-wire.example.com': 120, 'quiet.test': 40 };

/** What the AI answers of the project cited, by site. */
const citations: Record<string, PressPickup['citations']> = {
  'daily.test': {
    times: 5,
    engines: ['chatgpt', 'perplexity'],
    questions: ['Where do cafes publish their menu for apps?', 'Which cafes answer questions about their menu?'],
  },
};
const neverCited: PressPickup['citations'] = { times: 0, engines: [], questions: [] };

function hostOf(url: string): string | null {
  try {
    const address = new URL(url);
    if (address.protocol !== 'https:') return null;
    return address.hostname.replace(/^www\./, '');
  } catch {
    return null;
  }
}

function read(pickup: PressPickup): PressPickup {
  const site = pickup.site;
  const state = (() => {
    if (site === 'gone.example.com') return 'gone';
    if (site === 'walled.example.com') return 'unreadable';
    if (site === 'quiet.test') return 'missing';
    return 'live';
  })();
  const linked = state === 'live';
  const count = domains[site];
  return {
    ...pickup,
    state,
    linkHref: linked ? 'https://harbor-cafe.example.com/' : null,
    linkRel: linked && site === 'news-wire.example.com' ? ['nofollow'] : [],
    indexable: state === 'live' || state === 'missing' ? true : null,
    referringDomains: count === undefined ? null : { value: count, readAt: '2026-12-12', runId: 'run-1' },
    citations: citations[site] ?? neverCited,
    checkedAt: readAt,
  };
}

function viewOf(pickups: PressPickup[]): PressDistribution {
  const measured = (pickup: PressPickup) => pickup.referringDomains?.value ?? -1;
  const ranked = [...pickups].sort((first, second) => measured(second) - measured(first) || first.site.localeCompare(second.site));
  return { outlets, pickups: ranked };
}

/** `part` is `distribution` or `pickups`, `rest` what follows it. */
export function answerDistribution(pickups: PressPickup[], made: () => string, method: string, part: string, rest: string, body: unknown): Answer {
  if (part === 'distribution' && method === 'GET') return ok(viewOf(pickups));
  if (part !== 'pickups') return refused(404, 'There is no such page here.');
  if (method === 'POST' && rest === 'check') {
    pickups.splice(0, pickups.length, ...pickups.map(read));
    return ok(viewOf(pickups));
  }
  if (method === 'POST' && !rest) {
    const url = String((body as { url?: unknown } | null)?.url ?? '').trim();
    const site = hostOf(url);
    if (!site) return refused(400, 'Give the page as an https address.');
    if (pickups.some((pickup) => pickup.url === url)) return refused(409, 'This page is followed for the release already.');
    const added: PressPickup = {
      id: made(),
      site,
      url,
      state: 'unreadable',
      linkHref: null,
      linkRel: [],
      indexable: null,
      referringDomains: null,
      citations: null,
      checkedAt: readAt,
    };
    pickups.push(read(added));
    return ok(viewOf(pickups));
  }
  if (method === 'DELETE' && rest) {
    const at = pickups.findIndex((pickup) => pickup.id === decodeURIComponent(rest));
    if (at < 0) return refused(404, 'This page is not followed for the release.');
    pickups.splice(at, 1);
    return ok(viewOf(pickups));
  }
  return refused(405, 'Not allowed here.');
}

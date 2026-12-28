// SPDX-License-Identifier: Apache-2.0
// The pages answers cite: whose they are, how often they are cited, and what a reading of one found.
import type { CitedPage, CitedPageCheck, CitedPageOwner } from '@ever-pinler/runtime-api-client/api';
import { displayTime } from '@ever-pinler/runtime-strings';
import { text } from './texts/texts.ts';

export const pageWindows = [30, 90, 365] as const;
export type PageWindow = (typeof pageWindows)[number];
export const usualWindow: PageWindow = 90;
export const windowOf = (value: string) => pageWindows.find((days) => days === Number(value)) ?? usualWindow;

/** Whose pages a list shows; nobody named shows them all. */
export const whoseChoices = ['', 'other', 'competitor', 'project'] as const;
export type Whose = (typeof whoseChoices)[number];
export const whoseOf = (value: string): Whose => whoseChoices.find((one) => one === value) ?? '';
export const whoseLabel = (whose: Whose) => text(`whose.${whose || 'all'}`);
export const ownerOf = (whose: Whose): CitedPageOwner | undefined => whose || undefined;

export function ownerLine(page: Pick<CitedPage, 'owner' | 'competitor'>): string {
  const owner = text(`owner.${page.owner}`);
  if (page.owner === 'competitor' && page.competitor) return text('ownerNamed', { owner, site: page.competitor });
  return owner;
}

/** A page by its title, or its site, or its address when it has neither. */
export const pageName = (page: Pick<CitedPage, 'title' | 'host' | 'url'>) => page.title ?? page.host ?? page.url;

function citedLine({ citations, questionCount }: Pick<CitedPage, 'citations' | 'questionCount'>): string {
  const times = citations === 1 ? text('once') : text('times', { count: citations });
  return text('citedLine', { times, questions: text('questions', { count: questionCount }) });
}

/** The facts under the name of a page. Its site stands there only when the name is not the site already. */
export function pageFacts(page: Omit<CitedPage, 'check' | 'evidence'>): string {
  const site = page.host !== null && pageName(page) !== page.host ? page.host : '';
  const lastCited = text('lastCited', { time: displayTime(page.lastCitedAt) });
  return [site, citedLine(page), page.engines.join(', '), lastCited].filter(Boolean).join(' · ');
}

const isPlainHttp = (address: string) => /^http:\/\//i.test(address);

function productLine(reading: CitedPageCheck): string {
  if (reading.linksProduct) return text('linksYou');
  if (reading.mentionsProduct) return text('namesYou');
  return text('silent');
}

/** What a reading of a page found, written for the person who decides whether to ask for a mention. */
export function readingLines(reading: CitedPageCheck, address: string): string[] {
  if (reading.state === 'gone') return [text('gone')];
  if (reading.state === 'unreadable') return [isPlainHttp(address) ? text('plainHttp') : text('unreadable')];
  const linked = reading.competitorsLinked;
  const onlyNamed = reading.competitorsMentioned.filter((site) => !linked.includes(site));
  const lines = [productLine(reading)];
  if (linked.length > 0) lines.push(text('linksSites', { sites: linked.join(', ') }));
  if (onlyNamed.length > 0) lines.push(text('namesSites', { sites: onlyNamed.join(', ') }));
  return lines;
}

/** A page that names competitors and leaves the product out is the first place to ask for a mention. */
export function missesProduct(reading: CitedPageCheck | null): boolean {
  if (reading?.state !== 'found') return false;
  const isSilent = !reading.linksProduct && !reading.mentionsProduct;
  return isSilent && reading.competitorsLinked.length + reading.competitorsMentioned.length > 0;
}

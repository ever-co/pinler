// SPDX-License-Identifier: Apache-2.0
/** Who can measure a site, and what the two runs of a measurement cost together. */
import type { ConnectionsProvider, ResearchPrice } from '@ever-pinler/runtime-api-client/api';
import { inBrowserLanguage } from '@ever-pinler/runtime-strings';
import { text } from './texts/texts.ts';

/** The two readings of a site: its referring domains, and its visits a month. */
export const measuredCapabilities = ['backlinks', 'domain'] as const;

/** The first supplier that is ready and takes both readings, or nothing. */
export function measuringProvider(providers: readonly ConnectionsProvider[] | undefined): ConnectionsProvider | undefined {
  const readsBoth = ({ capabilities }: ConnectionsProvider) => measuredCapabilities.every((name) => capabilities.includes(name));
  return providers?.find((provider) => provider.kind === 'research' && provider.configured && readsBoth(provider));
}

export type PriceOfBoth = Pick<ResearchPrice, 'meteredRuns' | 'plannedCalls' | 'mostUsd'> & {
  /** What earlier runs cost, when all of them named one currency. */
  past: { currency: string; minimum: number; maximum: number; samples: number } | null;
};

type OneRun = Pick<ResearchPrice, 'meteredRuns' | 'plannedCalls' | 'mostUsd'> & {
  cost: { currency: string; minimum: number; maximum: number; samples: number } | null;
};

const sum = (values: readonly number[]) => values.reduce((total, value) => total + value, 0);
/** The sum, or nothing when one of the values is not known. */
const sumOfKnown = (values: readonly (number | null)[]) => {
  const known = values.filter((value) => value !== null);
  return known.length === values.length ? sum(known) : null;
};

/** Both runs as one price. A figure one of them does not have is left out, so the total never says too little. */
export function priceOfBoth(runs: readonly OneRun[]): PriceOfBoth {
  const costs = runs.map(({ cost }) => cost).filter((cost) => cost !== null);
  const [first] = costs;
  const comparable = costs.length === runs.length && costs.every(({ currency }) => currency === first?.currency);
  const past =
    first && comparable
      ? {
          currency: first.currency,
          minimum: sum(costs.map(({ minimum }) => minimum)),
          maximum: sum(costs.map(({ maximum }) => maximum)),
          samples: Math.min(...costs.map(({ samples }) => samples)),
        }
      : null;
  return {
    meteredRuns: runs.some(({ meteredRuns }) => meteredRuns === 1) ? 1 : 0,
    plannedCalls: sumOfKnown(runs.map(({ plannedCalls }) => plannedCalls)),
    mostUsd: sumOfKnown(runs.map(({ mostUsd }) => mostUsd)),
    past,
  };
}

const money = (amount: number, currency: string) =>
  inBrowserLanguage.number(amount, { style: 'currency', currency, minimumFractionDigits: 2, maximumFractionDigits: 4 });

/** What the person reads before both runs start: the most they cost, or why nobody can say, then what they cost before. */
export function priceSentences(price: PriceOfBoth): string[] {
  const { mostUsd, plannedCalls, past } = price;
  const said = [mostUsd === null ? text('measureNoPrice') : text('measureMost', { usd: money(mostUsd, 'USD') })];
  if (mostUsd === null && plannedCalls !== null) said.push(text('measureCalls', { count: plannedCalls }));
  if (past) {
    const { currency, samples } = past;
    said.push(text('measurePast', { minimum: money(past.minimum, currency), maximum: money(past.maximum, currency), count: samples }));
  }
  return said;
}

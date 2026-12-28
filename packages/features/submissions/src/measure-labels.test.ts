// SPDX-License-Identifier: Apache-2.0
import type { ConnectionsProvider } from '@ever-pinler/runtime-api-client/api';
import { beforeAll, expect, test } from 'vitest';
import { measuringProvider, priceOfBoth, priceSentences } from './measure-labels.ts';
import { submissionsTexts } from './texts/texts.ts';

beforeAll(() => submissionsTexts.load());

const cost = (minimum: number, maximum: number, samples: number, currency = 'USD') => ({ currency, minimum, maximum, samples });
const run = (past: ReturnType<typeof cost> | null, plannedCalls: number | null = null, mostUsd: number | null = null) => ({
  meteredRuns: 1 as const,
  plannedCalls,
  mostUsd,
  cost: past,
});

test('only a supplier that is ready and takes both readings can measure a site', () => {
  const supplier = (id: string, capabilities: string[], configured = true): ConnectionsProvider => {
    const nothing = { enabled: true, credentialFields: [], operations: {}, summary: '' };
    return { ...nothing, id, name: id, kind: 'research', configured, capabilities };
  };
  const all = [supplier('one', ['backlinks']), supplier('two', ['backlinks', 'domain'], false), supplier('three', ['domain', 'rank', 'backlinks'])];
  expect(measuringProvider(all)?.id).toBe('three');
  expect(measuringProvider(all.slice(0, 2))).toBeUndefined();
  expect(measuringProvider(undefined)).toBeUndefined();
});

test('the two measuring runs read as one total, with a cost only when both report one in the same currency', () => {
  const both = priceOfBoth([run(cost(0.02, 0.05, 4)), run(cost(0.01, 0.03, 2))]);
  expect(both.past?.minimum).toBeCloseTo(0.03);
  expect(both.past?.maximum).toBeCloseTo(0.08);
  expect(both).toMatchObject({ plannedCalls: null, mostUsd: null, past: { currency: 'USD', samples: 2 } });
  expect(priceOfBoth([run(cost(0.02, 0.05, 4)), run(null)]).past).toBeNull();
  expect(priceOfBoth([run(cost(0.02, 0.05, 4)), run(cost(1, 2, 3, 'EUR'))]).past).toBeNull();
  expect(priceOfBoth([run(null, 2), run(null, 3)]).plannedCalls).toBe(5);
  expect(priceOfBoth([run(null, 2), run(null)]).plannedCalls).toBeNull();
  expect(priceOfBoth([run(null, 1, 0.02), run(null, 1, 0.01)]).mostUsd).toBeCloseTo(0.03);
  expect(priceOfBoth([run(null, 1, 0.02), run(null, 1)]).mostUsd).toBeNull();
});

test('the price says the most both runs cost, or that nobody knows and how many calls they make', () => {
  expect(priceSentences(priceOfBoth([run(null, 1, 0.02), run(null, 1, 0.01)]))).toEqual(['Both cost at most $0.03.']);
  expect(priceSentences(priceOfBoth([run(cost(0.02, 0.05, 4), 1), run(cost(0.01, 0.03, 2), 1)]))).toEqual([
    'Nobody checked what this supplier charges for a run.',
    'Both use at most 2 calls.',
    'Earlier runs like these cost between $0.03 and $0.08 for both, over 2 runs.',
  ]);
});

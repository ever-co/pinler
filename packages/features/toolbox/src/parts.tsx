// SPDX-License-Identifier: Apache-2.0
import type { ToolboxPrice } from '@ever-pinler/runtime-api-client/api';
import { displayTime, inBrowserLanguage } from '@ever-pinler/runtime-strings';
import type texts from './texts/en.ts';
import { text } from './texts/texts.ts';

type Key = keyof typeof texts;
type Named = 'state' | 'key' | 'effect' | 'per' | 'gives';

/** The words for a value the server names, such as `found`, or the value itself for one this page does not know. */
export function nameOf(kind: Named, value: string): string {
  try {
    return text(`${kind}.${value}` as Key & `${Named}.${string}`);
  } catch {
    return value;
  }
}

/** The colour of a state of a run, from the kit. */
export const stateColours: Record<string, string> = { found: 'completed', done: 'completed', nothing: 'queued', working: 'running', failed: 'failed' };

/** US dollars with as many places as a price of a cent or less needs. */
export function usdOf(value: number): string {
  const places = value !== 0 && Math.abs(value) < 0.1 ? 4 : 2;
  return inBrowserLanguage.number(value, { style: 'currency', currency: 'USD', minimumFractionDigits: 2, maximumFractionDigits: places });
}

export function countOf(value: number) {
  return inBrowserLanguage.number(value);
}

export function timeOf(value: string | null | undefined) {
  return displayTime(value ?? null);
}

/** One price as a person reads it: `$0.01 a call`, `2 credits a row`, `Free`, or what is not known. */
export function priceOf(price: ToolboxPrice): string {
  if (price.per === 'free') return text('free');
  const per = nameOf('per', price.per);
  if (price.usd !== null && price.usd !== undefined) return text('pricePer', { amount: usdOf(price.usd), per });
  if (price.amount !== null && price.amount !== undefined) {
    const amount = `${countOf(price.amount)} ${price.unit ?? ''}`.trim();
    return text('pricePer', { amount, per });
  }
  if (price.plan) return text('onPlan', { plan: price.plan });
  return text('priceUnknown');
}

/** Every price of a tool on one line. */
export function pricesOf(prices: readonly ToolboxPrice[]): string {
  if (prices.length === 0) return text('priceUnknown');
  return prices.map(priceOf).join(' + ');
}


// SPDX-License-Identifier: Apache-2.0
/** The price of a plan the catalog names, in the words of the page. */
import type { DestinationTerms } from '@ever-pinler/runtime-api-client/api';
import { inBrowserLanguage } from '@ever-pinler/runtime-strings';
import { text } from './texts/texts.ts';

export type Plan = DestinationTerms['plans'][number];

/** A price with the period it pays for, such as `$19 once` or `From €49 a month`. What a single payment buys is for the
 * caller to say. The catalog names four periods; any other leaves the price alone. */
export function priceWords({ price, currency, period, from }: Omit<Plan, 'name' | 'linkKind'>, once: (amount: string) => string) {
  if (price === null) return null;
  const options: Intl.NumberFormatOptions = currency ? { style: 'currency', currency } : {};
  // A whole price shows no cents.
  const cents = Number.isInteger(price) ? 0 : 2;
  const amount = inBrowserLanguage.number(price, { ...options, minimumFractionDigits: cents, maximumFractionDigits: 2 });
  const priced = period === 'once' ? once(amount) : perPeriod(period, amount);
  return from ? text('priceFrom', { price: priced }) : priced;
}

function perPeriod(period: string | null, amount: string) {
  if (period === 'month') return text('pricePer.month', { amount });
  if (period === 'quarter') return text('pricePer.quarter', { amount });
  if (period === 'year') return text('pricePer.year', { amount });
  return amount;
}

/** The numbers a name holds: 1299 for `1,299`, 9.5 for `9,50`. */
const numbersIn = (name: string) =>
  (name.match(/\d+(?:[.,]\d+)*/g) ?? []).map((found) => Number(found.replace(/,(?=\d{3}(?!\d))/g, '').replace(',', '.')));

/** The price of a plan, unless it is free or its name says the price already. */
function unsaidPrice(plan: Plan) {
  if (!plan.price || numbersIn(plan.name).includes(plan.price)) return null;
  return priceWords(plan, (amount) => text('pricePer.payment', { amount }));
}

/** A plan in one line: its name, its price, and what its link is worth where that differs from plan to plan. */
export function planLine(plan: Plan) {
  const facts = [unsaidPrice(plan), plan.linkKind && text(`termsPlanLink.${plan.linkKind}`)].filter(Boolean);
  return [plan.name, ...facts].join(', ');
}

/** Whether a plan of this name costs money. */
export const isPaid = (plans: readonly Plan[], name: string | null | undefined) => plans.some((plan) => plan.name === name && (plan.price ?? 0) > 0);

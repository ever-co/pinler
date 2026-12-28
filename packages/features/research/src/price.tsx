// SPDX-License-Identifier: Apache-2.0
/** The price of one run, which a person sees before anything that costs money can start. */
import { priceResearch, type ResearchPrice } from '@ever-pinler/runtime-api-client/api';
import { query } from '@ever-pinler/runtime-data';
import { inBrowserLanguage } from '@ever-pinler/runtime-strings';
import { Show } from 'solid-js';
import styles from './research.module.css';
import { text } from './texts/texts.ts';

/** What a run would do: a supplier, one of its operations, and what the operation asks. */
export interface Check {
  providerId: string;
  capability: string;
  input: Record<string, unknown>;
}

/** Reads the price of one run of a check, once there is a check. */
export function readPrice(project: () => string, check: () => Check | undefined) {
  const price = query(() => {
    const body = check();
    return {
      key: ['research', 'price', project(), body],
      read: (signal) => priceResearch({ path: { id: project() }, body: body ?? { providerId: '', capability: '', input: {} }, signal }),
      when: body !== undefined,
    };
  });
  return {
    found: price.data,
    error: price.error,
    /** The price is there, or it is certain that it cannot be read. */
    isRead: () => price.data() !== undefined || Boolean(price.error()),
  };
}

const usdWords = { style: 'currency', currency: 'USD', maximumFractionDigits: 4 } as const;

/** What the run reserves, then the most it can cost, then what comparable runs cost before. */
function PriceFigures(props: { price: ResearchPrice }) {
  const reserved = () => {
    const { plannedCalls, most, meteredRuns } = props.price;
    if (plannedCalls !== null) return text('plannedCalls', { count: plannedCalls });
    if (most.length === 0) return text('meteredRuns', { count: meteredRuns });
    return text('most', { amounts: most.map(({ amount, unit }) => `${inBrowserLanguage.number(amount)} ${unit}`).join(', ') });
  };
  const past = () => {
    const { cost } = props.price;
    if (!cost) return text('noPastCost');
    const { currency, samples } = cost;
    const [minimum, maximum] = [cost.minimum, cost.maximum].map((amount) => inBrowserLanguage.number(amount, { maximumFractionDigits: 4 }));
    return text('pastCost', { minimum: minimum ?? '', maximum: maximum ?? '', currency, samples });
  };
  return (
    <>
      <Show when={props.price.mostUsd !== null}>
        <p class={styles.amount}>{text('mostUsd', { usd: inBrowserLanguage.number(props.price.mostUsd ?? 0, usdWords) })}</p>
      </Show>
      <p>{reserved()}</p>
      <p class={styles.muted}>{past()}</p>
    </>
  );
}

/** The price of one run, or a line that says why there is none. */
export function PriceNote(props: { price: ResearchPrice | undefined; isRead: boolean }) {
  return (
    <Show when={props.price} fallback={<p class={styles.muted}>{text(props.isRead ? 'priceUnknown' : 'pricing')}</p>}>
      {(found) => <PriceFigures price={found()} />}
    </Show>
  );
}

// SPDX-License-Identifier: Apache-2.0
import type { LeavingView } from '@ever-pinler/runtime-api-client/api';
import type { JSX } from '@solidjs/web';
import { text } from './texts/texts.ts';

const monthly = new Intl.NumberFormat('en', { style: 'currency', currency: 'USD', minimumFractionDigits: 2, maximumFractionDigits: 2 });
const small = new Intl.NumberFormat('en', { style: 'currency', currency: 'USD', minimumFractionDigits: 3, maximumFractionDigits: 4 });

/** A sum of a month, from millionths of a US dollar, in cents: `$148.50`. */
export function money(micros: number) {
  return monthly.format(micros / 1_000_000);
}

/** The price of answers and of a run, from millionths of a US dollar, to a tenth of a cent at least: `$0.010`, `$0.042`. */
export function price(micros: number) {
  return small.format(micros / 1_000_000);
}

const day = new Intl.DateTimeFormat('en', { dateStyle: 'medium', timeZone: 'UTC' });
const count = new Intl.NumberFormat('en');

/** `2025-10-31` as `Oct 31, 2025`. */
export function dayOf(date: string) {
  return day.format(new Date(`${date}T00:00:00Z`));
}

/** How many answers leave, up to which day: `1,840 answers up to Oct 31, 2025`. */
export function answersLeaving(leaving: LeavingView) {
  const answers = text('heldAnswers', { count: leaving.answers, number: count.format(leaving.answers) });
  return text('answersUpTo', { answers, through: dayOf(leaving.through) });
}

/** A table that may be wider than a phone: it scrolls sideways inside its panel, also with the arrow keys. */
export function WideTable(props: { label: string; children: JSX.Element }) {
  return (
    <div class="table-scroll" tabindex="0" role="region" aria-label={props.label}>
      {props.children}
    </div>
  );
}

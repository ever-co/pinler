// SPDX-License-Identifier: Apache-2.0
import '@ever-pinler/kit-ui/research.css';
import { NativeSelect } from '@ever-pinler/kit-ui';
import { createSignal } from 'solid-js';
import { text } from './texts/texts.ts';

export type Period = 7 | 30 | 90;

const periods: readonly Period[] = [7, 30, 90];

/** The period of the page, as the old dashboard chose it. 30 days until a person picks another. */
export function createPeriod() {
  const [period, setPeriod] = createSignal<Period>(30);
  function pick(value: string) {
    const picked = periods.find((one) => String(one) === value);
    if (picked) setPeriod(picked);
  }
  function Picker() {
    const choices = periods.map((days) => ({ value: String(days), label: text(`last${days}`) }));
    return (
      <div class="period-picker">
        <label>
          {text('reportingPeriod')}
          <NativeSelect value={String(period())} choices={choices} onPick={pick} />
        </label>
      </div>
    );
  }
  return { period, Picker };
}

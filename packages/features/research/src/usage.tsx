// SPDX-License-Identifier: Apache-2.0
import { useFrame } from '@ever-pinler/contract-feature/view';
import { ErrorMessage, LoadingRows } from '@ever-pinler/kit-ui';
import { tenantUsage } from '@ever-pinler/runtime-api-client/api';
import { query } from '@ever-pinler/runtime-data';
import { inBrowserLanguage } from '@ever-pinler/runtime-strings';
import { Show } from 'solid-js';
import { Figure } from './figure.tsx';
import styles from './figures.module.css';
import { usageKey } from './keys.ts';
import { text } from './texts/texts.ts';

/** What the metered runs of the workspace reserved this month, and what the limit of the operator leaves. */
function Month() {
  const usage = query(() => ({ key: usageKey, read: (signal) => tenantUsage({ signal }) }));
  const units = (value: number) => inBrowserLanguage.number(value);
  const limit = (value: number | null) => (value === null ? text('uncapped') : units(value));
  return (
    <section class="panel" aria-labelledby="monthly-usage-title">
      <div class="panel-title">
        <h2 id="monthly-usage-title">{text('monthlyAllowance')}</h2>
      </div>
      <ErrorMessage error={usage.error()} />
      <Show when={usage.loading()}>
        <LoadingRows label={text('loadingUsage')} rows={2} />
      </Show>
      <Show when={usage.data()}>
        {(month) => (
          <dl class={styles.band}>
            <Figure label={text('meteredInMonth', { month: month().month })} value={units(month().meteredRuns)} />
            <Figure label={text('reservedUnits')} value={units(month().reservedUnits)} />
            <Figure label={text('unitLimit')} value={limit(month().limit)} />
            <Show when={month().remaining !== null}>
              <Figure label={text('remainingUnits')} value={units(month().remaining ?? 0)} />
            </Show>
          </dl>
        )}
      </Show>
    </section>
  );
}

/** The month of the workspace, where the server counts it. */
export default function MonthlyUsage() {
  const frame = useFrame();
  return (
    <Show when={frame.boot().modules.includes('usage')}>
      <Month />
    </Show>
  );
}

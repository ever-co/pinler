// SPDX-License-Identifier: Apache-2.0
import { LineChart } from '@ever-pinler/kit-charts';
import { ErrorMessage } from '@ever-pinler/kit-ui';
import { getCampaignAuthority } from '@ever-pinler/runtime-api-client/api';
import { query } from '@ever-pinler/runtime-data';
import { For, Show } from 'solid-js';
import { authorityNotes, authorityTrend } from './labels.ts';
import { keyOf } from './parts.tsx';
import styles from './submissions.module.css';
import { text } from './texts/texts.ts';

/** How many measured moments the chart needs: one reading is a sentence, not a trend. */
const neededForChart = 2;

/**
 * The referring domains of the product site since the campaign started: a line through the start, the end of each
 * week since and now, then the reading at the start and now in words. With one reading there is no line to draw.
 */
export function CampaignAuthority(props: { project: string }) {
  const view = query(() => ({
    key: keyOf(props.project, 'authority'),
    read: (signal) => getCampaignAuthority({ path: { id: props.project }, signal }),
  }));
  const measured = () => (view.data()?.points ?? []).filter((point) => point.referringDomains).length;
  return (
    <>
      <ErrorMessage error={view.error()} />
      <Show when={view.data()?.site ? view.data() : null}>
        {(found) => (
          <div class={styles.authority}>
            <Show when={measured() >= neededForChart} fallback={<h3>{text('authorityTitle')}</h3>}>
              <LineChart
                level={3}
                title={text('authorityTitle')}
                note={text('authorityChartNote')}
                step="week"
                close
                days={authorityTrend(found()).days}
                series={[{ id: 'referring-domains', label: text('authorityTitle'), values: authorityTrend(found()).values }]}
              />
            </Show>
            <For each={authorityNotes(found())}>{(note) => <p class={styles.muted}>{note}</p>}</For>
          </div>
        )}
      </Show>
    </>
  );
}

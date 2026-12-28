// SPDX-License-Identifier: Apache-2.0
import type { SectionProps } from '@ever-pinler/contract-feature';
import { Link } from '@ever-pinler/kit-ui';
import { listResearchAlerts } from '@ever-pinler/runtime-api-client/api';
import { query } from '@ever-pinler/runtime-data';
import { displayTime } from '@ever-pinler/runtime-strings';
import { createUniqueId, For, Show } from 'solid-js';
import styles from './alerts.module.css';
import { headlineOf, sourceOf } from './labels.ts';
import { text } from './texts/texts.ts';

/** How many of the newest alerts the overview shows. */
const shownCount = 5;

/** What happened lately in the project, on its overview: the newest alerts of its inbox, and the way to all of them. */
export default function RecentCard(props: SectionProps) {
  const titleId = createUniqueId();
  const recent = query(() => ({
    key: ['alerts', props.project.id, 'recent'],
    read: (signal) => listResearchAlerts({ path: { id: props.project.id }, query: { limit: shownCount, offset: 0 }, signal }),
  }));
  return (
    <Show when={(recent.data()?.length ?? 0) > 0}>
      <section class="panel" aria-labelledby={titleId}>
        <div class={styles.cardHead}>
          <h2 id={titleId}>{text('inbox')}</h2>
          <Link class="text-link" href={`${props.base}/alerts`}>
            {text('allAlerts')}
          </Link>
        </div>
        <ul class={styles.recent}>
          <For each={recent.data()}>
            {(alert) => (
              <li class={styles.recentEntry}>
                <span class={styles.recentHeadline}>{headlineOf(alert)}</span>
                <span class={styles.recentSource}>{sourceOf(alert)}</span>
                <time class={styles.recentTime} datetime={alert.observedAt}>
                  {displayTime(alert.observedAt)}
                </time>
              </li>
            )}
          </For>
        </ul>
      </section>
    </Show>
  );
}

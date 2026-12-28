// SPDX-License-Identifier: Apache-2.0
import type { SectionProps } from '@ever-pinler/contract-feature';
import { StatTile } from '@ever-pinler/kit-charts';
import { Link } from '@ever-pinler/kit-ui';
import { createUniqueId, Show } from 'solid-js';
import styles from './audits.module.css';
import { dateOf, readHealth } from './parts.tsx';
import { text } from './texts/texts.ts';

/** The health of the site on the overview of its project: the figures of the last crawl, and the way to the audit. */
export default function AuditCard(props: SectionProps) {
  const titleId = createUniqueId();
  const health = readHealth(() => props.project.id);
  const before = () => health.data()?.trend.at(-2);
  const against = text('crawlBefore');
  return (
    <Show when={health.data()?.last}>
      {(last) => (
        <section class="panel" aria-labelledby={titleId}>
          <div class={styles.cardHead}>
            <div>
              <h2 class={styles.heading} id={titleId}>
                {text('cardTitle')}
              </h2>
              <Show when={last().endedAt}>{(ended) => <p class={styles.muted}>{text('cardNote', { when: dateOf(ended()) })}</p>}</Show>
            </div>
            <Link class="text-link" href={`${props.base}/audit-history`}>
              {text('openAudit')}
            </Link>
          </div>
          <div class="tiles">
            <StatTile label={text('health')} value={last().health ?? null} before={before()?.health ?? null} against={against} change="plain" />
            <StatTile label={text('errors')} value={last().errors} before={before()?.errors} against={against} change="plain" better="down" />
            <StatTile label={text('warnings')} value={last().warnings} before={before()?.warnings} against={against} change="plain" better="down" />
          </div>
        </section>
      )}
    </Show>
  );
}

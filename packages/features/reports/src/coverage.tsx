// SPDX-License-Identifier: Apache-2.0
// Where the sources of answers lead: every answer to a question falls into one of eight kinds, and these count them.
import { BarList } from '@ever-pinler/kit-charts';
import type { AgencyCoverage, Coverage } from '@ever-pinler/runtime-api-client/api';
import { For } from 'solid-js';
import { buckets } from './agency.ts';
import styles from './coverage.module.css';
import { text } from './texts/texts.ts';

/** The eight counts, the largest first, each with a bar to compare them by eye. */
export function CoverageBars(props: { coverage: Coverage; title: string; note: string; level: 2 | 3 }) {
  const items = () => buckets.map((id) => ({ id, label: text(`bucket.${id}`), value: props.coverage[id] }));
  return <BarList level={props.level} title={props.title} note={props.note} nameLabel={text('bucketName')} items={items()} limit={buckets.length} />;
}

/** The eight kinds in the order the bars have, the largest count first. */
const bySize = (coverage: Coverage) => [...buckets].sort((one, other) => coverage[other] - coverage[one]);

/** The sources of an agency report, each under the name its project chose. A source opens to its own eight counts. */
export function SourceList(props: { sources: AgencyCoverage['sources'] }) {
  return (
    <div class={styles.sources}>
      <For each={props.sources}>
        {(source) => (
          <details class={styles.source}>
            <summary>{source.label}</summary>
            <dl class={styles.numbers}>
              <For each={bySize(source.coverage)}>
                {(bucket) => (
                  <div>
                    <dt>{text(`bucket.${bucket}`)}</dt>
                    <dd>{source.coverage[bucket]}</dd>
                  </div>
                )}
              </For>
            </dl>
          </details>
        )}
      </For>
    </div>
  );
}

// SPDX-License-Identifier: Apache-2.0
import type { Recommendation } from '@ever-pinler/runtime-api-client/api';
import { For, Show } from 'solid-js';
import { evidenceOf, findingId } from './findings.ts';
import styles from './research.module.css';
import { text } from './texts/texts.ts';

function Marks(props: { numbers: readonly number[]; of: string; onFollow: () => void }) {
  return (
    <p class={styles.marks}>
      <span>{text('evidenceList')}</span>
      <For each={props.numbers}>
        {(number) => (
          <a href={`#${findingId(number, props.of)}`} aria-label={text('evidence', { number })} onClick={() => props.onFollow()}>
            {number}
          </a>
        )}
      </For>
    </p>
  );
}

/** What to do about the findings. The numbered marks of a recommendation lead to the findings it stands on. */
export function Advice(props: {
  recommendations: readonly Recommendation[];
  findings: number;
  /** What the ids of the findings start with. */
  of: string;
  class: string;
  onFollow: () => void;
}) {
  return (
    <section class={`${props.class} ${styles.advice}`} aria-labelledby={`${props.of}advice`}>
      <div class={styles.panelTitle}>
        <h2 id={`${props.of}advice`}>{text('recommendations')}</h2>
        <span class="counter">{props.recommendations.length}</span>
      </div>
      <Show when={props.recommendations.length > 0} fallback={<p class={styles.muted}>{text('noRecommendations')}</p>}>
        <ol class={styles.adviceList}>
          <For each={props.recommendations}>
            {(advice) => (
              <li>
                <h3>{advice.title}</h3>
                <p>{advice.reason}</p>
                <Show when={advice.priority}>
                  {(priority) => (
                    <p class={styles.priority} data-high={priority() === 'high' ? '' : undefined}>
                      {text(`priority.${priority()}`)}
                    </p>
                  )}
                </Show>
                <Show when={evidenceOf(advice.evidence, props.findings).length > 0}>
                  <Marks numbers={evidenceOf(advice.evidence, props.findings)} of={props.of} onFollow={props.onFollow} />
                </Show>
              </li>
            )}
          </For>
        </ol>
      </Show>
    </section>
  );
}

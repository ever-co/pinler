// SPDX-License-Identifier: Apache-2.0
import { ErrorMessage } from '@ever-pinler/kit-ui';
import { getSubmissionReadiness, type ReadinessCheck } from '@ever-pinler/runtime-api-client/api';
import { query } from '@ever-pinler/runtime-data';
import { For, Show } from 'solid-js';
import { readinessCount, readinessShown, readinessStateWord } from './labels.ts';
import { keyOf, OutLink } from './parts.tsx';
import styles from './submissions.module.css';
import { text } from './texts/texts.ts';

/** The site is read again only when asked, or after this long. */
const freshFor = 10 * 60 * 1000;

function stateClass(check: ReadinessCheck) {
  if (check.state === 'met') return styles.met;
  if (check.state === 'missing' && check.needed) return styles.over;
  return styles.muted;
}

function ReadinessRow(props: { check: ReadinessCheck }) {
  return (
    <li class={styles.readinessRow}>
      <div class={styles.formTextHead}>
        <span class={styles.formTextName}>{text(`readiness.${props.check.key}`)}</span>
        <span class={stateClass(props.check)}>{readinessStateWord(props.check)}</span>
        <Show when={props.check.state === 'met' && props.check.url}>
          {(url) => (
            <span class={styles.readinessFound}>
              <OutLink href={url()}>{readinessShown(url())}</OutLink>
            </span>
          )}
        </Show>
      </div>
      <Advice check={props.check} />
    </li>
  );
}

function Advice(props: { check: ReadinessCheck }) {
  const advice = () => {
    if (props.check.state === 'unknown') return text('readinessUnknown');
    return text(`readinessAdvice.${props.check.key}`);
  };
  return (
    <Show when={props.check.state !== 'met'}>
      <p class={styles.muted}>{advice()}</p>
    </Show>
  );
}

/**
 * Whether the product's own site is ready for directories. Its home page is read once; the pages it links to count
 * without being opened.
 */
export function Readiness(props: { project: string }) {
  const report = query(() => ({
    key: keyOf(props.project, 'readiness'),
    read: (signal) => getSubmissionReadiness({ path: { id: props.project }, signal }),
    freshFor,
  }));
  return (
    <section class="panel" aria-label={text('readinessTitle')}>
      <div class="panel-title">
        <h2>{text('readinessTitle')}</h2>
        <Show when={report.data()}>{(found) => <span class="counter">{readinessCount(found().checks)}</span>}</Show>
      </div>
      <p class={styles.muted}>{text('readinessNote')}</p>
      <ErrorMessage error={report.error()} />
      <Show when={report.loading()}>
        <p role="status">{text('readingSite')}</p>
      </Show>
      <Show when={report.data()}>
        {(found) => (
          <>
            <ul class={styles.readiness}>
              <For each={found().checks}>{(check) => <ReadinessRow check={check} />}</For>
            </ul>
            <button type="button" class="text-button" disabled={report.reading()} onClick={() => report.readAgain()}>
              {text('readSiteAgain')}
            </button>
          </>
        )}
      </Show>
    </section>
  );
}

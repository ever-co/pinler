// SPDX-License-Identifier: Apache-2.0
import { ErrorMessage } from '@ever-pinler/kit-ui';
import { getPromptVolume, type KeywordRunView, type PhraseView, type VolumeView } from '@ever-pinler/runtime-api-client/api';
import { query } from '@ever-pinler/runtime-data';
import { For, Show } from 'solid-js';
import { text } from './texts/texts.ts';
import styles from './visibility.module.css';

const numbers = new Intl.NumberFormat('en');
const day = new Intl.DateTimeFormat('en', { dateStyle: 'medium', timeZone: 'UTC' });

function matchedBy(one: PhraseView) {
  if (one.matchedBy === 'engine_search') return text('matchedBy.engine_search');
  return text('matchedBy.prompt_words');
}

function researchLine(run: KeywordRunView) {
  const done = run.completedAt ? day.format(new Date(run.completedAt)) : '';
  return text('volumeResearch', { provider: run.provider, day: done });
}

function Phrases(props: { phrases: readonly PhraseView[] }) {
  return (
    <ul class={styles.variants}>
      <For each={props.phrases}>
        {(one) => (
          <li>
            <span>{one.phrase}</span>
            <span class={styles.variantMeta}>
              {text('phraseSearches', { number: numbers.format(one.monthlySearches) })} · {matchedBy(one)}
            </span>
          </li>
        )}
      </For>
    </ul>
  );
}

function Read(props: { volume: VolumeView }) {
  const range = () => props.volume.range;
  const research = () => props.volume.research;
  return (
    <>
      <Show when={range()} fallback={<p class={styles.volumeValue}>{props.volume.sentence ?? text('noVolume')}</p>}>
        {(found) => <p class={styles.volumeValue}>{text('volumeRange', { low: numbers.format(found().low), high: numbers.format(found().high) })}</p>}
      </Show>
      <details class={styles.volumeHow}>
        <summary>{text('volumeHow')}</summary>
        <p class={styles.hint}>{props.volume.method}</p>
        <Show when={props.volume.phrases.length > 0}>
          <Phrases phrases={props.volume.phrases} />
        </Show>
        <Show when={research()}>{(run) => <p class={styles.variantMeta}>{researchLine(run())}</p>}</Show>
      </details>
    </>
  );
}

/** The rough monthly volume of a saved prompt: a range with its method and phrases, or why there is none. */
export function VolumeSection(props: { projectId: string; promptId: string }) {
  const volume = query(() => ({
    key: ['visibility', 'volume', props.projectId, props.promptId],
    read: (signal) => getPromptVolume({ path: { id: props.projectId, promptId: props.promptId }, signal }),
  }));
  return (
    <section class={styles.volume} aria-label={text('volume')}>
      <h3 class={styles.volumeTitle}>{text('volume')}</h3>
      <ErrorMessage error={volume.error()} />
      <Show when={volume.data()} fallback={<p class={styles.muted}>{text('volumeLoading')}</p>}>
        {(found) => <Read volume={found()} />}
      </Show>
    </section>
  );
}

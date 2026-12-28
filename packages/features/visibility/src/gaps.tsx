// SPDX-License-Identifier: Apache-2.0
import { ErrorMessage, LoadingRows } from '@ever-pinler/kit-ui';
import { type GapView, listVisibilityGaps } from '@ever-pinler/runtime-api-client/api';
import { query } from '@ever-pinler/runtime-data';
import { createSignal, For, Show } from 'solid-js';
import type { createFilters } from './filters.tsx';
import { text } from './texts/texts.ts';
import styles from './visibility.module.css';

const numbers = new Intl.NumberFormat('en');
const list = new Intl.ListFormat('en', { type: 'conjunction' });

type Asked = ReturnType<ReturnType<typeof createFilters>['asked']>;

/** A prompt, who its answers cite in place of the brand, and where. */
function Row(props: { gap: GapView }) {
  const cited = () => props.gap.companies.map((company) => text('gapCompany', { name: company.name, count: company.citations, number: numbers.format(company.citations) }));
  return (
    <li>
      <div class={styles.answerHead}>
        <span class={styles.answerPrompt}>{props.gap.prompt}</span>
        <span class={styles.muted}>{list.format(cited())}</span>
      </div>
      <p class={styles.muted}>{props.gap.domains.join(' · ')}</p>
    </li>
  );
}

/** A page of the list. The last one offers the next. */
function Page(props: { project: string; asked: Asked; cursor: string; last: boolean; onMore: (cursor: string) => void }) {
  const found = query(() => ({
    key: ['visibility', 'gaps', props.project, props.asked, props.cursor],
    read: (signal) => listVisibilityGaps({ path: { id: props.project }, query: { ...props.asked, cursor: props.cursor || undefined }, signal }),
  }));
  return (
    <>
      <ErrorMessage error={found.error()} />
      <Show when={found.data()} fallback={<Show when={!found.error()}><LoadingRows label={text('gapsLoading')} rows={3} /></Show>}>
        {(page) => (
          <>
            <Show when={page().gaps.length > 0} fallback={<Show when={!props.cursor}><p class={styles.muted}>{text(page().competitorsHaveDomains ? 'gapsNone' : 'gapsNoDomains')}</p></Show>}>
              <ol class={styles.answers}>
                <For each={page().gaps}>{(gap) => <Row gap={gap} />}</For>
              </ol>
            </Show>
            <Show when={props.last && page().next}>
              {(next) => (
                <button type="button" class={['quiet', styles.more]} onClick={() => props.onMore(next())}>
                  {text('moreGaps')}
                </button>
              )}
            </Show>
          </>
        )}
      </Show>
    </>
  );
}

/** The pages read so far for one filter. */
function Pages(props: { project: string; asked: Asked }) {
  const [cursors, setCursors] = createSignal<readonly string[]>(['']);
  return (
    <For each={cursors()}>
      {(cursor, place) => <Page {...props} cursor={cursor} last={place() === cursors().length - 1} onMore={(next) => setCursors((read) => [...read, next])} />}
    </For>
  );
}

/** The prompts whose answers cite competitors in at least two answers and the brand in none. */
export function Gaps(props: { project: string; asked: Asked }) {
  return (
    <section class="panel" aria-labelledby="visibility-gaps">
      <h2 id="visibility-gaps" class={styles.heading}>
        {text('gapsTitle')}
      </h2>
      <p class={styles.hint}>{text('gapsNote')}</p>
      <Show when={JSON.stringify(props.asked)} keyed>
        {(_: string) => <Pages project={props.project} asked={props.asked} />}
      </Show>
    </section>
  );
}

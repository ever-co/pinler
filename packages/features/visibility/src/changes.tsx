// SPDX-License-Identifier: Apache-2.0
import { ErrorMessage, LoadingRows } from '@ever-pinler/kit-ui';
import { listVisibilitySourceChanges, type MovedSourcesView } from '@ever-pinler/runtime-api-client/api';
import { query } from '@ever-pinler/runtime-data';
import { safeUrl } from '@ever-pinler/runtime-strings';
import type { JSX } from '@solidjs/web';
import { For, Show } from 'solid-js';
import type { createFilters } from './filters.tsx';
import { readingOf } from './readings.ts';
import { text } from './texts/texts.ts';
import styles from './visibility.module.css';

const numbers = new Intl.NumberFormat('en');

type Asked = ReturnType<ReturnType<typeof createFilters>['asked']>;

const citedIn = (row: { citations: number; prompts: number }) =>
  text('citedIn', { count: row.citations, number: numbers.format(row.citations), prompts: text('fromPrompts', { count: row.prompts, number: numbers.format(row.prompts) }) });

/** The domains or the pages of one side, the most cited first. */
function Sources(props: { title: string; shown: number; all: number; children: JSX.Element }) {
  return (
    <Show when={props.shown > 0}>
      <h3 class={styles.subheading}>{props.title}</h3>
      <Show when={props.all > props.shown}>
        <p class={styles.hint}>{text('mostCitedShown', { shown: numbers.format(props.shown), all: numbers.format(props.all) })}</p>
      </Show>
      <ol class={styles.citedPages}>{props.children}</ol>
    </Show>
  );
}

/** What only one of the two periods cites. */
function Side(props: { id: string; title: string; none: string; side: MovedSourcesView }) {
  return (
    <section class="panel" aria-labelledby={props.id}>
      <h2 id={props.id} class={styles.heading}>{props.title}</h2>
      <Show when={props.side.domains.length + props.side.pages.length > 0} fallback={<p class={styles.muted}>{props.none}</p>}>
        <Sources title={text('movedDomains')} shown={props.side.domains.length} all={props.side.allDomains}>
          <For each={props.side.domains}>
            {(row) => (
              <li>
                <span>{row.company ? text('domainOf', { domain: row.domain, company: row.company }) : row.domain}</span>
                <span class={styles.muted}>{citedIn(row)}</span>
              </li>
            )}
          </For>
        </Sources>
        <Sources title={text('movedPages')} shown={props.side.pages.length} all={props.side.allPages}>
          <For each={props.side.pages}>
            {(page) => (
              <li>
                <Show when={safeUrl(page.url)} fallback={page.title ?? page.url}>
                  {(url) => (
                    <a class="text-link" href={url()} target="_blank" rel="noopener noreferrer">
                      {page.title ?? page.url}
                    </a>
                  )}
                </Show>
                <span class={styles.muted}>{citedIn(page)}</span>
                <Show when={page.reading}>{(reading) => <span class={styles.muted}>{readingOf(reading())}</span>}</Show>
              </li>
            )}
          </For>
        </Sources>
      </Show>
    </section>
  );
}

/** The sources that are new against the period before, beside those that are gone. */
export function Changes(props: { project: string; asked: Asked }) {
  const found = query(() => ({
    key: ['visibility', 'source-changes', props.project, props.asked],
    read: (signal) => listVisibilitySourceChanges({ path: { id: props.project }, query: props.asked, signal }),
    keepPrevious: true,
  }));
  return (
    <>
      <ErrorMessage error={found.error()} />
      <Show when={found.data()} fallback={<Show when={!found.error()}><LoadingRows label={text('changesLoading')} rows={3} /></Show>}>
        {(changes) => (
          <Show when={changes().compared} fallback={<p class={styles.muted}>{text('nothingToCompare')}</p>}>
            <Show when={!changes().pagesCompared}>
              <p class={styles.hint}>{text('pagesNotCompared')}</p>
            </Show>
            <div class={styles.twoPanels}>
              <Side id="visibility-new-sources" title={text('newSources')} none={text('noNewSources')} side={changes().new} />
              <Side id="visibility-gone-sources" title={text('goneSources')} none={text('noGoneSources')} side={changes().dropped} />
            </div>
          </Show>
        )}
      </Show>
    </>
  );
}

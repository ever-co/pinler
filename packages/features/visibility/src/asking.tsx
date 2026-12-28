// SPDX-License-Identifier: Apache-2.0
import { ErrorMessage, Link } from '@ever-pinler/kit-ui';
import { importProspects, listVisibilityPagesToAsk, type PageToAskView } from '@ever-pinler/runtime-api-client/api';
import { mutation, query, useCache } from '@ever-pinler/runtime-data';
import { safeUrl } from '@ever-pinler/runtime-strings';
import { For, Show } from 'solid-js';
import type { createFilters } from './filters.tsx';
import { noteOf } from './prospect-note.ts';
import { text } from './texts/texts.ts';
import styles from './visibility.module.css';

const numbers = new Intl.NumberFormat('en');
const list = new Intl.ListFormat('en', { type: 'conjunction' });

type Asked = ReturnType<ReturnType<typeof createFilters>['asked']>;

/** One page, why it is worth asking, and the step that makes it a prospect. */
function Row(props: { project: string; base: string; page: PageToAskView }) {
  const cache = useCache();
  const add = mutation({
    run: () => importProspects({ path: { id: props.project }, body: { addresses: [props.page.url], note: noteOf(props.page.prompt, props.page.passage ?? undefined) } }),
    onDone: () => cache.invalidate(['prospects', props.project]),
  });
  const refused = () => add.answer()?.refused[0]?.reason;
  return (
    <li class={styles.toAsk}>
      <div class={styles.answerHead}>
        <Show when={safeUrl(props.page.url)} fallback={props.page.url}>
          {(url) => (
            <a class="text-link" href={url()} target="_blank" rel="noopener noreferrer">
              {props.page.url.replace(/^https?:\/\//, '')}
            </a>
          )}
        </Show>
        <span class={styles.muted}>{text('askNames', { companies: list.format(props.page.competitors), prompts: text('fromPrompts', { count: props.page.prompts, number: numbers.format(props.page.prompts) }) })}</span>
      </div>
      <Show when={props.page.passage}>{(passage) => <blockquote class={styles.quote}>{passage()}</blockquote>}</Show>
      <p class={styles.muted}>
        {text('askedPrompt')} <Link class="text-link" href={`${props.base}/visibility/answers/${props.page.answerId}`}>{props.page.prompt}</Link>
      </p>
      <Show
        when={add.answer() && !refused()}
        fallback={
          <button type="button" class="quiet" disabled={add.working()} aria-label={text('addProspectOf', { page: props.page.url })} onClick={() => add.start()}>
            {text(add.working() ? 'addingProspect' : 'addProspect')}
          </button>
        }
      >
        <p role="status">
          {text('isProspect')} <Link class="text-link" href={`${props.base}/mentions`}>{text('openMentions')}</Link>
        </p>
      </Show>
      <Show when={refused()}>{(reason) => <p role="alert">{reason()}</p>}</Show>
      <ErrorMessage error={add.error()} />
    </li>
  );
}

/** The pages of other sites that answers cite while they name a competitor and leave the brand out. */
export function PagesToAsk(props: { project: string; base: string; asked: Asked }) {
  const found = query(() => ({
    key: ['visibility', 'to-ask', props.project, props.asked],
    read: (signal) => listVisibilityPagesToAsk({ path: { id: props.project }, query: props.asked, signal }),
    keepPrevious: true,
  }));
  return (
    <>
      <ErrorMessage error={found.error()} />
      <Show when={found.data()?.pages.length ? found.data() : undefined}>
        {(view) => (
          <section class="panel" aria-labelledby="visibility-to-ask">
            <h2 id="visibility-to-ask" class={styles.heading}>{text('askTitle')}</h2>
            <p class={styles.hint}>{text('askNote')}</p>
            <Show when={view().all > view().pages.length}>
              <p class={styles.hint}>{text('mostCitedShown', { shown: numbers.format(view().pages.length), all: numbers.format(view().all) })}</p>
            </Show>
            <ol class={styles.quotes}>
              <For each={view().pages} keyed={(page) => page.url}>{(page) => <Row project={props.project} base={props.base} page={page()} />}</For>
            </ol>
          </section>
        )}
      </Show>
    </>
  );
}

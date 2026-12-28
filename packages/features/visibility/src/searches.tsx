// SPDX-License-Identifier: Apache-2.0
import type { SectionProps } from '@ever-pinler/contract-feature';
import { Empty, ErrorMessage, Link, LoadingRows } from '@ever-pinler/kit-ui';
import { type EngineSearchesView, getVisibilitySearches, type SearchesView, type SearchPhraseView, type SearchWordView } from '@ever-pinler/runtime-api-client/api';
import { query } from '@ever-pinler/runtime-data';
import { For, Show } from 'solid-js';
import { Extras } from './extras.tsx';
import { createFilters } from './filters.tsx';
import { Notices } from './notices.tsx';
import { WideTable } from './parts.tsx';
import { text } from './texts/texts.ts';
import styles from './visibility.module.css';

const numbers = new Intl.NumberFormat('en');
const percent = new Intl.NumberFormat('en', { style: 'percent', maximumFractionDigits: 0 });

/** What an engine says of its searches. One that hides them never reads as one that searched for nothing. */
function offerOf(engine: EngineSearchesView) {
  if (engine.shown > 0) return text('searchesShownIn', { share: percent.format(engine.shown / engine.answers), answers: numbers.format(engine.answers) });
  return text(engine.hidden > 0 ? 'searchesHiddenBy' : 'searchesNone');
}

function Engines(props: { engines: readonly EngineSearchesView[]; titles: ReadonlyMap<string, string> }) {
  return (
    <section class="panel" aria-labelledby="searches-engines">
      <h2 id="searches-engines" class={styles.heading}>{text('searchesByEngine')}</h2>
      <dl class={styles.parts}>
        <For each={props.engines}>
          {(engine) => (
            <div>
              <dt>{props.titles.get(engine.route) ?? engine.route}</dt>
              <dd>{offerOf(engine)}</dd>
            </div>
          )}
        </For>
      </dl>
    </section>
  );
}

/** Whether one of its answers was read for the brand, so a share stands. */
const isRead = (phrase: SearchPhraseView) => phrase.read > 0;

function Phrases(props: { found: SearchesView }) {
  return (
    <section class="panel" aria-labelledby="searches-phrases">
      <h2 id="searches-phrases" class={styles.heading}>{text('phrasesTitle')}</h2>
      <Show when={props.found.allPhrases > props.found.phrases.length}>
        <p class={styles.hint}>{text('phrasesShown', { shown: numbers.format(props.found.phrases.length), all: numbers.format(props.found.allPhrases) })}</p>
      </Show>
      <Show when={!props.found.phrases.every(isRead)}>
        <p class={styles.hint}>{text('phrasesNotRead')}</p>
      </Show>
      <WideTable label={text('phraseList')}>
        <table class={styles.slots}>
          <thead>
            <tr>
              <th scope="col">{text('column.phrase')}</th>
              <th scope="col" class={styles.amount}>{text('column.answers')}</th>
              <th scope="col" class={styles.amount}>{text('column.prompts')}</th>
              <th scope="col" class={styles.amount}>{text('column.namesBrand')}</th>
            </tr>
          </thead>
          <tbody>
            <For each={props.found.phrases}>
              {(phrase) => (
                <tr>
                  <th scope="row">{phrase.phrase}</th>
                  <td class={styles.amount}>{numbers.format(phrase.answers)}</td>
                  <td class={styles.amount}>{numbers.format(phrase.prompts)}</td>
                  <td class={styles.amount}>{isRead(phrase) ? percent.format(phrase.brandRate ?? 0) : '—'}</td>
                </tr>
              )}
            </For>
          </tbody>
        </table>
      </WideTable>
    </section>
  );
}

function Words(props: { id: string; title: string; note: string; none: string; words: readonly SearchWordView[] }) {
  return (
    <section class="panel" aria-labelledby={props.id}>
      <h2 id={props.id} class={styles.heading}>{props.title}</h2>
      <p class={styles.hint}>{props.note}</p>
      <Show when={props.words.length > 0} fallback={<p class={styles.muted}>{props.none}</p>}>
        <dl class={styles.parts}>
          <For each={props.words}>
            {(word) => (
              <div>
                <dt>{word.word}</dt>
                <dd>{text('inPrompts', { count: word.prompts, number: numbers.format(word.prompts) })}</dd>
              </div>
            )}
          </For>
        </dl>
      </Show>
    </section>
  );
}

/** What engines searched for before they answered, and how that differs from the prompts. */
export default function SearchesPage(props: SectionProps) {
  const id = () => props.project.id;
  const filters = createFilters(id);
  const searches = query(() => ({
    key: ['visibility', 'searches', id(), filters.asked()],
    read: (signal) => getVisibilitySearches({ path: { id: id() }, query: filters.asked(), signal }),
    keepPrevious: true,
  }));
  return (
    <div class={styles.page}>
      <Notices project={id()} base={props.base} open="cited-pages" />
      <p>
        <Link class="text-link" href={`${props.base}/visibility/sources`}>
          {text('backToSources')}
        </Link>
      </p>
      <filters.Bar />
      <ErrorMessage error={searches.error()} />
      <Show when={searches.data()} fallback={<Show when={!searches.error()}><LoadingRows label={text('searchesLoading')} rows={4} /></Show>}>
        {(found) => (
          <Show
            when={found().engines.length > 0}
            fallback={
              <Empty icon="search" title={text('noAnswersTitle')}>
                <p>{text(filters.narrowed() ? 'nothingMatchesNote' : 'noSearchesNote')}</p>
              </Empty>
            }
          >
            <Engines engines={found().engines} titles={filters.titles()} />
            <Show when={found().phrases.length > 0} fallback={<p class={styles.muted}>{text('noPhrases')}</p>}>
              <Phrases found={found()} />
              <div class={styles.twoPanels}>
                <Words id="searches-added" title={text('wordsAdded')} note={text('wordsAddedNote')} none={text('noWordsAdded')} words={found().added} />
                <Words id="searches-left-out" title={text('wordsLeftOut')} note={text('wordsLeftOutNote')} none={text('noWordsLeftOut')} words={found().leftOut} />
              </div>
            </Show>
            <Extras project={id()} asked={filters.asked()} />
          </Show>
        )}
      </Show>
    </div>
  );
}

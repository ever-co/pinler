// SPDX-License-Identifier: Apache-2.0
// The pages answer engines cite for the questions of a project, and what each says about it.
import { ForEditors } from '@ever-pinler/contract-feature/view';
import { Empty, ErrorMessage, Field, Link, LoadingRows, NativeSelect } from '@ever-pinler/kit-ui';
import { checkCitedPage, type CitedPage, listCitedPages } from '@ever-pinler/runtime-api-client/api';
import { mutation, query, useCache } from '@ever-pinler/runtime-data';
import { createSignal, For, Show } from 'solid-js';
import { keys } from './keys.ts';
import { pageRange, pageSize } from './lines.ts';
import styles from './mentions.module.css';
import {
  missesProduct,
  ownerLine,
  ownerOf,
  pageFacts,
  pageName,
  type PageWindow,
  pageWindows,
  readingLines,
  usualWindow,
  type Whose,
  whoseChoices,
  whoseLabel,
  whoseOf,
  windowOf,
} from './pages.ts';
import { Pager } from './parts.tsx';
import { Reading } from './reading.tsx';
import { text } from './texts/texts.ts';

function CitedPageHead(props: { page: CitedPage }) {
  return (
    <div class={styles.head}>
      <a class="row-title" href={props.page.url} target="_blank" rel="noopener noreferrer" title={props.page.url}>
        {pageName(props.page)}
      </a>
      <span class={styles.tag}>{ownerLine(props.page)}</span>
      <Show when={missesProduct(props.page.check)}>
        <span class={`${styles.tag} ${styles.misses}`}>{text('leavesYouOut')}</span>
      </Show>
    </div>
  );
}

function AskedQuestions(props: { page: CitedPage }) {
  const more = () => props.page.questionCount - props.page.questions.length;
  return (
    <details class={styles.asked}>
      <summary>{text('askedQuestions')}</summary>
      <ul>
        <For each={props.page.questions}>{(question) => <li>{question}</li>}</For>
        <Show when={more() > 0}>
          <li class="muted">{text('more', { count: more() })}</li>
        </Show>
      </ul>
    </details>
  );
}

function CitedPageRow(props: { project: string; base: string; page: CitedPage }) {
  const cache = useCache();
  const read = mutation({
    run: () => checkCitedPage({ path: { id: props.project, pageId: props.page.pageId } }),
    onDone: () => cache.invalidate(keys.citedPages(props.project)),
  });
  const readLabel = () => {
    if (read.working()) return text('reading');
    return props.page.check ? text('readAgain') : text('readPage');
  };
  const lines = () => (props.page.check ? readingLines(props.page.check, props.page.url) : []);
  return (
    <li class={styles.entry}>
      <div class={styles.about}>
        <CitedPageHead page={props.page} />
        <p class={styles.facts}>{pageFacts(props.page)}</p>
        <AskedQuestions page={props.page} />
        <Reading lines={lines()} checkedAt={props.page.check?.checkedAt} />
      </div>
      <div class={styles.actions}>
        <ForEditors>
          <button type="button" class="quiet" disabled={read.working()} onClick={() => read.start()}>
            {readLabel()}
          </button>
        </ForEditors>
        <Link class="text-link" href={`${props.base}/runs/${props.page.evidence.runId}`}>
          {text('latestAnswer')}
        </Link>
      </div>
      <ErrorMessage error={read.error()} />
    </li>
  );
}

function Filters(props: { whose: Whose; days: PageWindow; onWhose: (whose: Whose) => void; onDays: (days: PageWindow) => void }) {
  return (
    <div class={styles.filters}>
      <Field label={text('whosePage')}>
        {(control) => (
          <NativeSelect
            id={control.id}
            value={props.whose}
            choices={whoseChoices.map((whose) => ({ value: whose, label: whoseLabel(whose) }))}
            onPick={(value) => props.onWhose(whoseOf(value))}
          />
        )}
      </Field>
      <Field label={text('citedWithin')}>
        {(control) => (
          <NativeSelect
            id={control.id}
            value={String(props.days)}
            choices={pageWindows.map((days) => ({ value: String(days), label: text('days', { days }) }))}
            onPick={(value) => props.onDays(windowOf(value))}
          />
        )}
      </Field>
    </div>
  );
}

/** Why the list is empty: nothing was cited yet, or nothing fits the filter. */
function Nothing(props: { filtered: boolean; days: number }) {
  return (
    <Show when={!props.filtered} fallback={<p class="muted">{text('noPagesMatch', { days: props.days })}</p>}>
      <Empty title={text('noPages')} icon="files">
        <ForEditors first>
          <p>{text('noPagesNote')}</p>
        </ForEditors>
      </Empty>
    </Show>
  );
}

export function CitedPages(props: { project: string; base: string }) {
  const [whose, setWhose] = createSignal<Whose>('');
  const [days, setDays] = createSignal<PageWindow>(usualWindow);
  const [offset, setOffset] = createSignal(0);
  const pages = query(() => {
    const owner = ownerOf(whose());
    const filter = owner ? { owner } : {};
    return {
      key: keys.citedPages(props.project, whose(), days(), offset()),
      read: (signal) => listCitedPages({ path: { id: props.project }, query: { ...filter, days: days(), limit: pageSize, offset: offset() }, signal }),
      // The buttons below the list stay while the next page loads. Its rows do not: they belong to the filter before.
      keepPrevious: true,
    };
  });
  const current = () => (pages.previous() ? undefined : pages.data());
  const shown = () => current()?.pages.length ?? 0;
  function filter(change: () => void) {
    change();
    setOffset(0);
  }
  return (
    <section class="panel" aria-labelledby="cited-pages-title">
      <div class="panel-title">
        <h2 id="cited-pages-title">{text('pagesTitle')}</h2>
        <Show when={shown() > 0 && current()}>{(list) => <span class="counter">{pageRange(list(), shown())}</span>}</Show>
      </div>
      <p class={styles.intro}>{text('pagesIntro')}</p>
      <Filters
        whose={whose()}
        days={days()}
        onWhose={(next) => filter(() => setWhose(next))}
        onDays={(next) => filter(() => setDays(next))}
      />
      <ErrorMessage error={pages.error()} />
      <Show when={pages.loading() || pages.previous()}>
        <LoadingRows label={text('loadingPages')} rows={4} />
      </Show>
      <Show when={current() && shown() === 0}>
        <Nothing filtered={whose() !== ''} days={days()} />
      </Show>
      <Show when={shown() > 0}>
        <ul class={styles.entries}>
          {/* Keyed by the page, so one that is read again keeps its row with the questions open. */}
          <For each={current()?.pages ?? []} keyed={(page) => page.pageId}>
            {(page) => <CitedPageRow project={props.project} base={props.base} page={page()} />}
          </For>
        </ul>
      </Show>
      <Pager
        label={text('pagerOfPages')}
        list={pages.data()}
        shown={pages.data()?.pages.length ?? 0}
        offset={offset()}
        waiting={pages.previous()}
        onOffset={setOffset}
      />
    </section>
  );
}

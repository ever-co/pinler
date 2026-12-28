// SPDX-License-Identifier: Apache-2.0
// The journalists who write about a topic: the news search job of the tools finds articles in the customer's own key,
// or the person pastes their addresses, and Pinler reads each article's own page for who wrote it. It keeps nothing.
import { ErrorMessage } from '@ever-pinler/kit-ui';
import {
  findJournalists,
  getToolRun,
  type Journalist,
  type Journalists as JournalistsView,
  runJob,
  type ToolboxRun,
} from '@ever-pinler/runtime-api-client/api';
import { mutation } from '@ever-pinler/runtime-data';
import { createSignal, For, Show } from 'solid-js';
import { monogramOf } from './labels.ts';
import { OutLink } from './parts.tsx';
import { articleDay, articlesOf, articleTitle, mostArticles, pastedArticles, searchNote } from './press-labels.ts';
import styles from './press.module.css';
import submissions from './submissions.module.css';
import { text } from './texts/texts.ts';

/** The job of the tools that searches the news. */
const newsJob = 'search.news';
/** How long to wait between two looks at a news search still running, and how many looks at most. */
const lookEvery = 2000;
const mostLooks = 15;

type Found = { view?: JournalistsView; note?: string };

const pause = (milliseconds: number) => new Promise((done) => setTimeout(done, milliseconds));

/** A news search on the topic, followed until it ends or the wait runs out. */
async function searchedNews(topic: string): Promise<ToolboxRun> {
  // The job's input is free-form in the API document, so it is given as the job names its fields.
  const values: Record<string, unknown> = { query: topic, limit: mostArticles };
  const input = values as Record<string, never>;
  let run = await runJob({ path: { id: newsJob }, body: { input } });
  for (let looks = 0; run.state === 'working' && looks < mostLooks; looks += 1) {
    await pause(lookEvery);
    run = await getToolRun({ path: { id: run.id } });
  }
  return run;
}

function JournalistRow(props: { journalist: Journalist }) {
  const count = () => props.journalist.articles.length;
  return (
    <li class={submissions.item}>
      <span class={submissions.mark} aria-hidden="true">
        {monogramOf(props.journalist.name)}
      </span>
      <div class={submissions.itemBody}>
        <h5>{props.journalist.name}</h5>
        <p class={submissions.muted}>{[props.journalist.site, text('journalistArticles', { count: count() })].join(' · ')}</p>
        <div class={styles.articles}>
          <For each={props.journalist.articles}>
            {(article) => (
              <span>
                <OutLink href={article.url}>{articleTitle(article)}</OutLink>
                <Show when={articleDay(article)}>{(day) => <span class={submissions.muted}> · {day()}</span>}</Show>
              </span>
            )}
          </For>
        </div>
      </div>
      <div class={submissions.itemControls}>
        <Show when={props.journalist.authorUrl}>{(page) => <OutLink href={page()}>{text('authorPage')}</OutLink>}</Show>
      </div>
    </li>
  );
}

/** Journalists by topic, from the bylines of the articles a news search finds or the person pastes. */
export function Journalists(props: { project: string }) {
  const [shown, setShown] = createSignal<Found | null>(null);
  const read = (urls: string[]) => findJournalists({ path: { id: props.project }, body: { urls } });
  const search = mutation({
    run: async (topic: string): Promise<Found> => {
      const run = await searchedNews(topic);
      const note = searchNote(run);
      if (note) return { note };
      return { view: await read(articlesOf(run.result)) };
    },
    onDone: (found) => setShown(found),
  });
  const paste = mutation({
    run: async (urls: string[]): Promise<Found> => ({ view: await read(urls) }),
    onDone: (found) => setShown(found),
  });
  const busy = () => search.working() || paste.working();
  return (
    <section class="panel" aria-labelledby="journalists-title">
      <div class="panel-title">
        <h2 id="journalists-title">{text('journalists')}</h2>
      </div>
      <p class={styles.intro}>{text('journalistsIntro')}</p>
      <div class={styles.section}>
        <form
          class={styles.inline}
          onSubmit={(event) => {
            event.preventDefault();
            setShown(null);
            search.start(String(new FormData(event.currentTarget).get('topic') ?? '').trim());
          }}
        >
          <label>
            {text('journalistTopic')}
            <input name="topic" type="text" required maxlength="200" />
          </label>
          <button type="submit" disabled={busy()}>
            {search.working() ? text('searchingNews') : text('searchNews')}
          </button>
        </form>
        <form
          class={styles.inline}
          onSubmit={(event) => {
            event.preventDefault();
            setShown(null);
            paste.start(pastedArticles(String(new FormData(event.currentTarget).get('articles') ?? '')));
          }}
        >
          <label>
            {text('pasteArticles')}
            <textarea name="articles" rows="3" required />
          </label>
          <button type="submit" disabled={busy()}>
            {paste.working() ? text('readingArticles') : text('readArticles')}
          </button>
        </form>
        <ErrorMessage error={search.error() ?? paste.error()} />
        <Show when={shown()?.note}>
          {(note) => (
            <p class="notice" role="status">
              {note()}
            </p>
          )}
        </Show>
      </div>
      <Show when={shown()?.view}>
        {(view) => (
          <div class={styles.section}>
            <Show when={view().journalists.length > 0} fallback={<p class="muted">{text('noJournalists')}</p>}>
              <ul class={submissions.items} aria-label={text('journalistsList')}>
                <For each={view().journalists}>{(journalist) => <JournalistRow journalist={journalist} />}</For>
              </ul>
            </Show>
            <Show when={view().unread.length > 0}>
              <p class="muted">{text('unreadArticles', { count: view().unread.length })}</p>
            </Show>
          </div>
        )}
      </Show>
    </section>
  );
}

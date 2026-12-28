// SPDX-License-Identifier: Apache-2.0
import type { SectionProps } from '@ever-pinler/contract-feature';
import { Empty, ErrorMessage, Link, LoadingRows, NativeSelect } from '@ever-pinler/kit-ui';
import { type AnswerRowView, listVisibilityAnswers } from '@ever-pinler/runtime-api-client/api';
import { query } from '@ever-pinler/runtime-data';
import { useSearchParams } from '@solidjs/router';
import { createSignal, For, Show } from 'solid-js';
import { createFilters } from './filters.tsx';
import { marketName } from './forms.tsx';
import { Notices } from './notices.tsx';
import { text } from './texts/texts.ts';
import styles from './visibility.module.css';

const time = new Intl.DateTimeFormat('en', { dateStyle: 'medium', timeStyle: 'short' });
const tolds = ['named', 'not_named', 'knows_nothing', 'refused', 'not_read'] as const;
const tones = ['positive', 'neutral', 'mixed', 'negative'] as const;
const orders = ['newest', 'least_positive'] as const;
const all = 'all';

type Kept = { text?: string; told?: string; tone?: string; order?: string };

/** What an answer does with the brand, in a few words: `Named second, positive`. */
export function Told(props: { answer: Pick<AnswerRowView, 'told' | 'tone' | 'position' | 'recommended'> }) {
  const words = () => {
    const { told, tone, position, recommended } = props.answer;
    if (told !== 'named') return text(`told.${told}`);
    const place = position ? text('namedAt', { place: position }) : text('told.named');
    return [place, recommended && text('recommendedIt'), tone && text(`toneOf.${tone}`)].filter(Boolean).join(', ');
  };
  return (
    <span class={styles.told} data-tone={props.answer.tone ?? undefined}>
      {words()}
    </span>
  );
}

/** One answer of the list: its prompt, what it does with the brand, the passage, and where and when it was asked. */
function Row(props: { answer: AnswerRowView; base: string; titles: ReadonlyMap<string, string> }) {
  const engine = () => props.titles.get(props.answer.route) ?? props.answer.route;
  return (
    <li>
      <div class={styles.answerHead}>
        <Link href={`${props.base}/visibility/answers/${props.answer.id}`} class={styles.answerPrompt}>
          {props.answer.prompt}
        </Link>
        <Told answer={props.answer} />
      </div>
      <p class={styles.excerpt}>
        {props.answer.excerpt.before}
        <Show when={props.answer.excerpt.marked}>
          <mark>{props.answer.excerpt.marked}</mark>
        </Show>
        {props.answer.excerpt.after}
      </p>
      <p class={styles.muted}>
        {engine()} · {marketName(props.answer)} · <time datetime={props.answer.askedAt}>{time.format(new Date(props.answer.askedAt))}</time>
      </p>
    </li>
  );
}

type Asked = Omit<NonNullable<Parameters<typeof listVisibilityAnswers>[0]['query']>, 'cursor'>;

/** Why the list is empty: nothing matches what was asked for, or no answer came in yet. */
function NoAnswers(props: { base: string; narrowed: boolean }) {
  return (
    <Show
      when={props.narrowed}
      fallback={
        <Empty icon="message-square" title={text('noFiguresTitle')}>
          <p>{text('noneCameNote')}</p>
          <Link class="button-link" href={`${props.base}/visibility/engines`}>
            {text('chooseEngines')}
          </Link>
        </Empty>
      }
    >
      <Empty icon="search" title={text('noAnswersTitle')}>
        <p>{text('noAnswersNote')}</p>
      </Empty>
    </Show>
  );
}

/** A page of the list. The last one offers the next. */
function Page(props: { project: string; base: string; asked: Asked; narrowed: boolean; cursor: string; last: boolean; titles: ReadonlyMap<string, string>; onMore: (cursor: string) => void }) {
  const found = query(() => ({
    key: ['visibility', 'answers', props.project, JSON.stringify(props.asked), props.cursor],
    read: (signal) => listVisibilityAnswers({ path: { id: props.project }, query: { ...props.asked, cursor: props.cursor || undefined }, signal }),
  }));
  return (
    <>
      <ErrorMessage error={found.error()} />
      <Show when={found.data()} fallback={<Show when={!found.error()}><LoadingRows label={text('answersLoading')} /></Show>}>
        {(page) => (
          <>
            <Show
              when={page().answers.length > 0}
              fallback={
                <Show when={props.cursor === ''}>
                  <NoAnswers base={props.base} narrowed={props.narrowed} />
                </Show>
              }
            >
              <ol class={styles.answers}>
                <For each={page().answers}>{(answer) => <Row answer={answer} base={props.base} titles={props.titles} />}</For>
              </ol>
            </Show>
            <Show when={props.last && page().next}>
              {(next) => (
                <button type="button" class={['quiet', styles.more]} onClick={() => props.onMore(next())}>
                  {text('moreAnswers')}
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
function Pages(props: { project: string; base: string; asked: Asked; narrowed: boolean; titles: ReadonlyMap<string, string> }) {
  const [cursors, setCursors] = createSignal<readonly string[]>(['']);
  return (
    <For each={cursors()}>
      {(cursor, place) => (
        <Page {...props} cursor={cursor} last={place() === cursors().length - 1} onMore={(next) => setCursors((read) => [...read, next])} />
      )}
    </For>
  );
}

/** The answers behind the figures: searched by their exact words, by what they do with the brand, and by the filter of the figures. */
export default function AnswersPage(props: SectionProps) {
  const filters = createFilters(() => props.project.id);
  const [search, setSearch] = useSearchParams<Kept>();
  const told = () => tolds.find((one) => one === search.told);
  const tone = () => tones.find((one) => one === search.tone);
  const order = () => orders.find((one) => one === search.order) ?? orders[0];
  const asked = (): Asked => ({ ...filters.asked(), text: search.text || undefined, told: told(), tone: tone(), order: order() });
  const narrowed = () => filters.narrowed() || Boolean(search.text || told() || tone());
  const pick = (name: keyof Kept) => (value: string) => setSearch({ [name]: value === all ? undefined : value }, { scroll: false });
  function look(event: SubmitEvent & { currentTarget: HTMLFormElement }) {
    event.preventDefault();
    const words = String(new FormData(event.currentTarget).get('text') ?? '').trim();
    setSearch({ text: words || undefined }, { scroll: false });
  }
  return (
    <div class={styles.page}>
      <Notices project={props.project.id} base={props.base} open="answers" />
      <filters.Bar />
      <form role="search" class={styles.filters} aria-label={text('searchAnswers')} onSubmit={look}>
        <label class={styles.wordsField}>
          {text('exactWords')}
          <input type="search" name="text" maxlength="200" value={search.text ?? ''} />
        </label>
        <label>
          {text('brandInAnswer')}
          <NativeSelect value={told() ?? all} choices={[{ value: all, label: text('told.all') }, ...tolds.map((value) => ({ value, label: text(`told.${value}`) }))]} onPick={pick('told')} />
        </label>
        <label>
          {text('toneOfAnswer')}
          <NativeSelect value={tone() ?? all} choices={[{ value: all, label: text('toneOf.all') }, ...tones.map((value) => ({ value, label: text(`toneIs.${value}`) }))]} onPick={pick('tone')} />
        </label>
        <label>
          {text('orderOfAnswers')}
          <NativeSelect value={order()} choices={orders.map((value) => ({ value, label: text(`order.${value}`) }))} onPick={pick('order')} />
        </label>
        <button type="submit">{text('searchNow')}</button>
      </form>
      <section class="panel" aria-label={text('answersTitle')}>
        <Show when={JSON.stringify(asked())} keyed>
          {(_: string) => <Pages project={props.project.id} base={props.base} asked={asked()} narrowed={narrowed()} titles={filters.titles()} />}
        </Show>
      </section>
    </div>
  );
}

// SPDX-License-Identifier: Apache-2.0
import type { SectionProps } from '@ever-pinler/contract-feature';
import { Empty, ErrorMessage, Link, LoadingRows } from '@ever-pinler/kit-ui';
import { type BreakdownRowView, getVisibilityBreakdown, getVisibilityTone, type QuoteView, type ToneSplitView } from '@ever-pinler/runtime-api-client/api';
import { query } from '@ever-pinler/runtime-data';
import { For, Match, Show, Switch } from 'solid-js';
import { createBrand, createJudge, rulerLine } from './brand-state.ts';
import { createFilters } from './filters.tsx';
import { Notices } from './notices.tsx';
import { Headline, Moved, NoBrand, shown } from './overview.tsx';
import { WideTable } from './parts.tsx';
import { Statements } from './statements.tsx';
import { text } from './texts/texts.ts';
import styles from './visibility.module.css';

const numbers = new Intl.NumberFormat('en');
const percent = new Intl.NumberFormat('en', { style: 'percent', maximumFractionDigits: 0 });
const day = new Intl.DateTimeFormat('en', { dateStyle: 'medium', timeZone: 'UTC' });
const tones = ['positive', 'neutral', 'mixed', 'negative'] as const;
const mostPrompts = 10;

const sumOf = (split: ToneSplitView) => tones.reduce((total, tone) => total + split[tone], 0);

/** How many answers are of each tone, as one bar and in words. */
function Split(props: { split: ToneSplitView }) {
  const all = () => sumOf(props.split);
  return (
    <dl class={styles.split}>
      <For each={tones}>
        {(tone) => (
          <div>
            <dt>{text(`toneIs.${tone}`)}</dt>
            <dd>
              {numbers.format(props.split[tone])} <span class={styles.muted}>{percent.format(all() > 0 ? props.split[tone] / all() : 0)}</span>
            </dd>
            <svg class={styles.splitBar} aria-hidden="true">
              <rect width={`${all() > 0 ? (props.split[tone] / all()) * 100 : 0}%`} height="8" rx="4" data-tone={tone} />
            </svg>
          </div>
        )}
      </For>
    </dl>
  );
}

/** The prompts whose answers speak least well of the brand. */
export function leastPositive(rows: readonly BreakdownRowView[]) {
  return rows
    .filter((row) => row.tone)
    .toSorted((one, other) => (one.tone?.value ?? 0) - (other.tone?.value ?? 0) || one.name.localeCompare(other.name, 'en'))
    .slice(0, mostPrompts);
}

/** The clearest passages of one tone, each leading to its answer. */
function Quotes(props: { tone: (typeof tones)[number]; quotes: readonly QuoteView[]; base: string }) {
  const own = () => props.quotes.filter((quote) => quote.tone === props.tone);
  return (
    <Show when={own().length > 0}>
      <h3 class={styles.subheading}>{text(`toneIs.${props.tone}`)}</h3>
      <ul class={styles.quotes}>
        <For each={own()}>
          {(quote) => (
            <li>
              <blockquote class={styles.quote}>
                {quote.excerpt.before}
                <mark>{quote.excerpt.marked}</mark>
                {quote.excerpt.after}
              </blockquote>
              <p class={styles.muted}>
                <Link class="text-link" href={`${props.base}/visibility/answers/${quote.answerId}`}>
                  {quote.prompt}
                </Link>{' '}
                {day.format(new Date(quote.askedAt))}
              </p>
            </li>
          )}
        </For>
      </ul>
    </Show>
  );
}

/** Why there is no tone: the project has no brand, its answers are read for names alone, or none speaks of the brand. */
function NoTone(props: { project: string; base: string; narrowed: boolean }) {
  const brand = createBrand(() => props.project);
  const judge = createJudge(() => props.project);
  const error = () => brand.error() ?? judge.error();
  const byNames = () => {
    const found = judge.data();
    return found?.judgedBy === 'names' ? found : undefined;
  };
  return (
    <Switch
      fallback={
        <Empty icon="message-square" title={text('noToneTitle')}>
          <p>{text(props.narrowed ? 'nothingMatchesNote' : 'noToneNote')}</p>
        </Empty>
      }
    >
      <Match when={error()}>
        <ErrorMessage error={error()} />
      </Match>
      <Match when={!brand.data() || !judge.data()}>
        <LoadingRows label={text('figuresLoading')} rows={4} />
      </Match>
      <Match when={!brand.data()?.brand}>
        <NoBrand base={props.base} />
      </Match>
      <Match when={byNames()}>
        {(found) => (
          <Empty icon="message-square" title={text('toneNotRead')}>
            <p>{rulerLine(found())}</p>
            <Link class="button" href={`${props.base}/visibility/brand`}>
              {text('chooseJudge')}
            </Link>
          </Empty>
        )}
      </Match>
    </Switch>
  );
}

/** How answers speak of the brand: the score, its split, the engines, the weakest prompts, and passages to read. */
export default function TonePage(props: SectionProps) {
  const id = () => props.project.id;
  const filters = createFilters(id);
  const tone = query(() => ({ key: ['visibility', 'tone', id(), filters.asked()], read: (signal) => getVisibilityTone({ path: { id: id() }, query: filters.asked(), signal }), keepPrevious: true }));
  const prompts = query(() => ({
    key: ['visibility', 'breakdown', id(), 'prompt', filters.asked()],
    read: (signal) => getVisibilityBreakdown({ path: { id: id() }, query: { ...filters.asked(), by: 'prompt' }, signal }),
    keepPrevious: true,
  }));
  const days = () => filters.covered();
  return (
    <div class={styles.page}>
      <Notices project={id()} base={props.base} open="tone" />
      <filters.Bar />
      <ErrorMessage error={tone.error()} />
      <Show when={tone.data()} fallback={<Show when={!tone.error()}><LoadingRows label={text('figuresLoading')} rows={4} /></Show>}>
        {(found) => (
          <Show
            when={sumOf(found().split) > 0}
            fallback={<NoTone project={id()} base={props.base} narrowed={filters.narrowed()} />}
          >
            <section class={styles.toneHead} aria-label={text('measure.tone')} aria-busy={tone.previous() ? 'true' : undefined}>
              <Headline label={text('measure.tone')} figure={found().tone} kind="score" days={days()} none={text('noTone')} />
              <Split split={found().split} />
            </section>
            <section class="panel" aria-labelledby="tone-engines">
              <h2 id="tone-engines" class={styles.heading}>{text('toneByEngine')}</h2>
              <WideTable label={text('toneList')}>
                <table class={styles.slots}>
                  <thead>
                    <tr>
                      <th scope="col">{text('engine')}</th>
                      <th scope="col" class={styles.amount}>{text('measure.tone')}</th>
                      <For each={tones}>{(one) => <th scope="col" class={styles.amount}>{text(`toneIs.${one}`)}</th>}</For>
                      <th scope="col" class={styles.searches}>{text('toneMoved')}</th>
                    </tr>
                  </thead>
                  <tbody>
                    <For each={found().engines}>
                      {(engine) => (
                        <tr>
                          <th scope="row">{filters.titles().get(engine.route) ?? engine.route}</th>
                          <td class={styles.amount} data-few={engine.tone?.few ? 'true' : undefined}>{shown(engine.tone, 'score')}</td>
                          <For each={tones}>{(one) => <td class={styles.amount}>{numbers.format(engine.split[one])}</td>}</For>
                          <td class={styles.searches}><Show when={engine.tone}>{(figure) => <Moved figure={figure()} kind="score" days={days()} />}</Show></td>
                        </tr>
                      )}
                    </For>
                  </tbody>
                </table>
              </WideTable>
            </section>
            <section class="panel" aria-labelledby="tone-prompts">
              <h2 id="tone-prompts" class={styles.heading}>{text('leastPositive')}</h2>
              <ErrorMessage error={prompts.error()} />
              <Show when={prompts.data()} fallback={<LoadingRows label={text('figuresLoading')} rows={3} />}>
                {(rows) => (
                  <ol class={styles.weakest}>
                    <For each={leastPositive(rows().rows)}>
                      {(row) => (
                        <li>
                          <Link class="text-link" href={`${props.base}/visibility/answers?${new URLSearchParams({ ...filters.address(), prompt: row.key, order: 'least_positive' })}`}>{row.name}</Link>
                          <span class={styles.amount} data-few={row.tone?.few ? 'true' : undefined}>{shown(row.tone, 'score')}</span>
                        </li>
                      )}
                    </For>
                  </ol>
                )}
              </Show>
            </section>
            <Statements project={id()} base={props.base} filters={filters} />
            <Show when={found().quotes.length > 0}>
              <section class="panel" aria-labelledby="tone-quotes">
                <h2 id="tone-quotes" class={styles.heading}>{text('quotes')}</h2>
                <p class={styles.hint}>{text('quotesNote')}</p>
                <For each={tones}>{(one) => <Quotes tone={one} quotes={found().quotes} base={props.base} />}</For>
              </section>
            </Show>
          </Show>
        )}
      </Show>
    </div>
  );
}

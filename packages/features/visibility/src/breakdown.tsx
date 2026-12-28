// SPDX-License-Identifier: Apache-2.0
import type { SectionProps } from '@ever-pinler/contract-feature';
import { shares, SparkLine } from '@ever-pinler/kit-charts';
import { Empty, ErrorMessage, Link, LoadingRows, NativeSelect } from '@ever-pinler/kit-ui';
import { type BreakdownRowView, type By, getVisibilityBreakdown } from '@ever-pinler/runtime-api-client/api';
import { query } from '@ever-pinler/runtime-data';
import { useSearchParams } from '@solidjs/router';
import { For, Show } from 'solid-js';
import { createFilters } from './filters.tsx';
import { Notices } from './notices.tsx';
import { Moved, shown } from './overview.tsx';
import { type Order, orders, sorted } from './rows.ts';
import { text } from './texts/texts.ts';
import styles from './visibility.module.css';

const numbers = new Intl.NumberFormat('en');
const countryNames = new Intl.DisplayNames('en', { type: 'region' });
const kinds: readonly By[] = ['prompt', 'tag', 'persona', 'intent', 'country', 'engine'];

/** The filter of the overview a row stands for, by what the rows are. */
const filterOf = { prompt: 'prompt', tag: 'tag', persona: 'persona', intent: 'intent', country: 'market', engine: 'engine' } as const;

/** One prompt or group: its visibility, how it moved, and the line of the period from 0 to 100 percent. */
function Card(props: { row: BreakdownRowView; name: string; href?: string; days: number }) {
  return (
    <li class={styles.card}>
      <h3 class={styles.cardName}>
        <Show when={props.href} fallback={props.name}>
          {(href) => <Link href={href()}>{props.name}</Link>}
        </Show>
      </h3>
      <Show when={props.row.visibility} fallback={<p class={styles.muted}>{text('rowNotRead')}</p>}>
        {(figure) => (
          <>
            <div class={styles.cardFigure}>
              <strong data-few={figure().few ? 'true' : undefined}>{shown(figure(), 'share')}</strong>
              <SparkLine label={props.name} values={props.row.values.map((value) => value ?? null)} numbers={shares} end={1} />
            </div>
            <Moved figure={figure()} kind="share" days={props.days} />
          </>
        )}
      </Show>
      <dl class={styles.cardMore}>
        <div>
          <dt>{text('measure.shareOfVoice')}</dt>
          <dd>{shown(props.row.shareOfVoice, 'share')}</dd>
        </div>
        <div>
          <dt>{text('measure.position')}</dt>
          <dd>{shown(props.row.position, 'place')}</dd>
        </div>
        <div>
          <dt>{text('measure.tone')}</dt>
          <dd>{shown(props.row.tone, 'score')}</dd>
        </div>
        <div>
          <dt>{text('answersTitle')}</dt>
          <dd>{numbers.format(props.row.answers)}</dd>
        </div>
      </dl>
    </li>
  );
}

/** The brand's visibility prompt by prompt, or by tag, persona, intent, market or engine. */
export default function BreakdownPage(props: SectionProps) {
  const filters = createFilters(() => props.project.id);
  const [search, setSearch] = useSearchParams<{ by?: string; order?: string }>();
  const by = (): By => kinds.find((one) => one === search.by) ?? 'prompt';
  const order = (): Order => orders.find((one) => one === search.order) ?? 'most';
  const found = query(() => ({
    key: ['visibility', 'breakdown', props.project.id, by(), filters.asked()],
    read: (signal) => getVisibilityBreakdown({ path: { id: props.project.id }, query: { ...filters.asked(), by: by() }, signal }),
    keepPrevious: true,
  }));
  const name = (row: BreakdownRowView) => {
    const kind = found.data()?.by;
    if (kind === 'country') return countryNames.of(row.key) ?? row.key;
    if (kind === 'engine') return filters.titles().get(row.key) ?? row.key;
    if (kind === 'intent') return text(`intent.${row.key as 'learn'}`);
    return row.name;
  };
  /** The overview of a row alone, with every filter its figures were read with. */
  const href = (row: BreakdownRowView) => {
    const filter = filterOf[found.data()?.by ?? 'prompt'];
    return `${props.base}/visibility?${new URLSearchParams({ ...filters.address(), [filter]: row.key })}`;
  };
  return (
    <div class={styles.page}>
      <Notices project={props.project.id} base={props.base} open="share" />
      <filters.Bar />
      <section class="panel" aria-labelledby="visibility-breakdown">
        <div class={styles.panelHead}>
          <h2 id="visibility-breakdown" class={styles.heading}>
            {text(`by.${by()}`)}
          </h2>
          <form class={styles.filters} role="search" aria-label={text('breakdownChoices')} onSubmit={(event) => event.preventDefault()}>
            <label>
              {text('breakdownBy')}
              <NativeSelect value={by()} choices={kinds.map((value) => ({ value, label: text(`by.${value}`) }))} onPick={(value) => setSearch({ by: value === 'prompt' ? undefined : value }, { scroll: false })} />
            </label>
            <label>
              {text('orderOfAnswers')}
              <NativeSelect value={order()} choices={orders.map((value) => ({ value, label: text(`rows.${value}`) }))} onPick={(value) => setSearch({ order: value === 'most' ? undefined : value }, { scroll: false })} />
            </label>
          </form>
        </div>
        <ErrorMessage error={found.error()} />
        <Show when={found.data()} fallback={<Show when={!found.error()}><LoadingRows label={text('figuresLoading')} /></Show>}>
          {(breakdown) => (
            <Show when={breakdown().rows.length > 0} fallback={
                <Empty icon="search" title={text('nothingMatchesTitle')}>
                  <p>{text('nothingMatchesNote')}</p>
                </Empty>
              }>
              <ul class={styles.cards}>
                <For each={sorted(breakdown().rows, order(), name)}>{(row) => <Card row={row} name={name(row)} href={href(row)} days={filters.covered()} />}</For>
              </ul>
            </Show>
          )}
        </Show>
      </section>
    </div>
  );
}

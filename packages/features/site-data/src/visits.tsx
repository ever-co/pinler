// SPDX-License-Identifier: Apache-2.0
import type { SectionProps } from '@ever-pinler/contract-feature';
import { BarList, LineChart, StatTile, type Step, type Value } from '@ever-pinler/kit-charts';
import { type Column, DataTable, type View } from '@ever-pinler/kit-table';
import { ErrorMessage, NativeSelect } from '@ever-pinler/kit-ui';
import {
  type AnswerEngineVisitsView,
  type EnginePageView,
  listAnswerEngineVisits,
  listVisits,
  type MoneyView,
  type VisitMeasuresView,
  type VisitPointView,
  type VisitRowView,
  type VisitsView,
} from '@ever-pinler/runtime-api-client/api';
import { query } from '@ever-pinler/runtime-data';
import { useSearchParams } from '@solidjs/router';
import { createSignal, For, Show } from 'solid-js';
import {
  compareChoices,
  countOf,
  dayOf,
  daysLine,
  FilterForm,
  nameOf,
  pathOf,
  pick,
  rangeOf,
  readSources,
  WithoutSource,
} from './parts.tsx';
import styles from './site-data.module.css';
import { text } from './texts/texts.ts';

const pointChoices = ['day', 'week', 'month'] as const;
const measures = ['sessions', 'users', 'keyEvents'] as const;
type Measure = (typeof measures)[number];
const groups = ['channel', 'page', 'source', 'date'] as const;
const channels = ['organic_search', 'answer_engine', 'paid_search', 'referral', 'social', 'email', 'direct', 'other'] as const;
const pageMatches = ['contains', 'starts_with', 'is'] as const;
const sortable: Record<string, string> = { sessions: 'sessions', users: 'users', keyEvents: 'key_events', change: 'sessions_change' };
const pageSize = 50;
const enginePageSize = 25;
const microsPerUnit = 1_000_000;

type Filters = {
  days?: string;
  from?: string;
  to?: string;
  points?: string;
  compare?: string;
  measure?: string;
  group?: string;
  channel?: string;
  page?: string;
  pageMatch?: string;
  source?: string;
};

const valueOf = (measured: VisitMeasuresView | null | undefined, measure: Measure): Value => measured?.[measure] ?? null;

/** A point no source has read anything of, which the chart hatches instead of drawing it as 0. */
const isUnread = (point: VisitPointView) => point.notRead > 0 && (point.sessions ?? 0) === 0;

const amountOf = (money: MoneyView) => money.micros / microsPerUnit;
const currencyOf = (currency: string): Intl.NumberFormatOptions => ({ style: 'currency', currency });

function Filtering(props: { search: Filters; onPick: (changes: Filters) => void }) {
  const given = (name: keyof Filters) => props.search[name] ?? '';
  const narrowing = () => [props.search.channel, props.search.page, props.search.source].filter(Boolean).length;
  return (
    <FilterForm
      search={props.search}
      narrowing={narrowing()}
      onPick={props.onPick}
      onApply={(read) => props.onPick({ page: read('page'), source: read('source') })}
    >
      <label>
        {text('channel')}
        <NativeSelect
          value={given('channel')}
          choices={[{ value: '', label: text('everyChannel') }, ...channels.map((value) => ({ value, label: nameOf('channel', value) }))]}
          onPick={(value) => props.onPick({ channel: value })}
        />
      </label>
      <label>
        {text('landingPage')}
        <span class={styles.pair}>
          <NativeSelect
            value={pick(pageMatches, props.search.pageMatch, 'contains')}
            choices={pageMatches.map((value) => ({ value, label: nameOf('match', value) }))}
            onPick={(value) => props.onPick({ pageMatch: value })}
          />
          <input name="page" type="search" value={given('page')} aria-label={text('pageText')} />
        </span>
      </label>
      <label>
        {text('visitSource')}
        <input name="source" type="search" value={given('source')} placeholder={text('visitSourceHint')} />
      </label>
    </FilterForm>
  );
}

/** The measures the sources give, each against the days compared with; revenue once for each currency. */
function Tiles(props: { figures: VisitsView; against: string }) {
  const totals = () => props.figures.totals;
  const before = () => totals().before ?? undefined;
  const shown = () => measures.filter((measure) => props.figures.given.includes(measure));
  const missing = () => [...measures, 'revenue'].filter((measure) => !props.figures.given.includes(measure));
  const revenueBefore = (currency: string) => before()?.revenue?.find((money) => money.currency === currency);
  return (
    <section aria-label={text('totals')}>
      <div class="tiles">
        <For each={shown()}>{(measure) => <StatTile label={nameOf('visitMeasure', measure)} value={valueOf(totals(), measure)} before={valueOf(before(), measure)} against={props.against} />}</For>
        <For each={totals().revenue ?? []}>
          {(money) => {
            const then = revenueBefore(money.currency);
            return (
              <StatTile
                label={text('revenueIn', { currency: money.currency })}
                value={amountOf(money)}
                before={then ? amountOf(then) : undefined}
                against={props.against}
                numbers={currencyOf(money.currency)}
              />
            );
          }}
        </For>
      </div>
      <Show when={missing().length > 0}>
        <p class={styles.daysLine}>{text('notGiven', { measures: missing().map((measure) => nameOf('visitMeasure', measure)).join(', ') })}</p>
      </Show>
    </section>
  );
}

function Trend(props: { figures: VisitsView; measure: Measure; step: Step; sources: string; updating: boolean; onMeasure: (measure: string) => void }) {
  const points = () => props.figures.points;
  const series = () => {
    const now = { id: 'now', label: text('thisPeriod'), values: points().map((point) => (isUnread(point) ? null : valueOf(point, props.measure))) };
    if (!props.figures.compareFrom) return [now];
    const before = { id: 'before', label: text('periodBefore'), values: points().map((point) => valueOf(point.before, props.measure)), tone: 'rest' as const };
    return [now, before];
  };
  const choices = () => measures.filter((measure) => props.figures.given.includes(measure));
  return (
    <section class="panel">
      <LineChart
        level={2}
        title={text('trendTitle', { measure: nameOf('visitMeasure', props.measure), points: nameOf('points', props.step) })}
        note={text('trendNote', { from: dayOf(props.figures.from), to: dayOf(props.figures.to), sources: props.sources })}
        size="large"
        updating={props.updating}
        step={props.step}
        days={points().map((point) => point.key)}
        series={series()}
        actions={
          <label class={styles.inline}>
            {text('measure')}
            <NativeSelect value={props.measure} choices={choices().map((value) => ({ value, label: nameOf('visitMeasure', value) }))} onPick={props.onMeasure} />
          </label>
        }
      />
      <p class={styles.daysLine}>{daysLine(props.figures.days, 'visits')}</p>
    </section>
  );
}

function keyText(group: string, key: string) {
  if (group === 'page') return pathOf(key);
  if (group === 'date') return dayOf(key);
  if (group === 'channel') return nameOf('channel', key);
  if (group === 'source' && key === '') return text('noVisitSource');
  return key;
}

function columnsOf(group: () => string): Column<VisitRowView>[] {
  return [
    { id: 'key', label: nameOf('visitGroup', group()), value: (row) => keyText(group(), row.key), always: true },
    { id: 'sessions', label: nameOf('visitMeasure', 'sessions'), value: (row) => row.sessions ?? null, kind: 'number' },
    { id: 'users', label: nameOf('visitMeasure', 'users'), value: (row) => row.users ?? null, kind: 'number' },
    { id: 'keyEvents', label: nameOf('visitMeasure', 'keyEvents'), value: (row) => row.keyEvents ?? null, kind: 'number' },
    { id: 'change', label: text('sessionsChange'), value: (row) => row.change?.sessions ?? null, kind: 'number', numbers: { signDisplay: 'exceptZero' } },
  ];
}

/** The columns of the measures the sources give, so that no column stands empty. */
const givenColumns = (columns: readonly Column<VisitRowView>[], given: readonly string[]) =>
  columns.filter((column) => !measures.some((measure) => measure === column.id) || given.includes(column.id));

/** The change of an engine's sessions in a few words, when there is something to compare with. */
function changeOf(row: VisitRowView) {
  const change = row.change?.sessions;
  if (change === null || change === undefined) return undefined;
  return text('engineChange', { change: countOf(change) });
}

function enginePageColumns(): Column<EnginePageView>[] {
  return [
    { id: 'page', label: text('landingPage'), value: (row) => pathOf(row.key), always: true },
    { id: 'engine', label: text('engine'), value: (row) => nameOf('engine', row.engine), kind: 'choice' },
    { id: 'sessions', label: nameOf('visitMeasure', 'sessions'), value: (row) => row.sessions ?? null, kind: 'number' },
    { id: 'change', label: text('sessionsChange'), value: (row) => row.change?.sessions ?? null, kind: 'number', numbers: { signDisplay: 'exceptZero' } },
  ];
}

/** The visits whose source is an answer engine: each engine against the days before, and the pages they land on. */
function AnswerEngines(props: { found: AnswerEngineVisitsView }) {
  return (
    <Show when={props.found.canTell} fallback={<p class={styles.muted}>{props.found.message ?? text('enginesCannotTell')}</p>}>
      <div class={styles.page}>
        <BarList
          level={3}
          title={text('enginesByEngine')}
          note={text('enginesNote', { sessions: countOf(props.found.totals.sessions ?? 0) })}
          nameLabel={text('engine')}
          empty={text('noEngineVisits')}
          items={props.found.engines.map((row) => ({ id: row.key, label: nameOf('engine', row.key), value: row.sessions ?? 0, detail: changeOf(row) }))}
        />
        <DataTable
          label={text('enginePages')}
          fileName="answer-engine-pages"
          rows={props.found.pages}
          columns={enginePageColumns()}
          rowId={(row) => `${row.engine}|${row.key}`}
          empty={text('noEngineVisits')}
        />
      </div>
    </Show>
  );
}

/** The project's own visits: the measures over time against the days before, the rows of a group, and answer engines. */
export default function Visits(props: SectionProps) {
  const [search, setSearch] = useSearchParams<Filters>();
  const [offset, setOffset] = createSignal(0);
  const sources = readSources(() => props.project.id);
  const hasVisits = () => (sources.data()?.sources ?? []).some((source) => source.connection?.gives.includes('visits'));
  const group = () => pick(groups, search.group, 'channel');
  const columns = columnsOf(group);
  const [view, setView] = createSignal<View>({ columns: columns.map(({ id }) => id), filters: [] });
  const compared = () => {
    const compare = pick(compareChoices, search.compare, 'previous');
    return compare === 'none' ? undefined : compare;
  };
  const asked = () => {
    const sort = view().sort;
    return {
      ...rangeOf(search),
      points: pick(pointChoices, search.points, 'day'),
      compare: compared(),
      page: search.page || undefined,
      pageMatch: search.page ? pick(pageMatches, search.pageMatch, 'contains') : undefined,
      channel: search.channel || undefined,
      source: search.source || undefined,
      group: group(),
      sort: sort ? sortable[sort.column] : undefined,
      order: sort ? (sort.direction === 'ascending' ? 'asc' : 'desc') : undefined,
      limit: pageSize,
      offset: offset(),
    };
  };
  const figures = query(() => ({
    key: ['site-data', 'visits', props.project.id, asked()],
    read: (signal) => listVisits({ path: { projectId: props.project.id }, query: asked(), signal }),
    when: hasVisits(),
    keepPrevious: true,
  }));
  const engines = query(() => ({
    key: ['site-data', 'answer-engines', props.project.id, rangeOf(search), compared()],
    read: (signal) => listAnswerEngineVisits({ path: { projectId: props.project.id }, query: { ...rangeOf(search), compare: compared(), limit: enginePageSize }, signal }),
    when: hasVisits(),
    keepPrevious: true,
  }));
  function choose(changes: Filters) {
    setOffset(0);
    setSearch(Object.fromEntries(Object.entries(changes).map(([name, value]) => [name, value || undefined])));
  }
  const sourceNames = () => {
    const titles = new Map((sources.data()?.sources ?? []).map((source) => [source.pluginId, source.title]));
    return (figures.data()?.sources ?? []).map((id) => titles.get(id) ?? id).join(', ');
  };
  const against = () => (compared() === 'year' ? text('againstYear') : text('againstPrevious'));
  const measure = (found: VisitsView) => pick(measures.filter((one) => found.given.includes(one)), search.measure, 'sessions');
  return (
    <div class={styles.page}>
      <ErrorMessage error={sources.error() ?? figures.error()} />
      <Show when={sources.data()}>
        <Show when={hasVisits()} fallback={<WithoutSource base={props.base} title={text('noVisitsSource')} />}>
          <Filtering search={search} onPick={choose} />
          <Show when={figures.data()}>
            {(found) => (
              <>
                <Tiles figures={found()} against={against()} />
                <Trend
                  figures={found()}
                  measure={measure(found())}
                  step={pick(pointChoices, search.points, 'day')}
                  sources={sourceNames()}
                  updating={figures.previous()}
                  onMeasure={(chosen) => setSearch({ measure: chosen })}
                />
                <section class="panel">
                  <div class={styles.tableTop}>
                    <h2 class={styles.heading}>{text('rowsTitle')}</h2>
                    <label class={styles.inline}>
                      {text('groupBy')}
                      <NativeSelect value={group()} choices={groups.map((value) => ({ value, label: nameOf('visitGroup', value) }))} onPick={(value) => choose({ group: value })} />
                    </label>
                  </div>
                  <DataTable
                    label={text('visitRows')}
                    fileName="visits"
                    rows={found().rows}
                    columns={givenColumns(columns, found().given)}
                    rowId={(row) => row.key}
                    view={view()}
                    onView={(next) => {
                      setOffset(0);
                      setView(next);
                    }}
                    loading={figures.loading()}
                    empty={text('noRows')}
                    paging={{ offset: offset(), limit: pageSize, total: found().totalRows, reading: figures.previous(), onOffset: setOffset }}
                  />
                </section>
              </>
            )}
          </Show>
          <section class="panel" aria-labelledby="engines-title">
            <h2 class={styles.heading} id="engines-title">
              {text('enginesTitle')}
            </h2>
            <ErrorMessage error={engines.error()} />
            <Show when={engines.data()}>{(found) => <AnswerEngines found={found()} />}</Show>
          </section>
        </Show>
      </Show>
    </div>
  );
}

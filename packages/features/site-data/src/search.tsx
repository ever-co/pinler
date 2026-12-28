// SPDX-License-Identifier: Apache-2.0
import type { SectionProps } from '@ever-pinler/contract-feature';
import { ForOwners } from '@ever-pinler/contract-feature/view';
import { LineChart, positions, ShareBar, StatTile, shares, type Step, type Value } from '@ever-pinler/kit-charts';
import { type Column, DataTable, type View } from '@ever-pinler/kit-table';
import { ErrorMessage, Link, NativeSelect } from '@ever-pinler/kit-ui';
import {
  listSearchPerformance,
  type MeasuresView,
  type SearchPerformanceView,
  type SearchPointView,
  type SearchRowView,
} from '@ever-pinler/runtime-api-client/api';
import { query } from '@ever-pinler/runtime-data';
import { useSearchParams } from '@solidjs/router';
import { createSignal, Show } from 'solid-js';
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
  rateOf,
  readSources,
  WithoutSource,
} from './parts.tsx';
import styles from './site-data.module.css';
import { text } from './texts/texts.ts';

const pointChoices = ['day', 'week', 'month'] as const;
const measures = ['clicks', 'impressions', 'ctr', 'position'] as const;
type Measure = (typeof measures)[number];
const groups = ['query', 'page', 'country', 'device', 'search_type', 'date'] as const;
const devices = ['desktop', 'mobile', 'tablet'];
const searchTypes = ['web', 'image', 'video', 'news', 'discover'];
const brands = ['all', 'brand', 'not_brand'] as const;
const queryMatches = ['contains', 'not_contains', 'is'] as const;
const pageMatches = ['contains', 'starts_with', 'is'] as const;
const sortable: Record<string, string> = { clicks: 'clicks', impressions: 'impressions', ctr: 'ctr', position: 'position', change: 'clicks_change' };
const pageSize = 50;

type Filters = {
  days?: string;
  from?: string;
  to?: string;
  points?: string;
  compare?: string;
  measure?: string;
  group?: string;
  query?: string;
  queryMatch?: string;
  page?: string;
  pageMatch?: string;
  country?: string;
  device?: string;
  searchType?: string;
  brand?: string;
};

function valueOf(measured: MeasuresView | null | undefined, measure: Measure): Value {
  if (!measured) return null;
  return measured[measure] ?? null;
}

/** A point no source has read anything of, which the chart hatches instead of drawing it as 0. */
const isUnread = (point: SearchPointView) => point.notRead > 0 && point.impressions === 0;

const numbersOf = (measure: Measure) => {
  if (measure === 'ctr') return shares;
  if (measure === 'position') return positions;
  return undefined;
};

function choicesOf(kind: 'device' | 'searchType' | 'brand' | 'match', values: readonly string[], every?: string) {
  const named = values.map((value) => ({ value, label: nameOf(kind, value) }));
  return every === undefined ? named : [{ value: '', label: every }, ...named];
}

function Filtering(props: { search: Filters; onPick: (changes: Filters) => void }) {
  const given = (name: keyof Filters) => props.search[name] ?? '';
  const narrowing = () => [props.search.query, props.search.page, props.search.country, props.search.device, props.search.searchType, pick(brands, props.search.brand, 'all') !== 'all'].filter(Boolean).length;
  return (
    <FilterForm
      search={props.search}
      narrowing={narrowing()}
      onPick={props.onPick}
      onApply={(read) => props.onPick({ query: read('query'), page: read('page'), country: read('country') })}
    >
      <label>
        {text('query')}
        <span class={styles.pair}>
          <NativeSelect value={pick(queryMatches, props.search.queryMatch, 'contains')} choices={choicesOf('match', queryMatches)} onPick={(value) => props.onPick({ queryMatch: value })} />
          <input name="query" type="search" value={given('query')} aria-label={text('queryText')} />
        </span>
      </label>
      <label>
        {text('page')}
        <span class={styles.pair}>
          <NativeSelect value={pick(pageMatches, props.search.pageMatch, 'contains')} choices={choicesOf('match', pageMatches)} onPick={(value) => props.onPick({ pageMatch: value })} />
          <input name="page" type="search" value={given('page')} aria-label={text('pageText')} />
        </span>
      </label>
      <label>
        {text('country')}
        <input name="country" type="search" value={given('country')} placeholder={text('countryHint')} />
      </label>
      <label>
        {text('device')}
        <NativeSelect value={given('device')} choices={choicesOf('device', devices, text('everyDevice'))} onPick={(value) => props.onPick({ device: value })} />
      </label>
      <label>
        {text('searchType')}
        <NativeSelect value={given('searchType')} choices={choicesOf('searchType', searchTypes, text('everySearchType'))} onPick={(value) => props.onPick({ searchType: value })} />
      </label>
      <label>
        {text('brand')}
        <NativeSelect value={pick(brands, props.search.brand, 'all')} choices={choicesOf('brand', brands)} onPick={(value) => props.onPick({ brand: value })} />
      </label>
    </FilterForm>
  );
}

function Tiles(props: { totals: SearchRowView; against: string }) {
  const before = () => props.totals.before ?? undefined;
  return (
    <section class="tiles" aria-label={text('totals')}>
      <StatTile label={nameOf('measure', 'clicks')} value={props.totals.clicks} before={before()?.clicks} against={props.against} />
      <StatTile label={nameOf('measure', 'impressions')} value={props.totals.impressions} before={before()?.impressions} against={props.against} />
      <StatTile label={nameOf('measure', 'ctr')} value={props.totals.ctr ?? null} before={before()?.ctr} against={props.against} change="plain" numbers={shares} />
      <StatTile
        label={nameOf('measure', 'position')}
        value={props.totals.position ?? null}
        before={before()?.position}
        against={props.against}
        change="plain"
        better="down"
        numbers={positions}
      />
    </section>
  );
}

function Trend(props: { figures: SearchPerformanceView; measure: Measure; step: Step; sources: string; updating: boolean; onMeasure: (measure: string) => void }) {
  const points = () => props.figures.points;
  const series = () => {
    const now = { id: 'now', label: text('thisPeriod'), values: points().map((point) => (isUnread(point) ? null : valueOf(point, props.measure))) };
    if (!props.figures.compareFrom) return [now];
    const before = { id: 'before', label: text('periodBefore'), values: points().map((point) => valueOf(point.before, props.measure)), tone: 'rest' as const };
    return [now, before];
  };
  const measureSelect = (
    <label class={styles.inline}>
      {text('measure')}
      <NativeSelect value={props.measure} choices={measures.map((value) => ({ value, label: nameOf('measure', value) }))} onPick={props.onMeasure} />
    </label>
  );
  return (
    <section class="panel">
      <LineChart
        level={2}
        title={text('trendTitle', { measure: nameOf('measure', props.measure), points: nameOf('points', props.step) })}
        note={text('trendNote', { from: dayOf(props.figures.from), to: dayOf(props.figures.to), sources: props.sources })}
        size="large"
        updating={props.updating}
        ranks={props.measure === 'position'}
        numbers={numbersOf(props.measure)}
        step={props.step}
        days={points().map((point) => point.key)}
        series={series()}
        actions={measureSelect}
      />
      <p class={styles.daysLine}>{daysLine(props.figures.days, 'search')}</p>
    </section>
  );
}

function Shares(props: { figures: SearchPerformanceView; base: string }) {
  return (
    <div class={styles.split}>
      <Show when={props.figures.brandSplit}>
        {(split) => (
          <section class="panel">
            <ShareBar
              level={2}
              title={text('brandTitle')}
              note={split().terms.length > 0 ? text('brandNote', { terms: split().terms.join(', ') }) : text('noBrandTerms')}
              nameLabel={text('queries')}
              parts={[
                { id: 'brand', label: text('brandQueries'), value: split().brand.clicks },
                { id: 'other', label: text('otherQueries'), value: split().notBrand.clicks, rest: true },
              ]}
              actions={
                <ForOwners>
                  <Link class="text-link" href={`${props.base}/site-data/sources#brand-terms`}>
                    {text('changeTerms')}
                  </Link>
                </ForOwners>
              }
            />
          </section>
        )}
      </Show>
      <Show when={props.figures.hiddenQueries}>
        {(hidden) => (
          <section class="panel">
            <h2 class={styles.heading}>{text('hiddenTitle')}</h2>
            <p class={styles.muted}>
              {text('hiddenNote', { clicks: countOf(hidden().clicks), share: rateOf(hidden().clicksShare), impressions: countOf(hidden().impressions) })}
            </p>
          </section>
        )}
      </Show>
    </div>
  );
}

function keyText(group: string, key: string) {
  if (group === 'page') return pathOf(key);
  if (group === 'date') return dayOf(key);
  if (group === 'device') return nameOf('device', key);
  if (group === 'search_type') return nameOf('searchType', key);
  return key;
}

function columnsOf(group: () => string): Column<SearchRowView>[] {
  return [
    { id: 'key', label: text('groupLabel', { group: nameOf('group', group()) }), value: (row) => keyText(group(), row.key), always: true },
    { id: 'clicks', label: nameOf('measure', 'clicks'), value: (row) => row.clicks, kind: 'number' },
    { id: 'impressions', label: nameOf('measure', 'impressions'), value: (row) => row.impressions, kind: 'number' },
    { id: 'ctr', label: nameOf('measure', 'ctr'), value: (row) => row.ctr ?? null, kind: 'number', numbers: shares },
    { id: 'position', label: nameOf('measure', 'position'), value: (row) => row.position ?? null, kind: 'number', numbers: positions },
    { id: 'change', label: text('clicksChange'), value: (row) => row.change?.clicks ?? null, kind: 'number', numbers: { signDisplay: 'exceptZero' } },
    { id: 'brand', label: text('brand'), value: (row) => (row.brand === null || row.brand === undefined ? '' : nameOf('brand', row.brand ? 'brand' : 'not_brand')), kind: 'choice', hidden: true },
  ];
}

/** How search went for the project: the four measures over time against the period before, and the rows of a group. */
export default function Search(props: SectionProps) {
  const [search, setSearch] = useSearchParams<Filters>();
  const [offset, setOffset] = createSignal(0);
  const group = () => pick(groups, search.group, 'query');
  const columns = columnsOf(group);
  const [view, setView] = createSignal<View>({ columns: columns.filter(({ hidden }) => !hidden).map(({ id }) => id), filters: [] });
  const sources = readSources(() => props.project.id);
  const asked = () => {
    const range = rangeOf(search);
    const compare = pick(compareChoices, search.compare, 'previous');
    const sort = view().sort;
    return {
      ...range,
      points: pick(pointChoices, search.points, 'day'),
      compare: compare === 'none' ? undefined : compare,
      query: search.query || undefined,
      queryMatch: search.query ? pick(queryMatches, search.queryMatch, 'contains') : undefined,
      page: search.page || undefined,
      pageMatch: search.page ? pick(pageMatches, search.pageMatch, 'contains') : undefined,
      country: search.country || undefined,
      device: search.device || undefined,
      searchType: search.searchType || undefined,
      brand: pick(brands, search.brand, 'all') === 'all' ? undefined : search.brand,
      group: group(),
      sort: sort ? sortable[sort.column] : undefined,
      order: sort ? (sort.direction === 'ascending' ? 'asc' : 'desc') : undefined,
      limit: pageSize,
      offset: offset(),
    };
  };
  const figures = query(() => ({
    key: ['site-data', 'search', props.project.id, asked()],
    read: (signal) => listSearchPerformance({ path: { projectId: props.project.id }, query: asked(), signal }),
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
  const against = () => (pick(compareChoices, search.compare, 'previous') === 'year' ? text('againstYear') : text('againstPrevious'));
  return (
    <div class={styles.page}>
      <ErrorMessage error={figures.error() ?? sources.error()} />
      <Filtering search={search} onPick={choose} />
      <Show when={figures.data()}>
        {(found) => (
          <Show when={found().sources.length > 0} fallback={<WithoutSource base={props.base} title={text('noSearchSource')} />}>
            <Tiles totals={found().totals} against={against()} />
            <Trend
              figures={found()}
              measure={pick(measures, search.measure, 'clicks')}
              step={pick(pointChoices, search.points, 'day')}
              sources={sourceNames()}
              updating={figures.previous()}
              onMeasure={(measure) => setSearch({ measure })}
            />
            <Shares figures={found()} base={props.base} />
            <section class="panel">
              <div class={styles.tableTop}>
                <h2 class={styles.heading}>{text('rowsTitle')}</h2>
                <label class={styles.inline}>
                  {text('groupBy')}
                  <NativeSelect value={group()} choices={groups.map((value) => ({ value, label: nameOf('group', value) }))} onPick={(value) => choose({ group: value })} />
                </label>
              </div>
              <DataTable
                label={text('rowsLabel')}
                fileName="search-performance"
                rows={found().rows}
                columns={columns}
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
          </Show>
        )}
      </Show>
    </div>
  );
}

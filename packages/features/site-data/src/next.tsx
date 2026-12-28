// SPDX-License-Identifier: Apache-2.0
import type { SectionProps } from '@ever-pinler/contract-feature';
import { createMayChange } from '@ever-pinler/contract-feature/view';
import { positions, shares } from '@ever-pinler/kit-charts';
import { type BulkAction, type Column, DataTable } from '@ever-pinler/kit-table';
import { ErrorMessage, NativeSelect, Tabs } from '@ever-pinler/kit-ui';
import {
  listSearchMovers,
  listSearchOpportunities,
  type MoverView,
  type OpportunityKindView,
  type OpportunityView,
  sendSearchOpportunities,
} from '@ever-pinler/runtime-api-client/api';
import { mutation, query } from '@ever-pinler/runtime-data';
import { useSearchParams } from '@solidjs/router';
import { For, Show } from 'solid-js';
import { dayOf, nameOf, pathOf, readSources, WithoutSource } from './parts.tsx';
import styles from './site-data.module.css';
import { text } from './texts/texts.ts';

const moverGroups = ['query', 'page'] as const;
const compareChoices = ['previous', 'year'] as const;
const sides = ['winners', 'losers', 'new', 'lost'] as const;
type Side = (typeof sides)[number];

/** The columns each kind of row has beside its query or page and its measures. */
const kindColumns: Record<string, readonly string[]> = {
  almost_there: ['query', 'page', 'impressions', 'position', 'gain'],
  low_click_rate: ['query', 'page', 'impressions', 'ctr', 'position', 'gain'],
  two_pages: ['query', 'pages', 'impressions', 'switches'],
  losing_clicks: ['page', 'clicksBefore', 'clicks', 'gain'],
  new_query: ['query', 'page', 'impressions', 'position'],
  decaying: ['page', 'clicks', 'periods'],
};

function opportunityColumns(): Column<OpportunityView>[] {
  return [
    { id: 'query', label: text('query'), value: (row) => row.query ?? '', always: true },
    { id: 'page', label: text('page'), value: (row) => (row.page ? pathOf(row.page) : '') },
    { id: 'pages', label: text('pagesOfQuery'), value: (row) => row.pages.map((one) => `${pathOf(one.page)} (${one.impressions})`).join(', ') },
    { id: 'clicksBefore', label: text('clicksBefore'), value: (row) => row.clicksBefore ?? null, kind: 'number' },
    { id: 'clicks', label: nameOf('measure', 'clicks'), value: (row) => row.measures.clicks, kind: 'number' },
    { id: 'impressions', label: nameOf('measure', 'impressions'), value: (row) => row.measures.impressions, kind: 'number' },
    { id: 'ctr', label: nameOf('measure', 'ctr'), value: (row) => row.measures.ctr ?? null, kind: 'number', numbers: shares },
    { id: 'position', label: nameOf('measure', 'position'), value: (row) => row.measures.position ?? null, kind: 'number', numbers: positions },
    { id: 'gain', label: text('gain'), value: (row) => row.gain ?? null, kind: 'number' },
    { id: 'switches', label: text('switches'), value: (row) => row.switches ?? null, kind: 'number' },
    { id: 'periods', label: text('periods'), value: (row) => row.periods.join(', ') },
  ];
}

function columnsFor(kind: string): Column<OpportunityView>[] {
  const wanted = kindColumns[kind] ?? ['query', 'page', 'clicks', 'impressions'];
  const all = opportunityColumns();
  const columns = wanted.map((id) => all.find((column) => column.id === id)).filter((column) => column !== undefined);
  return columns.map((column, place) => ({ ...column, always: place === 0 }));
}

const rowIdOf = (row: OpportunityView) => `${row.query ?? ''}|${row.page ?? ''}|${row.pages.map(({ page }) => page).join('|')}`;

/** Where rows can go: research's action plan takes every row, tracking and the content plan only rows with a query. */
type Target = 'actions' | 'keywords' | 'content';
const pageKinds = new Set(['losing_clicks', 'decaying']);
const targetsOf = (kind: string): Target[] => (pageKinds.has(kind) ? ['actions'] : ['actions', 'keywords', 'content']);
/** The most rows one call takes. */
const rowsPerCall = 50;

interface Sent {
  to: Target;
  count: number;
  skipped: { text: string; reason: string }[];
  withoutQuery: number;
}

/** Sends the rows in calls of 50, and adds up what became of them. */
async function sendRows(project: string, kind: string, to: Target, rows: readonly OpportunityView[]): Promise<Sent> {
  const sendable = to === 'actions' ? rows : rows.filter((row) => row.query);
  const sent: Sent = { to, count: 0, skipped: [], withoutQuery: rows.length - sendable.length };
  for (let first = 0; first < sendable.length; first += rowsPerCall) {
    const part = sendable.slice(first, first + rowsPerCall).map((row) => ({ kind, query: row.query ?? null, page: row.page ?? null }));
    const answer = await sendSearchOpportunities({ path: { projectId: project }, body: { to, rows: part } });
    sent.count += to === 'keywords' ? answer.findings.length : answer.added;
    sent.skipped.push(...answer.skipped);
  }
  return sent;
}

function SentLine(props: { sent: Sent }) {
  return (
    <div class={styles.sent} role="status">
      <p class={styles.muted}>
        {text(`sent.${props.sent.to}`, { count: props.sent.count })}
        <Show when={props.sent.withoutQuery > 0}> {text('sentWithoutQuery', { count: props.sent.withoutQuery })}</Show>
      </p>
      <Show when={props.sent.skipped.length > 0}>
        <ul class={styles.skipped}>
          <For each={props.sent.skipped}>{(skipped) => <li>{text('sentSkipped', { headline: skipped.text, reason: skipped.reason })}</li>}</For>
        </ul>
      </Show>
    </div>
  );
}

function Kind(props: { kind: OpportunityKindView; project: string }) {
  const send = mutation({
    run: (asked: { to: Target; rows: readonly OpportunityView[] }) => sendRows(props.project, props.kind.kind, asked.to, asked.rows),
  });
  const mayChange = createMayChange();
  const actions = (): BulkAction<OpportunityView>[] =>
    targetsOf(props.kind.kind).map((to) => ({ id: to, label: text(`sendTo.${to}`), run: (rows) => send.start({ to, rows }) }));
  return (
    <div class={styles.kind}>
      <p class={styles.rule}>{nameOf('rule', props.kind.kind)}</p>
      <p class={styles.advice}>
        <strong>{text('advice')}</strong> {props.kind.advice}
      </p>
      <DataTable
        label={nameOf('kind', props.kind.kind)}
        fileName={`next-${props.kind.kind}`}
        rows={props.kind.rows}
        columns={columnsFor(props.kind.kind)}
        rowId={rowIdOf}
        selectable={mayChange()}
        bulkActions={mayChange() ? actions() : []}
        empty={text('noKindRows')}
      />
      <Show when={send.answer()}>{(sent) => <SentLine sent={sent()} />}</Show>
      <ErrorMessage error={send.error()} />
      <Show when={props.kind.total > props.kind.rows.length}>
        <p class={styles.muted}>{text('kindMore', { shown: props.kind.rows.length, total: props.kind.total })}</p>
      </Show>
    </div>
  );
}

type MoverRow = MoverView & { side: Side };

function moverColumns(group: string): Column<MoverRow>[] {
  return [
    { id: 'key', label: nameOf('group', group), value: (row) => (group === 'page' ? pathOf(row.key) : row.key), always: true },
    { id: 'side', label: text('side'), value: (row) => nameOf('side', row.side), kind: 'choice' },
    { id: 'before', label: text('clicksBefore'), value: (row) => row.before.clicks, kind: 'number' },
    { id: 'after', label: nameOf('measure', 'clicks'), value: (row) => row.after.clicks, kind: 'number' },
    { id: 'change', label: text('clicksChange'), value: (row) => row.clicksChange, kind: 'number', numbers: { signDisplay: 'exceptZero' } },
    { id: 'positionBefore', label: text('positionBefore'), value: (row) => row.before.position ?? null, kind: 'number', numbers: positions, hidden: true },
    { id: 'position', label: nameOf('measure', 'position'), value: (row) => row.after.position ?? null, kind: 'number', numbers: positions },
    { id: 'reason', label: text('likelyReason'), value: (row) => nameOf('reason', row.reason), kind: 'choice' },
    { id: 'topPage', label: text('topPage'), value: (row) => (row.topPage ? pathOf(row.topPage) : ''), hidden: group === 'page' },
  ];
}

function Movers(props: { project: string }) {
  const [search, setSearch] = useSearchParams<{ moversBy?: string; moversAgainst?: string }>();
  const group = () => moverGroups.find((one) => one === search.moversBy) ?? 'query';
  const compare = () => compareChoices.find((one) => one === search.moversAgainst) ?? 'previous';
  const movers = query(() => ({
    key: ['site-data', 'movers', props.project, group(), compare()],
    read: (signal) => listSearchMovers({ path: { projectId: props.project }, query: { group: group(), compare: compare() }, signal }),
    keepPrevious: true,
  }));
  const rows = (): MoverRow[] => {
    const found = movers.data();
    if (!found) return [];
    return sides.flatMap((side) => found[side].map((row) => ({ ...row, side })));
  };
  return (
    <div class={styles.kind}>
      <p class={styles.rule}>{text('moversRule')}</p>
      <div class={styles.tableTop}>
        <Show when={movers.data()}>{(found) => <p class={styles.muted}>{text('moversNote', { from: dayOf(found().from), to: dayOf(found().to), compareFrom: dayOf(found().compareFrom), compareTo: dayOf(found().compareTo) })}</p>}</Show>
        <div class={styles.buttons}>
          <label class={styles.inline}>
            {text('groupBy')}
            <NativeSelect value={group()} choices={moverGroups.map((value) => ({ value, label: nameOf('group', value) }))} onPick={(value) => setSearch({ moversBy: value })} />
          </label>
          <label class={styles.inline}>
            {text('compare')}
            <NativeSelect value={compare()} choices={compareChoices.map((value) => ({ value, label: nameOf('compare', value) }))} onPick={(value) => setSearch({ moversAgainst: value })} />
          </label>
        </div>
      </div>
      <ErrorMessage error={movers.error()} />
      <DataTable label={text('moversTitle')} fileName="movers" rows={rows()} columns={moverColumns(group())} rowId={(row) => `${row.side}|${row.key}`} loading={movers.loading()} empty={text('noMovers')} />
    </div>
  );
}

/** What moved, and what to do next: one tab for the winners and losers, and one for each kind of opportunity. */
export default function Next(props: SectionProps) {
  const sources = readSources(() => props.project.id);
  const opportunities = query(() => ({
    key: ['site-data', 'opportunities', props.project.id],
    read: (signal) => listSearchOpportunities({ path: { projectId: props.project.id }, signal }),
  }));
  const hasSearch = () => (sources.data()?.sources ?? []).some((source) => source.connection?.gives.includes('search'));
  const tabs = () => {
    const kinds = opportunities.data()?.kinds ?? [];
    const kindTabs = kinds.map((kind) => ({ id: kind.kind, label: text('kindTab', { kind: nameOf('kind', kind.kind), count: kind.total }), content: () => <Kind kind={kind} project={props.project.id} /> }));
    return [{ id: 'movers', label: text('moversTitle'), content: () => <Movers project={props.project.id} /> }, ...kindTabs];
  };
  return (
    <div class={styles.page}>
      <ErrorMessage error={sources.error() ?? opportunities.error()} />
      <Show when={sources.data()}>
        <Show when={hasSearch()} fallback={<WithoutSource base={props.base} title={text('noSearchSource')} />}>
          <Show when={opportunities.data()}>
            {(found) => (
              <>
                <p class={styles.muted}>
                  {text('nextNote', { from: dayOf(found().from), to: dayOf(found().to) })} {nameOf('curve', found().curve)}
                </p>
                <Tabs label={text('nextTabs')} tabs={tabs()} />
              </>
            )}
          </Show>
        </Show>
      </Show>
    </div>
  );
}

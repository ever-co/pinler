// SPDX-License-Identifier: Apache-2.0
import type { ReportSettings, SectionProps } from '@ever-pinler/contract-feature';
import { Slot, useFrame } from '@ever-pinler/contract-feature/view';
import { type Column, DataTable } from '@ever-pinler/kit-table';
import { ErrorMessage, Link } from '@ever-pinler/kit-ui';
import { type AuditSummary, listAuditHistory } from '@ever-pinler/runtime-api-client/audits';
import { query } from '@ever-pinler/runtime-data';
import { useSearchParams } from '@solidjs/router';
import { createSignal, createUniqueId, For, Show } from 'solid-js';
import styles from './audits.module.css';
import { AuditChanges } from './changes.tsx';
import { type AuditDates, DateFilter } from './dates.tsx';
import { momentOf, nameOf, pressed, RunState, shortId } from './parts.tsx';
import { text } from './texts/texts.ts';

const pageSize = 10;

type Filters = {
  from?: string;
  to?: string;
  baseline?: string;
  current?: string;
  view?: string;
};

type Side = 'baseline' | 'current';

/** What makes two audits comparable: the same start, the same way of finding pages, the same limits. */
const scopeOf = (audit: AuditSummary) => JSON.stringify(audit.scope);

/** The address of the campaign of an audit, with the dates the history shows. */
export function campaignHref(base: string, anchor: string, dates: AuditDates) {
  const search = new URLSearchParams();
  if (dates.from) search.set('from', dates.from);
  if (dates.to) search.set('to', dates.to);
  const after = search.size > 0 ? `?${search.toString()}` : '';
  return `${base}/audit-history/campaign/${encodeURIComponent(anchor)}${after}`;
}

/** An audit as a link to its summary, with its date, its time and the start of its id. */
export function AuditLink(props: { base: string; id: string; createdAt: string; class?: string }) {
  return (
    <Link class={props.class} href={`${props.base}/audit-history?crawl=${encodeURIComponent(props.id)}`}>
      {momentOf(props.createdAt)}
      <span class={styles.runId}>{shortId(props.id)}</span>
    </Link>
  );
}

function Chosen(props: { label: string; base: string; audit?: AuditSummary; id?: string }) {
  return (
    <div>
      <dt>{props.label}</dt>
      <dd>
        <Show when={props.audit} fallback={props.id ? <span class={styles.runId}>{shortId(props.id)}</span> : text('selectFromHistory')}>
          {(audit) => <AuditLink base={props.base} id={audit().id} createdAt={audit().createdAt} />}
        </Show>
      </dd>
    </div>
  );
}

/** The audits of a project by date, and the comparison of two of them. */
export default function History(props: SectionProps) {
  const [search, setSearch] = useSearchParams<Filters>();
  const [offset, setOffset] = createSignal(0);
  const [picked, setPicked] = createSignal<Record<string, AuditSummary>>({});
  const timelineId = createUniqueId();
  const compareId = createUniqueId();
  const dates = (): AuditDates => ({ from: search.from || undefined, to: search.to || undefined });
  const frame = useFrame();
  const [opened, setOpened] = createSignal<string>();
  const isFiltered = () => Boolean(search.from || search.to || search.baseline || search.current);
  /** The address names a saved view and no filter: the history waits for the filters of the view. */
  const isOpening = () => Boolean(search.view) && opened() !== search.view && !isFiltered() && frame.features().reportTools.length > 0;
  function open({ from, to, baselineId, currentId, offset: skipped }: ReportSettings) {
    if (!isFiltered()) {
      setOffset(Number(skipped ?? 0));
      setSearch({ from, to, baseline: baselineId, current: currentId }, { replace: true });
    }
    setOpened(search.view);
  }
  const settings = (): ReportSettings => {
    const chosen = { from: search.from, to: search.to, baselineId: search.baseline, currentId: search.current, offset: offset() || undefined };
    return Object.fromEntries(Object.entries(chosen).filter(([, value]) => value)) as ReportSettings;
  };
  const history = query(() => ({
    key: ['audits', 'history', props.project.id, dates(), offset()],
    read: (signal) => listAuditHistory({ path: { id: props.project.id }, query: { ...dates(), limit: pageSize, offset: offset() }, signal }),
    when: !isOpening(),
    keepPrevious: true,
  }));
  const summaryOf = (id?: string) => (id ? (history.data()?.items.find((audit) => audit.id === id) ?? picked()[id]) : undefined);
  const baseline = () => summaryOf(search.baseline);
  const current = () => summaryOf(search.current);
  const mismatch = () => {
    const [earlier, later] = [baseline(), current()];
    if (!earlier || !later) return '';
    if (earlier.createdAt >= later.createdAt) return text('baselineFirst');
    if (scopeOf(earlier) !== scopeOf(later)) return text('otherScope');
    return '';
  };
  /** The two audits to compare, as one key, so the comparison starts again at its first page for another pair. */
  const pair = () => {
    if (!search.baseline || !search.current || search.baseline === search.current || mismatch()) return undefined;
    return `${search.baseline} ${search.current}`;
  };
  function pick(side: Side, audit: AuditSummary) {
    setPicked({ ...picked(), [audit.id]: audit });
    setSearch({ [side]: audit.id });
  }
  function applyDates(next: AuditDates) {
    setOffset(0);
    setSearch({ from: next.from, to: next.to, baseline: undefined, current: undefined });
  }
  const columns: Column<AuditSummary>[] = [
    {
      id: 'audit',
      label: text('audit'),
      value: (audit) => audit.createdAt,
      always: true,
      cell: (audit) => (
        <span class={styles.scopeCell}>
          <AuditLink class="row-title" base={props.base} id={audit.id} createdAt={audit.createdAt} />
          <span class={styles.runCoverage}>
            <RunState status={audit.status} />
            <Link class="text-link" href={campaignHref(props.base, audit.id, dates())}>
              {text('viewCampaign')}
            </Link>
          </span>
        </span>
      ),
    },
    { id: 'state', label: text('status'), value: (audit) => nameOf('run', audit.status), kind: 'choice', hidden: true },
    { id: 'inspected', label: text('inspected'), value: (audit) => audit.inspected ?? null, kind: 'number' },
    { id: 'findings', label: text('findings'), value: (audit) => audit.findings ?? null, kind: 'number' },
    {
      id: 'coverage',
      label: text('coverage'),
      value: (audit) => nameOf('coverage', audit.coverage),
      kind: 'choice',
      cell: (audit) => (
        <span class={styles.scopeCell}>
          {nameOf('coverage', audit.coverage)}
          <For each={audit.reasons}>{(reason) => <span class={styles.muted}>{reason}</span>}</For>
        </span>
      ),
    },
    {
      id: 'scope',
      label: text('method'),
      value: (audit) => nameOf('method', audit.scope.discovery),
      kind: 'choice',
      hidden: true,
    },
    { id: 'start', label: text('start'), value: (audit) => audit.scope.startUrl, hidden: true, cell: (audit) => <span class={styles.address}>{audit.scope.startUrl}</span> },
    { id: 'pageLimit', label: text('pageLimit'), value: (audit) => audit.scope.pageLimit ?? null, kind: 'number', hidden: true },
    { id: 'unavailable', label: text('unavailable'), value: (audit) => audit.unavailable ?? null, kind: 'number', hidden: true },
    { id: 'remaining', label: text('remaining'), value: (audit) => audit.remaining ?? null, kind: 'number', hidden: true },
    {
      id: 'compare',
      label: text('compare'),
      value: () => '',
      cell: (audit) => (
        <Show when={audit.status === 'completed'}>
          <span class={styles.runActions}>
            <button type="button" class="text-button" aria-pressed={pressed(search.baseline === audit.id)} onClick={() => pick('baseline', audit)}>
              {text('useAsBaseline')}
            </button>
            <button type="button" class="text-button" aria-pressed={pressed(search.current === audit.id)} onClick={() => pick('current', audit)}>
              {text('useAsCurrent')}
            </button>
          </span>
        </Show>
      ),
    },
  ];
  const tools = () => (
    <Show when={!mismatch()}>
      <Slot
        name="reportTools"
        given={{ project: props.project, base: props.base, report: 'audit-history', settings: settings(), view: search.view, onOpen: open }}
      />
    </Show>
  );
  return (
    <div class={styles.page}>
      {/* A saved view stands above what it opened, so its name and what it misses are seen first. */}
      <Show when={search.view}>{tools()}</Show>
      <section class={`panel ${styles.stack}`} aria-labelledby={timelineId}>
        <div>
          <h2 id={timelineId} class={styles.heading}>
            {text('timeline')}
          </h2>
          <p class={styles.muted}>{text('timelineNote')}</p>
        </div>
        <DateFilter dates={dates()} onApply={applyDates} />
        <ErrorMessage error={history.error()} />
        <DataTable
          label={text('auditList')}
          fileName="audits"
          rows={history.data()?.items ?? []}
          columns={columns}
          rowId={(audit) => audit.id}
          loading={history.loading()}
          empty={text('noAudits')}
          paging={{ offset: offset(), limit: pageSize, hasMore: history.data()?.hasMore, reading: history.previous(), onOffset: setOffset }}
        />
      </section>
      <section class={`panel ${styles.stack}`} aria-labelledby={compareId}>
        <div>
          <h2 id={compareId} class={styles.heading}>
            {text('compareTwo')}
          </h2>
          <p class={styles.muted}>{text('compareNote')}</p>
        </div>
        <dl class={`metadata ${styles.pair}`}>
          <Chosen label={text('baselineAudit')} base={props.base} audit={baseline()} id={search.baseline} />
          <Chosen label={text('currentAudit')} base={props.base} audit={current()} id={search.current} />
        </dl>
        <Show when={mismatch()}>
          <p role="status" class={styles.mismatch}>
            {mismatch()}
          </p>
        </Show>
      </section>
      <Show when={!search.view}>{tools()}</Show>
      <Show when={pair()} keyed>
        {(chosen) => {
          const [earlier = '', later = ''] = chosen.split(' ');
          return <AuditChanges base={props.base} project={props.project.id} baseline={earlier} current={later} />;
        }}
      </Show>
    </div>
  );
}

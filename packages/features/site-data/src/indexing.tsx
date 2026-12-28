// SPDX-License-Identifier: Apache-2.0
import type { SectionProps } from '@ever-pinler/contract-feature';
import { ForEditors } from '@ever-pinler/contract-feature/view';
import { StatTile } from '@ever-pinler/kit-charts';
import { type Column, DataTable } from '@ever-pinler/kit-table';
import { ErrorMessage, Link, NativeSelect, Status } from '@ever-pinler/kit-ui';
import { type IndexStateView, inspectPages, listIndexStates, type QuotaView } from '@ever-pinler/runtime-api-client/api';
import { mutation, query, useCache } from '@ever-pinler/runtime-data';
import { useSearchParams } from '@solidjs/router';
import { createSignal, Show } from 'solid-js';
import { countOf, dayOf, nameOf, pathOf, readSources, WithoutSource } from './parts.tsx';
import styles from './site-data.module.css';
import { text } from './texts/texts.ts';

const states = ['waiting', 'indexed', 'not_indexed', 'failed'] as const;
const stateColours: Record<string, string> = { indexed: 'ready', waiting: 'queued', not_indexed: 'failed', failed: 'failed' };
const pageSize = 100;
/** The most addresses one check takes. */
const mostAddresses = 100;

/** The day of a moment the server gives, `YYYY-MM-DDTHH:MM:SSZ`, as the other days of the section are shown. */
const dayOfMoment = (moment: string | null | undefined) => (moment ? dayOf(moment.slice(0, 10)) : '');

function columnsOf(): Column<IndexStateView>[] {
  return [
    { id: 'page', label: text('page'), value: (row) => pathOf(row.page), always: true },
    {
      id: 'state',
      label: text('indexState'),
      value: (row) => nameOf('indexState', row.state),
      cell: (row) => <Status status={stateColours[row.state] ?? 'queued'} label={nameOf('indexState', row.state)} />,
      kind: 'choice',
    },
    { id: 'coverage', label: text('coverage'), value: (row) => row.coverage ?? '' },
    { id: 'verdict', label: text('verdict'), value: (row) => row.verdict ?? '', kind: 'choice', hidden: true },
    {
      id: 'reason',
      label: text('indexReason'),
      value: (row) => row.reason ?? '',
      cell: (row) => <Show when={row.reason}>{(reason) => <span class={styles.reason}>{reason()}</span>}</Show>,
    },
    { id: 'lastCrawl', label: text('lastCrawl'), value: (row) => row.lastCrawlAt ?? '', cell: (row) => <>{dayOfMoment(row.lastCrawlAt)}</> },
    {
      id: 'checked',
      label: text('checkedOn'),
      value: (row) => row.checkedAt ?? row.waitsUntil ?? '',
      cell: (row) => <>{row.state === 'waiting' && row.waitsUntil ? text('waitsUntil', { day: dayOfMoment(row.waitsUntil) }) : dayOfMoment(row.checkedAt)}</>,
    },
    { id: 'askedBy', label: text('askedBy'), value: (row) => nameOf('askedBy', row.askedBy), kind: 'choice', hidden: true },
    {
      id: 'report',
      label: text('report'),
      value: (row) => row.reportLink ?? '',
      cell: (row) => (
        <Show when={row.reportLink}>
          {(link) => (
            <Link class="text-link" href={link()}>
              {text('openReport')}
            </Link>
          )}
        </Show>
      ),
      sortable: false,
    },
  ];
}

/** The checks of today: how many are left, those people and agents asked, and the part kept for them. */
function Quota(props: { quota: QuotaView }) {
  const left = () => Math.max(0, props.quota.perDay - props.quota.used);
  return (
    <section aria-label={text('quotaTitle')}>
      <div class="tiles">
        <StatTile label={text('checksLeft')} value={left()} />
        <StatTile label={text('checksByPeople')} value={props.quota.usedByPeople} />
      </div>
      <p class={styles.daysLine}>{text('quotaNote', { perDay: countOf(props.quota.perDay), kept: countOf(props.quota.keptForPeople) })}</p>
    </section>
  );
}

/** A field of addresses to check, one on each line, and what the source said about them. */
function Check(props: { project: string }) {
  const cache = useCache();
  const check = mutation({
    run: (addresses: string[]) => inspectPages({ path: { projectId: props.project }, body: { addresses } }),
    onDone: () => cache.invalidate(['site-data', 'index']),
  });
  return (
    <section class="panel" aria-labelledby="check-title">
      <h2 class={styles.heading} id="check-title">
        {text('checkTitle')}
      </h2>
      <form
        class={styles.terms}
        onSubmit={(event) => {
          event.preventDefault();
          const written = String(new FormData(event.currentTarget).get('addresses') ?? '');
          check.start(written.split('\n').map((address) => address.trim()).filter((address) => address !== ''));
        }}
      >
        <label>
          {text('checkAddresses')}
          <span class={styles.hint}>{text('checkHint', { most: mostAddresses })}</span>
          <textarea name="addresses" rows={4} />
        </label>
        <div class="actions">
          <button type="submit" disabled={check.working()}>
            {text('check')}
          </button>
        </div>
      </form>
      <Show when={check.answer()}>
        {(answer) => (
          <p class={styles.muted} role="status">
            {text('checkAsked', { count: answer().pages.length })}
            <Show when={answer().message}>{(message) => <> {message()}</>}</Show>
          </p>
        )}
      </Show>
      <ErrorMessage error={check.error()} />
    </section>
  );
}

/** What the index of the source says about the pages of the site, a field to check more, and today's checks. */
export default function Indexing(props: SectionProps) {
  const [search, setSearch] = useSearchParams<{ state?: string }>();
  const [offset, setOffset] = createSignal(0);
  const sources = readSources(() => props.project.id);
  const hasIndex = () => (sources.data()?.sources ?? []).some((source) => source.connection?.gives.includes('index'));
  const state = () => states.find((one) => one === search.state);
  const found = query(() => ({
    key: ['site-data', 'index', props.project.id, state(), offset()],
    read: (signal) => listIndexStates({ path: { projectId: props.project.id }, query: { state: state(), limit: pageSize, offset: offset() }, signal }),
    when: hasIndex(),
    keepPrevious: true,
    poll: (data) => (data?.states.some((row) => row.state === 'waiting' && !row.waitsUntil) ? 3000 : false),
  }));
  const columns = columnsOf();
  return (
    <div class={styles.page}>
      <ErrorMessage error={sources.error() ?? found.error()} />
      <Show when={sources.data()}>
        <Show when={hasIndex()} fallback={<WithoutSource base={props.base} title={text('noIndexSource')} />}>
          <Show when={found.data()}>{(answer) => <Quota quota={answer().quota} />}</Show>
          <ForEditors>
            <Check project={props.project.id} />
          </ForEditors>
          <section class="panel">
            <div class={styles.tableTop}>
              <h2 class={styles.heading}>{text('indexTitle')}</h2>
              <label class={styles.inline}>
                {text('indexState')}
                <NativeSelect
                  value={state() ?? ''}
                  choices={[{ value: '', label: text('everyState') }, ...states.map((value) => ({ value, label: nameOf('indexState', value) }))]}
                  onPick={(value) => {
                    setOffset(0);
                    setSearch({ state: value || undefined });
                  }}
                />
              </label>
            </div>
            <DataTable
              label={text('indexTitle')}
              fileName="index-states"
              rows={found.data()?.states ?? []}
              columns={columns}
              rowId={(row) => row.page}
              loading={found.loading()}
              empty={text('noIndexRows')}
              paging={{ offset: offset(), limit: pageSize, total: found.data()?.total, reading: found.previous(), onOffset: setOffset }}
            />
          </section>
        </Show>
      </Show>
    </div>
  );
}

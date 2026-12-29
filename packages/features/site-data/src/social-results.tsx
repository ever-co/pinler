// SPDX-License-Identifier: Apache-2.0
import { daysOf, HeatGrid, LineChart, StatTile, valuesOn } from '@ever-pinler/kit-charts';
import { type Column, DataTable } from '@ever-pinler/kit-table';
import { downloadFile, NativeSelect, toCsv } from '@ever-pinler/kit-ui';
import type { SocialAccount, SocialGroup, SocialMetrics, SocialNetwork, SocialPost, SocialReport } from '@ever-pinler/runtime-api-client/api';
import { displayTime, safeUrl } from '@ever-pinler/runtime-strings';
import { createMemo, createSignal, For, Show } from 'solid-js';
import { dayOf, pick } from './parts.tsx';
import styles from './site-data.module.css';
import { accountName, accountRows, calendar, historyRows, networkName, postRows, ranked, rankings, type Rows } from './social-data.ts';
import { text } from './texts/texts.ts';

const percent = { style: 'percent', maximumFractionDigits: 2 } as const;
const share = (value?: number | null) => value == null ? null : value / 100;
const signed = { signDisplay: 'exceptZero' } as const;

export function Highlights(props: { row: SocialAccount | SocialGroup; days: number }) {
  const current = () => props.row.metrics;
  const previous = () => props.row.previous;
  const before = () => text('socialAgainst', { count: props.days });
  return (
    <section aria-label={text('socialReport')}>
      <Show when={'label' in props.row}><h2 class={styles.heading}>{text('socialOurs')}</h2></Show>
      <div class="tiles">
        <StatTile label={text('socialFollowers')} value={current().followers} before={previous().followers} against={before()} change="plain" />
        <StatTile label={text('socialPosts')} value={current().posts} before={previous().posts} against={before()} />
        <StatTile label={text('socialEngagement')} value={share(current().engagement)} numbers={percent} before={share(previous().engagement)} against={before()} change="plain" />
        <StatTile label={text('socialViews')} value={current().views} before={previous().views} against={before()} />
      </div>
      <Show when={'id' in props.row}>
        <div class="tiles">
          <StatTile label={text('socialGrowth')} value={current().growth} numbers={signed} />
          <StatTile label={text('socialViewsPerPost')} value={current().viewsPerPost} numbers={{ maximumFractionDigits: 1 }} />
          <Show when={'network' in props.row && props.row.network === 'x'}>
            <StatTile label={text('socialReplies')} value={current().replies} />
          </Show>
        </div>
        <p class={styles.daysLine}>{text('socialNotes')}</p>
      </Show>
    </section>
  );
}

interface Comparison {
  id: string;
  label: string;
  account?: SocialAccount;
  metrics: SocialMetrics;
}

type Group = 'accounts' | 'brands' | 'platforms';

function rowsOf(report: SocialReport, group: Group, before: boolean): Comparison[] {
  const figures = (row: SocialGroup | SocialAccount) => before ? row.previous : row.metrics;
  if (group === 'accounts') return report.accounts.map((account) => ({
    id: account.id, label: accountName(report.networks, account), account, metrics: figures(account),
  }));
  return report[group].map((row) => ({
    id: JSON.stringify([row.label, row.competitor]),
    label: group === 'platforms' ? networkName(report.networks, row.label) : row.label,
    metrics: figures(row),
  }));
}

function comparisonColumns(group: Group, onPick: (id: string) => void): Column<Comparison>[] {
  const name = group === 'brands' ? text('brand') : text('socialNetwork');
  const accountColumns: Column<Comparison>[] = [
    {
      id: 'name', label: text('socialAccount'), value: (row) => row.label, always: true,
      cell: (row) => <button type="button" class="text-button" onClick={() => onPick(row.id)}>{row.label}</button>,
    },
    { id: 'brand', label: text('brand'), value: (row) => row.account?.competitor ?? text('socialOurs'), kind: 'choice' },
  ];
  const other: Column<Comparison>[] = [{ id: 'name', label: name, value: (row) => row.label, always: true }];
  const time = (row: Comparison) => {
    if (row.account?.paused) return text('socialPaused');
    if (row.account?.error) return row.account.error;
    return row.account?.lastSuccess ? displayTime(row.account.lastSuccess) : text('socialWaiting');
  };
  return [
    ...(group === 'accounts' ? accountColumns : other),
    { id: 'followers', label: text('socialFollowers'), value: (row) => row.metrics.followers, kind: 'number' },
    { id: 'growth', label: text('socialGrowth'), value: (row) => row.metrics.growth, kind: 'number', numbers: signed },
    { id: 'posts', label: text('socialPosts'), value: (row) => row.metrics.posts, kind: 'number' },
    { id: 'replies', label: text('socialReplies'), value: (row) => row.metrics.replies, kind: 'number' },
    { id: 'engagement', label: text('socialEngagement'), value: (row) => share(row.metrics.engagement), kind: 'number', numbers: percent },
    { id: 'viewsPerPost', label: text('socialViewsPerPost'), value: (row) => row.metrics.viewsPerPost, kind: 'number', numbers: { maximumFractionDigits: 1 } },
    { id: 'views', label: text('socialViews'), value: (row) => row.metrics.views, kind: 'number', hidden: true },
    { id: 'likes', label: text('socialLikes'), value: (row) => row.metrics.likes, kind: 'number', hidden: true },
    { id: 'comments', label: text('socialComments'), value: (row) => row.metrics.comments, kind: 'number', hidden: true },
    { id: 'shares', label: text('socialShares'), value: (row) => row.metrics.shares, kind: 'number', hidden: true },
    ...(group === 'accounts' ? [{ id: 'last', label: text('socialStatus'), value: time }] : []),
  ];
}

export function Compare(props: { report: SocialReport; days: number; onPick: (id: string) => void }) {
  const [group, setGroup] = createSignal<Group>('accounts');
  const [before, setBefore] = createSignal(false);
  return (
    <section class="panel">
      <div class={styles.tableTop}>
        <h2 class={styles.heading}>{text('socialCompare')}</h2>
        <div class={styles.buttons}>
          <label class={styles.inline}>{text('groupBy')}
            <NativeSelect value={group()} choices={[
              { value: 'accounts', label: text('socialCompareAccounts') },
              { value: 'brands', label: text('socialCompareBrands') },
              { value: 'platforms', label: text('socialCompareNetworks') },
            ]} onPick={(value) => setGroup(pick(['accounts', 'brands', 'platforms'] as const, value, 'accounts'))} />
          </label>
          <label class={styles.inline}>{text('socialPeriod')}
            <NativeSelect value={before() ? 'before' : 'now'} onPick={(value) => setBefore(value === 'before')} choices={[
              { value: 'now', label: text('socialDays', { count: props.days }) },
              { value: 'before', label: text('socialBefore', { count: props.days }) },
            ]} />
          </label>
        </div>
      </div>
      <Show keyed when={group()}>
        {(selected) => (
          <DataTable label={text('socialCompare')} rows={rowsOf(props.report, selected, before())} columns={comparisonColumns(selected, props.onPick)}
            rowId={(row) => row.id} fileName={`social-${selected}`} empty={text('noRows')} />
        )}
      </Show>
      <p class={styles.daysLine}>{text('socialNotes')}</p>
    </section>
  );
}

interface ChartProps {
  rows: Rows;
  networks: SocialNetwork[];
  from: string;
  to: string;
}

export function Trends(props: ChartProps) {
  const days = createMemo(() => daysOf({ from: props.from, to: props.to }));
  const withData = createMemo(() => {
    const ids = new Set(props.rows.history.filter((day) => day.followers != null).map((day) => day.profileId));
    return props.rows.accounts.filter((account) => ids.has(account.id)).toSorted((a, b) => (b.metrics.followers ?? 0) - (a.metrics.followers ?? 0));
  });
  const series = createMemo(() => withData().slice(0, 6).map((account) => ({
    id: account.id, label: accountName(props.networks, account),
    values: valuesOn(days(), props.rows.history.filter((row) => row.profileId === account.id), (row) => row.day, (row) => row.followers),
  })));
  const [brand, setBrand] = createSignal('');
  const [replies, setReplies] = createSignal(false);
  const brands = createMemo(() => [...new Set(props.rows.accounts.map((a) => a.competitor ?? null))]);
  const chosen = () => brands().find((name) => JSON.stringify(name) === brand());
  const selected = createMemo(() => props.rows.accounts.filter((a) => chosen() === undefined || (a.competitor ?? null) === chosen()));
  const hasX = () => selected().some((a) => a.network === 'x');
  const metric = () => replies() && hasX() ? 'replies' : 'posts';
  const activity = createMemo(() => {
    const accounts = selected().filter((a) => metric() === 'posts' || a.network === 'x');
    const ids = new Set(accounts.map((a) => a.id));
    return props.rows.activity.filter((row) => ids.has(row.profileId) && row[metric()] != null);
  });
  const grid = createMemo(() => calendar(props.from, props.to, activity(), metric()));
  return (
    <div class={styles.trends}>
      <section class="panel">
        <LineChart level={2} title={text('socialTrend')} close days={days()} series={series()} empty={text('socialNoHistory')}
          note={text('socialReportDate', { from: dayOf(props.from), to: dayOf(props.to) })} />
        <Show when={withData().length > 6}><p class={styles.daysLine}>{text('socialTopAccounts')}</p></Show>
      </section>
      <section class="panel">
        <div class={styles.buttons}>
          <Show when={brands().length > 1}>
            <label class={styles.inline}>{text('brand')}
              <NativeSelect value={chosen() === undefined ? '' : brand()} onPick={setBrand} choices={[
                { value: '', label: text('socialAllBrands') },
                ...brands().map((name) => ({ value: JSON.stringify(name), label: name ?? text('socialOurs') })),
              ]} />
            </label>
          </Show>
          <Show when={hasX()}>
            <label class={styles.inline}>{text('socialTimeline')}
              <NativeSelect value={metric()} onPick={(value) => setReplies(value === 'replies')} choices={[
                { value: 'posts', label: text('socialPosts') }, { value: 'replies', label: text('socialReplies') },
              ]} />
            </label>
          </Show>
        </div>
        <div class={styles.calendar} data-wide={grid().columns.length > 6 ? '' : undefined}>
          <HeatGrid level={2} title={text('socialActivity')} note={text('socialCalendarNote')} unit={text(metric() === 'posts' ? 'socialPostUnit' : 'socialActivityUnit')}
            rows={grid().rows} columns={grid().columns} values={activity().length ? grid().values : []} empty={text('socialNoDailyCounts')} />
        </div>
      </section>
    </div>
  );
}

function postColumns(names: Map<string, string>): Column<SocialPost>[] {
  const title = (row: SocialPost) => row.text || text('socialOpenPost');
  return [
    {
      id: 'post', label: text('socialPost'), value: (row) => row.text, always: true,
      cell: (row) => (
        <Show when={safeUrl(row.url)} fallback={<span class={styles.snippet}>{title(row)}</span>}>
          {(url) => <a class={`text-link ${styles.snippet}`} title={title(row)} href={url()} target="_blank" rel="noopener noreferrer">{title(row)}</a>}
        </Show>
      ),
    },
    { id: 'account', label: text('socialAccount'), value: (row) => names.get(row.profileId), kind: 'choice' },
    { id: 'published', label: text('socialPublished'), value: (row) => row.published, cell: (row) => dayOf(row.published.slice(0, 10)) },
    { id: 'views', label: text('socialViews'), value: (row) => row.views, kind: 'number' },
    { id: 'likes', label: text('socialLikes'), value: (row) => row.likes, kind: 'number' },
    { id: 'comments', label: text('socialComments'), value: (row) => row.comments, kind: 'number' },
    { id: 'shares', label: text('socialShares'), value: (row) => row.shares, kind: 'number' },
    { id: 'engagement', label: text('socialEngagement'), value: (row) => share(row.engagement), kind: 'number', numbers: percent },
  ];
}

export function Posts(props: { rows: Rows; networks: SocialNetwork[] }) {
  const [ranking, setRanking] = createSignal<(typeof rankings)[number]>('latest');
  const names = createMemo(() => new Map(props.rows.accounts.map((a) => [a.id, accountName(props.networks, a)])));
  const posts = createMemo(() => ranked(props.rows.posts, ranking()));
  return (
    <section class="panel">
      <div class={styles.tableTop}>
        <h2 class={styles.heading}>{text('socialPosts')}</h2>
        <label class={styles.inline}>{text('socialRanking')}
          <NativeSelect value={ranking()} choices={[
            { value: 'latest', label: text('socialLatest') }, { value: 'views', label: text('socialTopViews') },
            { value: 'engagement', label: text('socialTopEngagement') }, { value: 'likes', label: text('socialTopLikes') },
          ]} onPick={(value) => setRanking(pick(rankings, value, 'latest'))} />
        </label>
      </div>
      <Show keyed when={ranking()}>
        {(by) => <DataTable label={text('socialPosts')} fileName={`social-posts-${by}`} rows={posts()} columns={postColumns(names())}
          rowId={(row) => `${row.profileId}:${row.id}`} empty={text('socialNoActivity')} />}
      </Show>
      <p class={styles.daysLine}>{text('socialLatestNumbers')}</p>
    </section>
  );
}

export function Downloads(props: { rows: Rows; from: string; to: string }) {
  const files = [
    { name: 'accounts', label: text('socialAccounts'), read: accountRows },
    { name: 'days', label: text('socialHistory'), read: historyRows },
    { name: 'posts', label: text('socialPosts'), read: postRows },
  ];
  const json = () => JSON.stringify({ from: props.from, to: props.to, ...props.rows }, null, 2);
  return (
    <section class={`panel ${styles.setting}`}>
      <h2 class={styles.heading}>{text('socialDownload')}</h2>
      <p class={styles.small}>{text('socialSelected')}</p>
      <div class={styles.buttons}>
        <For each={files}>
          {(file) => (
            <button type="button" onClick={() => downloadFile(`social-${file.name}.csv`, toCsv(file.read(props.rows)), 'text/csv;charset=utf-8')}>
              {text('socialCsv', { kind: file.label })}
            </button>
          )}
        </For>
        <button type="button" onClick={() => downloadFile('social-report.json', json(), 'application/json')}>{text('socialJson')}</button>
      </div>
    </section>
  );
}

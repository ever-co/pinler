// SPDX-License-Identifier: Apache-2.0
import type { SectionProps } from '@ever-pinler/contract-feature';
import { createMayChange } from '@ever-pinler/contract-feature/view';
import { ErrorMessage, LoadingRows, NativeSelect } from '@ever-pinler/kit-ui';
import { getSocialReport, type SocialAccount, type SocialReport } from '@ever-pinler/runtime-api-client/api';
import { query } from '@ever-pinler/runtime-data';
import { useSearchParams } from '@solidjs/router';
import { createMemo, createSignal, Show } from 'solid-js';
import { pick } from './parts.tsx';
import styles from './site-data.module.css';
import { EditAccount, Profile, Setup } from './social-accounts.tsx';
import { accountName, periods, selectedRows } from './social-data.ts';
import { Compare, Downloads, Highlights, Posts, Trends } from './social-results.tsx';
import { text } from './texts/texts.ts';

type Filters = {
  days?: string;
  network?: string;
  account?: string;
};

function FiltersBar(props: {
  report: SocialReport;
  search: Filters;
  days: string;
  onPick: (changes: Filters) => void;
  onReload: () => void;
  reading: boolean;
}) {
  return (
    <div class={styles.filters} role="search" aria-label={text('filters')}>
      <label>{text('period')}
        <NativeSelect value={props.days} choices={periods.map((value) => ({ value, label: text('socialDays', { count: value }) }))}
          onPick={(days) => props.onPick({ days })} />
      </label>
      <label>{text('socialNetwork')}
        <NativeSelect value={props.search.network ?? ''} choices={[
          { value: '', label: text('socialAllNetworks') },
          ...props.report.networks.map((row) => ({ value: row.network, label: row.title })),
        ]} onPick={(network) => props.onPick({ network: network || undefined, account: undefined })} />
      </label>
      <label class={styles.accountFilter}>{text('socialAccount')}
        <NativeSelect value={props.search.account ?? ''} choices={[
          { value: '', label: text('socialAllAccounts') },
          ...props.report.accounts.map((account) => ({ value: account.id, label: accountName(props.report.networks, account) })),
        ]} onPick={(account) => props.onPick({ account: account || undefined })} />
      </label>
      <button type="button" class="text-button" disabled={props.reading} onClick={props.onReload}>{text('socialReload')}</button>
    </div>
  );
}

export default function Social(props: SectionProps) {
  const [search, setSearch] = useSearchParams<Filters>();
  const [editing, setEditing] = createSignal<{ account?: SocialAccount }>();
  const isOwner = createMayChange('owner');
  const days = () => pick(periods, search.days, '30');
  const parameters = () => ({ days: Number(days()), network: search.network || undefined });
  const results = query(() => ({
    key: ['site-data', 'social', props.project.id, parameters()],
    read: (signal) => getSocialReport({ path: { projectId: props.project.id }, query: parameters(), signal }),
    poll: (report) => {
      if (!report?.connected || !report.dailyLimitMicros) return false;
      const waiting = report.accounts.some((row) => !row.lastSuccess && !row.error && !row.paused);
      return waiting ? 10_000 : 60_000;
    },
  }));
  const manage = () => isOwner() && Boolean(results.data()?.canManage);
  const account = () => results.data()?.accounts.find((row) => row.id === search.account);
  const highlights = () => account() ?? results.data()?.brands.find((row) => !row.competitor);
  return (
    <div class={styles.page}>
      <ErrorMessage error={results.error()} />
      <Show when={results.failed() && search.network}>
        <div><button type="button" onClick={() => setSearch({ network: undefined, account: undefined })}>{text('socialAllNetworks')}</button></div>
      </Show>
      <Show when={results.pending()}><LoadingRows label={text('socialLoading')} /></Show>
      <Show when={results.data()}>
        {(data) => {
          const rows = createMemo(() => selectedRows(data(), account()?.id));
          return (
            <>
              <div class={styles.socialHead}>
                <p class={styles.muted}>{text('socialIntro')}</p>
                <Show when={manage()}>
                  <button type="button" class="primary" onClick={() => setEditing({})}>{text('socialAdd')}</button>
                </Show>
              </div>
              <Setup project={props.project.id} report={data()} canManage={manage()} />
              <Show when={data().accounts.length > 0 || search.network || search.account}>
                <FiltersBar report={data()} search={search} days={days()} onPick={setSearch} onReload={results.readAgain} reading={results.reading()} />
                <Show when={data().accounts.length > 0 && (!search.account || account())} fallback={
                  <div class={styles.buttons}>
                    <p class={styles.muted}>{text('socialNoResults')}</p>
                    <button type="button" onClick={() => setSearch({ account: undefined, network: undefined })}>{text('socialAllAccounts')}</button>
                  </div>
                }>
                  <Show when={account()}>
                    {(selected) => <Profile project={props.project.id} report={data()} canManage={manage()} account={selected()}
                      onEdit={() => setEditing({ account: selected() })} onStop={() => setSearch({ account: undefined })} />}
                  </Show>
                  <Show when={highlights()}>{(row) => <Highlights row={row()} days={Number(days())} />}</Show>
                  <Show when={!account()}>
                    <Compare report={data()} days={Number(days())} onPick={(id) => setSearch({ account: id })} />
                  </Show>
                  <Trends networks={data().networks} rows={rows()} from={data().from} to={data().to} />
                  <Posts rows={rows()} networks={data().networks} />
                  <Downloads rows={rows()} from={data().from} to={data().to} />
                </Show>
              </Show>
              <Show when={manage() && editing()}>
                {(edit) => <EditAccount initial={edit().account} project={props.project.id} domain={props.project.domain} report={data()}
                  canManage={manage()} onClose={() => setEditing(undefined)} onSelect={(id) => setSearch({ account: id || undefined, network: undefined })} />}
              </Show>
            </>
          );
        }}
      </Show>
    </div>
  );
}

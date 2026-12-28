'use client';

import { useState } from 'react';
import { useRouter } from 'next/navigation';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { research } from '../lib/client';
import { ErrorMessage, ProjectLink } from './shared';
import styles from './evidence.module.css';

interface Options {
  keyword: string;
  market: string;
  language: string;
  locationCode: number | null;
  providers: { id: string; name: string; devices: string[] }[];
}
export function KeywordRankWatch({ projectId, runId, index }: { projectId: string; runId: string; index: number }) {
  const base = '/projects/' + projectId;
  const path = 'projects/' + projectId + '/runs/' + runId + '/observations/' + index + '/rank-watch';
  const options = useQuery({
    queryKey: ['keyword-rank-watch', projectId, runId, index],
    queryFn: ({ signal }) => research<Options>(path, 'GET', undefined, undefined, signal),
    retry: false
  });
  const [providerId, setProviderId] = useState('');
  const [device, setDevice] = useState('');
  const selected = options.data?.providers.find(provider => provider.id === providerId);
  const client = useQueryClient();
  const router = useRouter();
  const save = useMutation({
    mutationFn: () => research<{ id: string }>(path, 'POST', { providerId, ...(device ? { device } : {}) }),
    onError: () => { void options.refetch(); },
    onSuccess: (item) => {
      void client.invalidateQueries({ queryKey: ['watchlist', projectId] });
      router.push(base + '/watchlist#watch-' + item.id);
    }
  });
  if (options.isPending) return <p role="status">Checking available rank providers…</p>;
  if (options.error) return <ErrorMessage error={options.error} />;
  const draft = options.data;
  return (
    <form className={styles.rankWatch} aria-label={'Rank watch for ' + draft.keyword}
      onSubmit={event => { event.preventDefault(); if (selected && !save.isPending) save.mutate(); }}>
      <p><strong>Rank watch</strong> · {draft.market} · {draft.language}
        {draft.locationCode !== null && <> · Location code {draft.locationCode}</>}
      </p>
      {draft.providers.length ? <>
        <div className="form-row">
          <label>Rank provider
            <select required value={providerId} disabled={save.isPending} onChange={event => {
              setProviderId(event.target.value); setDevice(''); save.reset();
            }}>
              <option value="">Select a provider</option>
              {draft.providers.map(provider => <option key={provider.id} value={provider.id}>{provider.name}</option>)}
            </select>
          </label>
          {!!selected?.devices.length && <label>Rank device
            <select required value={device} disabled={save.isPending} onChange={event => setDevice(event.target.value)}>
              <option value="">Select a device</option>
              {selected.devices.map(option => <option key={option}>{option}</option>)}
            </select>
          </label>}
        </div>
        <p className="muted">Save this keyword to the Watchlist. You can run or schedule it there.</p>
        <ErrorMessage error={save.error} />
        <button className="primary" disabled={save.isPending || !selected || (!!selected.devices.length && !device)}>
          {save.isPending ? 'Saving…' : 'Save rank watch'}
        </button>
      </> : <>
        <p>No configured rank provider supports this keyword’s location.</p>
        <ProjectLink base={base} route="providers">Manage providers</ProjectLink>
      </>}
    </form>
  );
}

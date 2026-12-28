'use client';
import { useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { research } from '../lib/client';
import type { Project } from '../lib/models';
import { ErrorMessage } from './shared';
import styles from './research-packs.module.css';

interface Pack {
  id: string;
  name: string;
  description: string;
  category: 'industry' | 'locale';
  language?: string;
  market?: string;
  revision: number;
  compatible: boolean;
}
interface Preview extends Pack {
  checks: { id: string; name: string; input: Record<string, string | number>; state: 'saved' | 'different' | 'new';
    providerName: string; capability: string; ready: boolean; fieldLabels: Record<string,string> }[];
  created: number;
}

export function ResearchPacks({ project }: { project: Project }) {
  const [open, setOpen] = useState(false);
  const [selected, select] = useState('');
  const client = useQueryClient();
  const base = 'projects/' + project.id + '/packs';
  const catalog = useQuery({ queryKey: ['research-packs', project.id], enabled: open,
    queryFn: ({ signal }) => research<Pack[]>(base, 'GET', undefined, undefined, signal) });
  const packId = selected || catalog.data?.find(pack => pack.compatible)?.id || catalog.data?.[0]?.id;
  const preview = useQuery({ queryKey: ['research-pack', project.id, packId], enabled: open && !!packId,
    queryFn: ({ signal }) => research<Preview>(base + '/' + packId, 'GET', undefined, undefined, signal) });
  const save = useMutation({
    mutationFn: (pack: Preview) => research<Preview>(base + '/' + pack.id + '/apply', 'POST', { revision: pack.revision }),
    onSuccess: async result => {
      client.setQueryData(['research-pack', project.id, result.id], result);
      await client.invalidateQueries({ queryKey: ['watchlist', project.id] });
    }
  });
  const pack = preview.data;
  const missing = pack?.checks.filter(check => check.state === 'new').length ?? 0;
  return <details className={styles.packs} onToggle={event => setOpen(event.currentTarget.open)}>
    <summary>Research packs</summary>
    {open && <div className={styles.detail}>
      <label>Choose a pack<select value={packId ?? ''} disabled={save.isPending || !catalog.data?.length}
        onChange={event => { select(event.target.value); save.reset(); }}>
        {catalog.data?.map(item => <option key={item.id} value={item.id}>{item.name}</option>)}
      </select></label>
      <ErrorMessage error={catalog.error || preview.error || save.error} />
      {(catalog.isLoading || preview.isLoading) && <p role="status">Loading research packs…</p>}
      {pack && <>
        <p>{pack.description}</p>
        <p className="muted">{[pack.category === 'industry' ? 'Industry pack' : 'Locale pack', pack.market,
          pack.language, 'Revision ' + pack.revision].filter(Boolean).join(' · ')}</p>
        <ul className={styles.checks}>{pack.checks.map(check => <li key={check.id}>
          <strong>{check.name}</strong>
          <span>{check.providerName} · {check.capability} · {check.ready ? 'Ready' : 'Setup required'}</span>
          <dl>{Object.entries(check.input).map(([key, value]) => <div key={key}><dt>{check.fieldLabels[key] ?? key}</dt><dd>{value}</dd></div>)}</dl>
          {check.state !== 'new' && <small>{check.state === 'different' ? 'Your saved version is preserved' : 'On Watchlist'}</small>}
        </li>)}</ul>
        {pack.compatible ? <div>
          <button type="button" disabled={!missing || save.isPending} onClick={() => save.mutate(pack)}>
            {save.isPending ? 'Saving…' : missing ? 'Add ' + missing + (missing === 1 ? ' check' : ' checks') + ' to Watchlist' : 'All checks saved'}
          </button>
          <p className="muted">Saving checks uses no supplier credits. Run or schedule them from the Watchlist.</p>
        </div> : <p>This pack requires {[pack.market, pack.language].filter(Boolean).join(' · ')}. Your project uses {project.market} · {project.language}.</p>}
        {save.data?.id === pack.id && <p role="status">{save.data.created} {save.data.created === 1 ? 'check added' : 'checks added'} to the Watchlist.</p>}
      </>}
    </div>}
  </details>;
}

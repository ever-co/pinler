'use client';
import Link from 'next/link';
import { useState, type ReactNode } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { research } from '../lib/client';
import type { Project } from '../lib/models';
import {
  addressExample, canSendAgain, deliveryLine, publishedPath, retryWaiting, sendingSoon, type ContentDelivery, type ContentSite,
  type ContentWebhook, type CreatedWebhook, type SendAttempt,
} from '../lib/publishing';
import { CopyButton, Empty, ErrorMessage } from './shared';
import submissionStyles from './submissions.module.css';
import styles from './content.module.css';

export function useContentSite(projectId: string) {
  return useQuery({
    queryKey: ['content-site', projectId],
    queryFn: ({ signal }) => research<ContentSite>('projects/' + projectId + '/content/site', 'GET', undefined, undefined,
      signal)
  });
}

export function useSaveSite(projectId: string) {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (body: Partial<Pick<ContentSite, 'articleAddress' | 'indexNow'>>) =>
      research<ContentSite>('projects/' + projectId + '/content/site', 'PATCH', body),
    onSuccess: saved => client.setQueryData(['content-site', projectId], saved)
  });
}

function useWebhookRefresh(projectId: string) {
  const client = useQueryClient();
  return () => client.invalidateQueries({ queryKey: ['content-webhooks', projectId] });
}

// Sites read published articles from the content API, or hear about each change through a signed webhook.
export function Publishing({ project }: { project: Project }) {
  const root = 'projects/' + project.id + '/content';
  const client = useQueryClient();
  const refresh = useWebhookRefresh(project.id);
  const [created, setCreated] = useState<CreatedWebhook | null>(null);
  const webhooks = useQuery({
    queryKey: ['content-webhooks', project.id],
    queryFn: ({ signal }) => research<ContentWebhook[]>(root + '/webhooks', 'GET', undefined, undefined, signal)
  });
  const add = useMutation({
    mutationFn: (url: string) => research<CreatedWebhook>(root + '/webhooks', 'POST', { url }),
    onSuccess: async hook => {
      setCreated(hook);
      // The secret shows in the new row at once, even before the list is read again.
      const { secret: _secret, ...listed } = hook;
      client.setQueryData<ContentWebhook[]>(['content-webhooks', project.id], old => [...(old ?? []), listed]);
      await refresh();
    }
  });
  const none = webhooks.data?.length === 0;
  return (
    <section className="panel" id="publishing">
      <div className="panel-title">
        <h2>Publishing</h2>
        {webhooks.data && <span className="counter">{webhooks.data.length}</span>}
      </div>
      <p className={submissionStyles.intro}>
        A published article is what your site shows. The site reads it from{' '}
        <code className={styles.address}>{publishedPath(project.id)}</code> with a read-only{' '}
        <Link href="/account/integration-keys">integration key</Link>, or hears about each change through a webhook.
      </p>
      <ArticleAddress project={project} />
      <ErrorMessage error={webhooks.error} />
      {webhooks.isPending && <p role="status">Loading webhooks…</p>}
      {none && (
        <Empty title="No webhook yet">
          <p>Add the address on your site that should hear when an article is published or taken down.</p>
        </Empty>
      )}
      {webhooks.data?.map(hook => (
        <WebhookRow key={hook.id} project={project} hook={hook}>
          {created?.id === hook.id && <NewSecret secret={created.secret} onDone={() => setCreated(null)} />}
        </WebhookRow>
      ))}
      <details className={styles.add}>
        <summary>Add a webhook</summary>
        <form onSubmit={event => {
          event.preventDefault();
          const form = event.currentTarget;
          const url = String(new FormData(form).get('url') ?? '').trim();
          add.mutate(url, { onSuccess: () => form.reset() });
        }}>
          <label>Address on your site
            <input name="url" type="url" required maxLength={2048} placeholder="https://example.com/api/pinler" />
          </label>
          <ErrorMessage error={add.error} />
          <div className="actions">
            <button className="primary" disabled={add.isPending}>{add.isPending ? 'Adding…' : 'Add webhook'}</button>
          </div>
        </form>
      </details>
    </section>
  );
}

// Where the site shows each article. The content API, webhook events and structured data carry the address.
function ArticleAddress({ project }: { project: Project }) {
  const site = useContentSite(project.id);
  const save = useSaveSite(project.id);
  const [editing, setEditing] = useState(false);
  if (site.isPending) return <p role="status">Loading the article address…</p>;
  if (!site.data) return <ErrorMessage error={site.error} />;
  const address = site.data.articleAddress;
  const open = editing || !address;
  if (!open) {
    return (
      <dl className="metadata">
        <div>
          <dt>Articles live at</dt>
          <dd>
            <code className={styles.address}>{address}</code>{' '}
            <button className="text-button" onClick={() => setEditing(true)}>Change</button>
          </dd>
        </div>
      </dl>
    );
  }
  return (
    <form className={styles.siteForm} onSubmit={event => {
      event.preventDefault();
      const value = String(new FormData(event.currentTarget).get('articleAddress') ?? '');
      save.mutate({ articleAddress: value }, { onSuccess: () => setEditing(false) });
    }}>
      <label>Where your site shows each article <span className="optional">Put {'{slug}'} where the slug goes</span>
        <input name="articleAddress" maxLength={2048} defaultValue={address ?? ''}
          placeholder={addressExample(project.domain)} />
      </label>
      <ErrorMessage error={save.error} />
      <div className="actions">
        <button className="primary" disabled={save.isPending}>{save.isPending ? 'Saving…' : 'Save address'}</button>
        {address && <button type="button" className="text-button" onClick={() => setEditing(false)}>Cancel</button>}
      </div>
    </form>
  );
}

function NewSecret({ secret, onDone }: { secret: string; onDone: () => void }) {
  return (
    <div className={styles.detail} role="status">
      <p>
        Copy the signing secret now and store it on your site. Pinler does not show it again. Each request carries a
        Pinler-Signature header made with it.
      </p>
      <pre className={styles.preview}>{secret}</pre>
      <div className="actions">
        <CopyButton label="Copy the secret" text={secret} />
        <button className="text-button" onClick={onDone}>Done</button>
      </div>
    </div>
  );
}

function WebhookRow({ project, hook, children }: { project: Project; hook: ContentWebhook; children?: ReactNode }) {
  const path = 'projects/' + project.id + '/content/webhooks/' + hook.id;
  const refresh = useWebhookRefresh(project.id);
  const [open, setOpen] = useState(false);
  const [removing, setRemoving] = useState(false);
  const toggle = useMutation({
    mutationFn: (enabled: boolean) => research<ContentWebhook>(path, 'PATCH', { enabled }),
    onSuccess: refresh
  });
  const remove = useMutation({
    mutationFn: () => research<ContentWebhook>(path, 'DELETE'),
    onSuccess: refresh
  });
  return (
    <article className="plan-item">
      <div className={submissionStyles.row}>
        <div>
          <h3 className={styles.address}>{hook.url}</h3>
          <p className="muted">{hook.enabled ? 'On' : 'Off. Events are not sent while it is off.'}</p>
        </div>
        <div className="actions">
          <button className="text-button" aria-expanded={open} onClick={() => setOpen(!open)}>
            {open ? 'Hide deliveries' : 'Deliveries'}
          </button>
          <button className="text-button" disabled={toggle.isPending} onClick={() => toggle.mutate(!hook.enabled)}>
            {hook.enabled ? 'Turn off' : 'Turn on'}
          </button>
          {!removing && <button className="text-button" onClick={() => setRemoving(true)}>Remove</button>}
        </div>
      </div>
      {removing && (
        <div className="actions">
          <span className="muted">Pinler stops sending to this address and drops the events still waiting.</span>
          <button className="text-button" disabled={remove.isPending} onClick={() => remove.mutate()}>
            {remove.isPending ? 'Removing…' : 'Remove it'}
          </button>
          <button className="text-button" onClick={() => setRemoving(false)}>Keep it</button>
        </div>
      )}
      {children}
      <ErrorMessage error={toggle.error || remove.error} />
      {open && <Deliveries project={project} hook={hook} />}
    </article>
  );
}

function Deliveries({ project, hook }: { project: Project; hook: ContentWebhook }) {
  const content = 'projects/' + project.id + '/content/';
  return (
    <AttemptLog<ContentDelivery>
      queryKey={['content-deliveries', project.id, hook.id]}
      listPath={content + 'webhooks/' + hook.id + '/deliveries?limit=20'}
      retryPath={deliveryId => content + 'deliveries/' + deliveryId + '/retry'}
      line={deliveryLine}
      loading="Loading deliveries…"
      empty="Nothing sent yet. Publishing an article sends the first event."
    />
  );
}

type LoggedAttempt = SendAttempt & { id: string; updatedAt: string };
interface AttemptLogProps<T> {
  queryKey: string[];
  listPath: string;
  retryPath: (id: string) => string;
  line: (item: T) => string;
  link?: (item: T) => { href: string; label: string } | null;
  loading: string;
  empty: string;
}

// The log of something Pinler sends with retries. It refreshes while an attempt is about to go out.
export function AttemptLog<T extends LoggedAttempt>({ queryKey, listPath, retryPath, line, link, loading, empty }:
  AttemptLogProps<T>) {
  const client = useQueryClient();
  const items = useQuery({
    queryKey,
    queryFn: ({ signal }) => research<T[]>(listPath, 'GET', undefined, undefined, signal),
    refetchInterval: query => {
      if (sendingSoon(query.state.data)) return 3000;
      return false;
    }
  });
  const retry = useMutation({
    mutationFn: (id: string) => research<T>(retryPath(id), 'POST'),
    onSuccess: () => client.invalidateQueries({ queryKey })
  });
  if (items.isPending) return <p role="status">{loading}</p>;
  if (!items.data) return <ErrorMessage error={items.error} />;
  if (!items.data.length) return <p className="muted">{empty}</p>;
  return (
    <div className={styles.detail}>
      <ErrorMessage error={retry.error} />
      <ul className={submissionStyles.reasons}>
        {items.data.map(item => {
          const nextTry = retryWaiting(item);
          const failed = item.state === 'failed';
          const target = link?.(item) ?? null;
          return (
            <li key={item.id} className={failed ? styles.blocking : undefined}>
              {line(item)}{' '}
              {target && (
                <><a className="text-link" href={target.href} target="_blank" rel="noreferrer">{target.label}</a>{' '}</>
              )}
              {nextTry && 'Next try at ' + new Date(item.availableAt).toLocaleString() + '.'}
              {!nextTry && new Date(item.updatedAt).toLocaleString()}{' '}
              {canSendAgain(item) && (
                <button className="text-button" disabled={retry.isPending} onClick={() => retry.mutate(item.id)}>
                  Send again
                </button>
              )}
            </li>
          );
        })}
      </ul>
    </div>
  );
}

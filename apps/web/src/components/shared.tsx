'use client';
import { useState } from 'react';
import Link from 'next/link';
import { ArrowUpRight, Layers3 } from 'lucide-react';
import { ApiError } from '../lib/client';
import { safeUrl } from '../lib/models';

export function CopyButton({ label, text }: { label: string; text: string }) {
  const [copied, setCopied] = useState(false);
  return (
    <button type="button" className="text-button" onClick={async () => {
      await navigator.clipboard.writeText(text);
      setCopied(true);
    }}>
      {copied ? 'Copied' : label}
    </button>
  );
}

export function ErrorMessage({ error }: { error: unknown }) {
  if (!error) return null;
  return (
    <div className="notice error" role="alert">
      {error instanceof Error ? error.message : 'The request failed.'}{' '}
      {error instanceof ApiError && error.status === 401 && (
        <button
          className="text-button"
          onClick={async () => {
            await fetch('/api/session', { method: 'DELETE' });
            location.reload();
          }}
        >
          Reconnect
        </button>
      )}
    </div>
  );
}
export function Empty({ title, children }: { title: string; children?: React.ReactNode }) {
  return (
    <section className="empty">
      <Layers3 aria-hidden="true" />
      <h3>{title}</h3>
      {children}
    </section>
  );
}
export function Status({ status }: { status: string }) {
  return (
    <span className={'status status-' + status}>
      <span aria-hidden="true" />
      {status}
    </span>
  );
}
export function Source({ raw }: { raw?: string }) {
  const url = safeUrl(raw);
  if (!url) return null;
  return (
    <a className="source" href={url} target="_blank" rel="noopener noreferrer" title={url}>
      {new URL(url).hostname}
      <ArrowUpRight aria-hidden="true" />
    </a>
  );
}
export function ProjectLink({ base, route, children }: { base: string; route: string; children: React.ReactNode }) {
  return (
    <Link className="text-link" href={base + '/' + route}>
      {children}
    </Link>
  );
}

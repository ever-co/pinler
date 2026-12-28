'use client';

import { useEffect, useState, type ReactNode } from 'react';
import { useMutation, useQuery } from '@tanstack/react-query';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { ApiError, request, research } from '../lib/client';
import {
  invitationToken,
  roleLabels,
  roleSummaries,
  workspaceLabel,
  type InvitationPreview,
  type WorkspaceRole
} from '../lib/workspaces';
import { ProductLogo } from './product-logo';

// Kept while the person signs in, because sign-in may return them to /join without the address fragment.
const storageKey = 'pinler.invitation';

function readToken() {
  const fromAddress = invitationToken(window.location.hash);
  if (fromAddress) {
    window.localStorage.setItem(storageKey, fromAddress);
    window.history.replaceState(null, '', window.location.pathname);
    return fromAddress;
  }
  return invitationToken(window.localStorage.getItem(storageKey) ?? '');
}

function forgetToken() {
  window.localStorage.removeItem(storageKey);
}

// Moves the token out of the address before the sign-in form reads it as the place to return to.
export function InvitationKeeper({ children }: { children: ReactNode }) {
  const [ready, setReady] = useState(false);
  useEffect(() => {
    readToken();
    setReady(true);
  }, []);
  if (!ready) return null;
  return <>{children}</>;
}

function JoinShell({ children }: { children: ReactNode }) {
  return (
    <main className="login-shell">
      <div className="login-brand">
        <ProductLogo />
      </div>
      <div className="login-grid">
        <div className="login-intro">
          <span className="rule" />
          <p>Shared workspace</p>
          <h1>Join a workspace</h1>
          <p>Work on the same projects, research and content as the people who invited you.</p>
        </div>
        <section className="panel login-form" aria-labelledby="join-heading">
          {children}
        </section>
      </div>
    </main>
  );
}

function inviterName(preview: InvitationPreview) {
  const name = preview.invitedBy?.name.trim();
  if (name) return name;
  return preview.invitedBy?.email ?? 'Someone';
}

function Invitation() {
  const [token, setToken] = useState<string | null | undefined>(undefined);
  useEffect(() => setToken(readToken()), []);
  const preview = useQuery({
    queryKey: ['invitation-preview'],
    enabled: typeof token === 'string',
    queryFn: () => research<InvitationPreview>('invitations/preview', 'POST', { token })
  });
  const accept = useMutation({
    mutationFn: async () => {
      const joined = await research<{ tenant: string; role: WorkspaceRole }>('invitations/accept', 'POST', { token });
      forgetToken();
      await request('/api/workspace', 'POST', { tenant: joined.tenant });
      window.location.assign('/');
    }
  });
  const readingAddress = token === undefined;
  const readingInvitation = typeof token === 'string' && preview.isPending;
  if (readingAddress || readingInvitation) {
    return (
      <>
        <h2 id="join-heading">Invitation</h2>
        <p role="status">Reading your invitation…</p>
      </>
    );
  }
  if (token === null) {
    return (
      <>
        <h2 id="join-heading">No invitation found</h2>
        <p>Open the invitation link you received again. If it still does not work, ask the person who sent it for a new one.</p>
        <a href="/">Open your workspace</a>
      </>
    );
  }
  const refused = preview.error ?? accept.error;
  if (refused) {
    const known = refused instanceof ApiError && [404, 409].includes(refused.status);
    let reason = 'Pinler could not read this invitation. Try again in a moment.';
    if (known) {
      forgetToken();
      reason = refused.message;
    }
    return (
      <>
        <h2 id="join-heading">This invitation cannot be used</h2>
        <p role="alert">{reason}</p>
        <a href="/">Open your workspace</a>
      </>
    );
  }
  const offer = preview.data!;
  const workspace = workspaceLabel({ tenant: offer.tenant, role: offer.role, ownerName: offer.ownerName, ownerEmail: offer.ownerEmail }, false);
  let joinLabel = 'Join workspace';
  if (accept.isPending) joinLabel = 'Joining…';
  return (
    <>
      <h2 id="join-heading">{inviterName(offer)} invited you</h2>
      <div className="join-offer">
        <p>
          Join <strong>{workspace}</strong> as {roleLabels[offer.role].toLowerCase()}. {roleSummaries[offer.role]}
        </p>
        <p className="muted">
          You keep your own workspace. Switch between them from the Workspace list in the sidebar.
        </p>
        <div className="actions">
          <button type="button" className="primary" disabled={accept.isPending} onClick={() => accept.mutate()}>
            {joinLabel}
          </button>
          <a href="/" onClick={forgetToken}>
            Not now
          </a>
        </div>
      </div>
    </>
  );
}

export function JoinInvitation() {
  const [client] = useState(() => new QueryClient({ defaultOptions: { queries: { retry: false }, mutations: { retry: false } } }));
  return (
    <QueryClientProvider client={client}>
      <JoinShell>
        <Invitation />
      </JoinShell>
    </QueryClientProvider>
  );
}

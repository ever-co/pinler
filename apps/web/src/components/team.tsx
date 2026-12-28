'use client';

import { useEffect, useRef, useState, type FormEvent } from 'react';
import { useMutation, useQuery, useQueryClient, type UseQueryResult } from '@tanstack/react-query';
import { Copy } from 'lucide-react';
import { research } from '../lib/client';
import {
  invitationLink,
  peopleHeading,
  personLabel,
  roleLabels,
  roleSummaries,
  type WorkspaceInvitation,
  type WorkspaceMember,
  type WorkspaceRole
} from '../lib/workspaces';
import { useWorkspaceChoice } from './workspace-switcher';
import shared from './sign-in-settings.module.css';
import styles from './integration-keys.module.css';
import team from './team.module.css';

type IssuedInvitation = { invitation: WorkspaceInvitation; token: string };
type SharedLink = { url: string; role: WorkspaceRole; expiresAt: string };
const roles: WorkspaceRole[] = ['viewer', 'editor', 'owner'];
const statusLabels = { pending: 'Waiting', accepted: 'Used', revoked: 'Revoked', expired: 'Expired' };
const time = new Intl.DateTimeFormat('en', { dateStyle: 'medium', timeStyle: 'short', timeZone: 'UTC' });
function When({ value }: { value: string }) {
  return <time dateTime={value}>{time.format(new Date(value))} UTC</time>;
}

function LinkReveal({ shared: link, dismiss }: { shared: SharedLink; dismiss: () => void }) {
  const [feedback, setFeedback] = useState('');
  const field = useRef<HTMLInputElement>(null);
  async function copy() {
    try {
      await navigator.clipboard.writeText(link.url);
      setFeedback('Link copied.');
    } catch {
      field.current?.focus();
      field.current?.select();
      setFeedback('Copy the selected link using your browser.');
    }
  }
  return (
    <section className={'panel ' + styles.section} aria-labelledby="invitation-link">
      <h2 id="invitation-link">Send this link</h2>
      <p id="link-once">
        This is the only time Pinler shows it. Whoever opens it signed in joins as {roleLabels[link.role].toLowerCase()}, once,
        until <When value={link.expiresAt} />.
      </p>
      <label>
        Invitation link
        <input ref={field} className={styles.secret} readOnly value={link.url} aria-describedby="link-once" spellCheck={false} />
      </label>
      <div className={styles.controls}>
        <button type="button" className="primary" onClick={copy}>
          <Copy aria-hidden="true" /> Copy link
        </button>
        <button type="button" onClick={dismiss}>
          Done
        </button>
      </div>
      {feedback && <p role="status">{feedback}</p>}
    </section>
  );
}

function MemberRow({
  member,
  self,
  manage,
  busy,
  onRole,
  onRemove
}: {
  member: WorkspaceMember;
  self: boolean;
  manage: boolean;
  busy: boolean;
  onRole: (role: WorkspaceRole) => void;
  onRemove: () => void;
}) {
  const [confirm, setConfirm] = useState(false);
  const editable = manage && member.removable;
  const leaving = self && member.removable;
  const removable = editable || leaving;
  const name = personLabel(member);
  let action = 'Remove';
  let actionLabel = 'Remove ' + name;
  let warning = name + ' loses access to every project in this workspace.';
  if (leaving) {
    action = 'Leave workspace';
    actionLabel = action;
    warning = 'You lose access to every project in this workspace until someone invites you again.';
  }
  const asking = removable && !confirm;
  return (
    <li>
      <div className={styles.row}>
        <div>
          <h3>
            {name}
            {self && <span className="muted"> (you)</span>}
          </h3>
          <span className="muted">{member.email}</span>
        </div>
        <div className={team.memberControls}>
          {editable ? (
            <select
              aria-label={'Role of ' + name}
              value={member.role}
              disabled={busy}
              onChange={(event) => onRole(event.target.value as WorkspaceRole)}
            >
              {roles.map((role) => (
                <option key={role} value={role}>
                  {roleLabels[role]}
                </option>
              ))}
            </select>
          ) : (
            <span className={team.role}>{roleLabels[member.role]}</span>
          )}
          {asking && (
            <button type="button" disabled={busy} aria-label={actionLabel} onClick={() => setConfirm(true)}>
              {action}
            </button>
          )}
        </div>
      </div>
      {confirm && (
        <div className={styles.confirm}>
          <p>{warning}</p>
          <div className={styles.controls}>
            <button type="button" disabled={busy} onClick={onRemove}>
              {'Confirm: ' + action.toLowerCase()}
            </button>
            <button type="button" onClick={() => setConfirm(false)}>
              Cancel
            </button>
          </div>
        </div>
      )}
    </li>
  );
}

export function Team() {
  const client = useQueryClient();
  const choice = useWorkspaceChoice();
  const [link, setLink] = useState<SharedLink | null>(null);
  const [role, setRole] = useState<WorkspaceRole>('editor');
  const [notice, setNotice] = useState('');
  const workspaces = choice.data?.workspaces ?? [];
  const tenant = choice.data?.current;
  const index = workspaces.findIndex((workspace) => workspace.tenant === tenant);
  const current = workspaces[index];
  const owner = current?.role === 'owner';
  const membersKey = ['workspace-members', tenant];
  const invitationsKey = ['workspace-invitations', tenant];
  useEffect(() => {
    const discard = () => setLink(null);
    window.addEventListener('pagehide', discard);
    return () => window.removeEventListener('pagehide', discard);
  }, []);
  const members = useQuery({
    queryKey: membersKey,
    enabled: tenant !== undefined,
    queryFn: ({ signal }) => research<WorkspaceMember[]>('workspace/members', 'GET', undefined, undefined, signal),
    staleTime: 0
  });
  const invitations = useQuery({
    queryKey: invitationsKey,
    enabled: owner,
    queryFn: ({ signal }) => research<WorkspaceInvitation[]>('workspace/invitations', 'GET', undefined, undefined, signal),
    staleTime: 0
  });
  const invite = useMutation({
    mutationFn: async (chosen: WorkspaceRole) => {
      const issued = await research<IssuedInvitation>('workspace/invitations', 'POST', { role: chosen });
      // The token stays in this panel only: it is never cached, stored or put in the address bar.
      setLink({ url: invitationLink(window.location.origin, issued.token), role: chosen, expiresAt: issued.invitation.expiresAt });
      await client.invalidateQueries({ queryKey: invitationsKey });
    },
    onMutate: () => setNotice('')
  });
  const revoke = useMutation({
    mutationFn: async (invitation: WorkspaceInvitation) => {
      await research('workspace/invitations/' + invitation.id, 'DELETE');
      setNotice('Invitation revoked. Its link no longer works.');
      await client.invalidateQueries({ queryKey: invitationsKey });
    },
    onMutate: () => setNotice('')
  });
  const changeRole = useMutation({
    mutationFn: async ({ member, next }: { member: WorkspaceMember; next: WorkspaceRole }) => {
      await research('workspace/members/' + member.userId, 'PATCH', { role: next });
      setNotice(personLabel(member) + ' is now ' + roleLabels[next].toLowerCase() + '.');
      await client.invalidateQueries({ queryKey: membersKey });
    },
    onMutate: () => setNotice('')
  });
  const remove = useMutation({
    mutationFn: async (member: WorkspaceMember) => {
      await research('workspace/members/' + member.userId, 'DELETE');
      if (member.userId === choice.data?.userId) {
        window.location.assign('/');
        return;
      }
      setNotice(personLabel(member) + ' no longer has access.');
      await client.invalidateQueries({ queryKey: membersKey });
    },
    onMutate: () => setNotice('')
  });
  const error = invite.error ?? revoke.error ?? changeRole.error ?? remove.error;
  const busy = invite.isPending || revoke.isPending || changeRole.isPending || remove.isPending;
  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (busy) return;
    invite.mutate(role);
  }
  if (choice.isPending) {
    return (
      <p className="muted" role="status">
        Loading your workspace…
      </p>
    );
  }
  if (choice.isError || !current) {
    return (
      <div role="alert" className="notice error">
        Your workspaces could not be loaded.{' '}
        <button type="button" className={shared.textButton} onClick={() => choice.refetch()}>
          Try again
        </button>
      </div>
    );
  }
  const heading = peopleHeading(current, index === 0);
  const userId = choice.data.userId;
  const invitationList = invitations.data ?? [];
  const noInvitations = invitations.isSuccess && invitationList.length === 0;
  const someInvitations = invitationList.length > 0;
  let inviteLabel = 'Create invitation link';
  if (invite.isPending) inviteLabel = 'Creating…';
  return (
    <div className={shared.settings}>
      {error && (
        <div role="alert" className="notice error">
          {error.message}
        </div>
      )}
      {notice && (
        <p role="status" className="notice">
          {notice}
        </p>
      )}
      {owner && link && <LinkReveal shared={link} dismiss={() => setLink(null)} />}
      {owner && !link && (
        <section className={'panel ' + styles.section} aria-labelledby="invite">
          <h2 id="invite">Invite someone</h2>
          <p>Pinler makes a link for one person. Send it any way you like: they join when they open it signed in.</p>
          <form onSubmit={submit}>
            <label>
              Role
              <select value={role} onChange={(event) => setRole(event.target.value as WorkspaceRole)} aria-describedby="role-summary">
                {roles.map((option) => (
                  <option key={option} value={option}>
                    {roleLabels[option]}
                  </option>
                ))}
              </select>
            </label>
            <p id="role-summary">{roleSummaries[role]}</p>
            <button type="submit" className="primary" disabled={busy}>
              {inviteLabel}
            </button>
          </form>
        </section>
      )}
      <section className={'panel ' + styles.section} aria-labelledby="people">
        <h2 id="people">{heading}</h2>
        {!owner && <p>Only an owner of this workspace can invite people or change roles.</p>}
        <ListState query={members} loading="Loading people…" failed="The people in this workspace could not be loaded." />
        {members.isSuccess && (
          <ul className={styles.entries}>
            {members.data.map((member) => (
              <MemberRow
                key={member.userId}
                member={member}
                self={member.userId === userId}
                manage={owner}
                busy={busy}
                onRole={(next) => changeRole.mutate({ member, next })}
                onRemove={() => remove.mutate(member)}
              />
            ))}
          </ul>
        )}
      </section>
      {owner && (
        <section className={'panel ' + styles.section} aria-labelledby="invitations">
          <h2 id="invitations">Invitations</h2>
          <ListState query={invitations} loading="Loading invitations…" failed="The invitations could not be loaded." />
          {noInvitations && <p>You haven’t invited anyone yet.</p>}
          {someInvitations && (
            <ul className={styles.entries}>
              {invitationList.map((invitation) => (
                <InvitationRow key={invitation.id} invitation={invitation} busy={busy} onRevoke={() => revoke.mutate(invitation)} />
              ))}
            </ul>
          )}
        </section>
      )}
    </div>
  );
}

function ListState({ query, loading, failed }: { query: UseQueryResult<unknown>; loading: string; failed: string }) {
  if (query.isPending) return <p role="status">{loading}</p>;
  if (!query.isError) return null;
  return (
    <p>
      {failed}{' '}
      <button type="button" className={shared.textButton} onClick={() => query.refetch()}>
        Try again
      </button>
    </p>
  );
}

function InvitationRow({ invitation, busy, onRevoke }: { invitation: WorkspaceInvitation; busy: boolean; onRevoke: () => void }) {
  let expiry = 'Expires';
  if (invitation.status === 'expired') expiry = 'Expired';
  return (
    <li>
      <div className={styles.row}>
        <div>
          <h3>{roleLabels[invitation.role]}</h3>
          <span className="muted">{statusLabels[invitation.status]}</span>
        </div>
        {invitation.status === 'pending' && (
          <button type="button" disabled={busy} onClick={onRevoke}>
            Revoke
          </button>
        )}
      </div>
      <dl className={styles.dates}>
        <div>
          <dt>Created</dt>
          <dd>
            <When value={invitation.createdAt} />
          </dd>
        </div>
        <div>
          <dt>{expiry}</dt>
          <dd>
            <When value={invitation.expiresAt} />
          </dd>
        </div>
        {invitation.acceptedAt && (
          <div>
            <dt>Used</dt>
            <dd>
              <When value={invitation.acceptedAt} />
            </dd>
          </div>
        )}
      </dl>
    </li>
  );
}

// SPDX-License-Identifier: Apache-2.0
// Letting others into a workspace: the role of the next link, the link itself, shown once, and the links made before.
import { Icon, SettingsRow } from '@ever-pinler/kit-ui';
import type { listWorkspaceInvitations } from '@ever-pinler/runtime-api-client/api';
import type { WorkspaceRole } from '@ever-pinler/runtime-web-client';
import { createSignal, Show } from 'solid-js';
import styles from './account.module.css';
import { roleInSentence, roleName, roleSummary } from './people.ts';
import { text } from './texts/texts.ts';
import { UtcTime } from './utc-time.tsx';

export type Invitation = Awaited<ReturnType<typeof listWorkspaceInvitations>>[number];

export interface IssuedLink {
  url: string;
  role: WorkspaceRole;
  expiresAt: string;
}

const states = {
  pending: 'invitationWaiting',
  accepted: 'invitationUsed',
  revoked: 'revoked',
  expired: 'expired',
} as const;

/** The new link, once. Leaving the page forgets it. */
export function LinkReveal(props: { link: IssuedLink; onDone: () => void }) {
  const [feedback, setFeedback] = createSignal('');
  let field: HTMLInputElement | undefined;
  async function copy() {
    try {
      await navigator.clipboard.writeText(props.link.url);
      setFeedback(text('linkCopied'));
    } catch {
      field?.focus();
      field?.select();
      setFeedback(text('copyLinkByHand'));
    }
  }
  return (
    <section class={`panel ${styles.panel}`} aria-labelledby="invitation-link">
      <h2 id="invitation-link">{text('sendLinkTitle')}</h2>
      <p id="link-once">
        {text('linkOnceBefore', { role: roleInSentence(props.link.role) })}
        <UtcTime value={props.link.expiresAt} />
        {text('linkOnceAfter')}
      </p>
      <label class={styles.secretField}>
        {text('invitationLink')}
        <input
          ref={(element) => {
            field = element;
          }}
          class={styles.secret}
          readonly
          value={props.link.url}
          aria-describedby="link-once"
          autocomplete="off"
          spellcheck={false}
        />
      </label>
      <div class={styles.controls}>
        <button type="button" class="primary" onClick={() => void copy()}>
          <Icon name="copy" />
          {text('copyLink')}
        </button>
        <button type="button" onClick={() => props.onDone()}>
          {text('done')}
        </button>
      </div>
      <Show when={feedback()}>
        <p role="status">{feedback()}</p>
      </Show>
    </section>
  );
}

export function InviteForm(props: { isBusy: boolean; isWorking: boolean; onInvite: (role: WorkspaceRole) => void }) {
  const [role, setRole] = createSignal<WorkspaceRole>('editor');
  function submit(event: SubmitEvent) {
    event.preventDefault();
    if (!props.isBusy) props.onInvite(role());
  }
  return (
    <section class={`panel ${styles.panel}`} aria-labelledby="invite">
      <h2 id="invite">{text('inviteTitle')}</h2>
      <p>{text('inviteLead')}</p>
      <form class={styles.form} onSubmit={submit}>
        <label>
          {text('role')}
          <select
            value={role()}
            aria-describedby="role-summary"
            onChange={(event) => setRole(event.currentTarget.value as WorkspaceRole)}
          >
            <option value="viewer">{text('roleViewer')}</option>
            <option value="editor">{text('roleEditor')}</option>
            <option value="owner">{text('roleOwner')}</option>
          </select>
        </label>
        <p id="role-summary" class={styles.lead}>
          {roleSummary(role())}
        </p>
        <div>
          <button type="submit" class="primary" disabled={props.isBusy}>
            {props.isWorking ? text('creating') : text('createLink')}
          </button>
        </div>
      </form>
    </section>
  );
}

/** The address of a person, which nobody else can have, or nothing once they are gone. */
function By(props: { person: Invitation['invitedBy'] }) {
  return <Show when={props.person}>{(person) => <> {text('byPerson', { person: person().email })}</>}</Show>;
}

function InvitationLine(props: { invitation: Invitation }) {
  const isOver = () => props.invitation.status === 'expired';
  return (
    <span class={styles.dates}>
      <span>{text(states[props.invitation.status])}</span>
      {' · '}
      {text('created')} <UtcTime value={props.invitation.createdAt} />
      <By person={props.invitation.invitedBy} />
      {' · '}
      {isOver() ? text('expired') : text('expires')} <UtcTime value={props.invitation.expiresAt} />
      <Show when={props.invitation.acceptedAt}>
        {(acceptedAt) => (
          <>
            {' · '}
            <span>{text('invitationUsed')}</span> <UtcTime value={acceptedAt()} />
            <By person={props.invitation.acceptedBy} />
          </>
        )}
      </Show>
    </span>
  );
}

/** What became of an invitation somebody asked to revoke. One that was used or had ended is not revoked. */
export function afterRevoking({ status, role, acceptedBy }: Invitation): string {
  if (status === 'expired') return text('invitationHadExpired');
  if (status !== 'accepted') return text('invitationRevoked');
  if (!acceptedBy) return text('invitationWasUsed');
  return text('invitationLetIn', { person: acceptedBy.email, role: roleInSentence(role) });
}

export function InvitationRow(props: { invitation: Invitation; isBusy: boolean; onRevoke: () => void }) {
  const role = () => roleName(props.invitation.role);
  return (
    <SettingsRow
      name={role()}
      line={<InvitationLine invitation={props.invitation} />}
      action={
        <Show when={props.invitation.status === 'pending'}>
          <button
            type="button"
            aria-label={text('revokeInvitation', { role: role().toLowerCase() })}
            disabled={props.isBusy}
            onClick={() => props.onRevoke()}
          >
            {text('revoke')}
          </button>
        </Show>
      }
    />
  );
}

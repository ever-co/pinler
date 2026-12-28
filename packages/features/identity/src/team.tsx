// SPDX-License-Identifier: Apache-2.0
// The team: who works in the open workspace and with which role, and for an owner the links that let others in.
import { sharedKeys } from '@ever-pinler/contract-feature';
import { useFrame } from '@ever-pinler/contract-feature/view';
import { ErrorMessage, LoadingRows, SettingsList } from '@ever-pinler/kit-ui';
import { ApiError } from '@ever-pinler/runtime-api-client';
import {
  changeWorkspaceMemberRole,
  inviteToWorkspace,
  listWorkspaceInvitations,
  listWorkspaceMembers,
  removeWorkspaceMember,
  revokeWorkspaceInvitation,
} from '@ever-pinler/runtime-api-client/api';
import { mutation, type Query, query, useCache } from '@ever-pinler/runtime-data';
import { readWorkspaces, type Workspace, type WorkspaceRole } from '@ever-pinler/runtime-web-client';
import type { JSX } from '@solidjs/web';
import { createSignal, For, Match, onCleanup, Show, Switch } from 'solid-js';
import styles from './account.module.css';
import { invitationLink } from './invitation.ts';
import { afterRevoking, type Invitation, InvitationRow, InviteForm, type IssuedLink, LinkReveal } from './invite.tsx';
import { type Member, MemberRow } from './member-row.tsx';
import { peopleHeading, personName, roleInSentence } from './people.ts';
import { text } from './texts/texts.ts';

/** The list of workspaces as the frame reads it, so both ask once. */
const choiceKey = [sharedKeys.workspaceChoice];
const choiceFreshFor = 60_000;

/** What the server answers when a role is another one by now, or somebody or a link is gone. */
const outdated = [403, 404];
const isOutdated = (error: unknown) => error instanceof ApiError && outdated.includes(error.status);

/** A change on this page. One runs at a time, and the last one has the word. */
interface Step {
  isInvitation?: boolean;
  run: () => Promise<void>;
}

function Failed(props: { message: string; onAgain: () => void }) {
  return (
    <div role="alert" class="notice error">
      {props.message}{' '}
      <button type="button" class="text-button" onClick={() => props.onAgain()}>
        {text('tryAgain')}
      </button>
    </div>
  );
}

/** What a list holds, or that it is being read, or that it could not be. */
function Rows<Row>(props: {
  list: Query<Row[]>;
  loading: string;
  failed: string;
  children: (rows: () => Row[]) => JSX.Element;
}) {
  return (
    <Switch fallback={<LoadingRows label={props.loading} />}>
      <Match when={props.list.data()}>{(rows) => props.children(rows)}</Match>
      <Match when={props.list.failed()}>
        <Failed message={props.failed} onAgain={() => props.list.readAgain()} />
      </Match>
    </Switch>
  );
}

function OpenTeam(props: { workspace: Workspace; isOwn: boolean; userId: string }) {
  const frame = useFrame();
  const cache = useCache();
  const [link, setLink] = createSignal<IssuedLink>();
  const [notice, setNotice] = createSignal('');
  const forget = () => setLink(undefined);
  window.addEventListener('pagehide', forget);
  onCleanup(() => window.removeEventListener('pagehide', forget));

  const isOwner = () => props.workspace.role === 'owner';
  const peopleKey = () => ['identity', 'people', props.workspace.tenant];
  const invitationsKey = () => ['identity', 'invitations', props.workspace.tenant];
  const people = query(() => ({
    key: peopleKey(),
    read: (signal) => listWorkspaceMembers({ signal }),
    freshFor: 0,
  }));
  const invitations = query(() => ({
    key: invitationsKey(),
    read: (signal) => listWorkspaceInvitations({ signal }),
    when: isOwner(),
    freshFor: 0,
  }));
  const readRole = () => Promise.all([cache.invalidate(choiceKey), frame.refresh()]);
  const readLists = () => Promise.all([cache.invalidate(peopleKey()), cache.invalidate(invitationsKey())]);
  const change = mutation<Step>({
    onStart: () => setNotice(''),
    run: (step) => step.run(),
    // Another owner changed something meanwhile, so this page shows a team that is no longer so.
    onFailed: (error) => (isOutdated(error) ? Promise.all([readRole(), readLists()]) : undefined),
  });

  async function invite(role: WorkspaceRole) {
    const { invitation, token } = await inviteToWorkspace({ body: { role } });
    // The link stays in this panel only: it is never cached, kept or put in the address.
    setLink({ url: invitationLink(window.location.origin, token), role, expiresAt: invitation.expiresAt });
    await cache.invalidate(invitationsKey());
  }

  async function revoke({ id }: Invitation) {
    // Somebody may have used the link since this page read it. Then the answer is the invitation as it stands.
    setNotice(afterRevoking(await revokeWorkspaceInvitation({ path: { invitationId: id } })));
    await readLists();
  }

  async function changeRole(member: Member, role: WorkspaceRole) {
    await changeWorkspaceMemberRole({ path: { userId: member.userId }, body: { role } });
    setNotice(text('roleChanged', { name: personName(member), role: roleInSentence(role) }));
    // The links of somebody who is no owner any more end with that.
    await readLists();
    // Their own role decides what this page and the frame around it offer.
    if (member.userId === props.userId) await readRole();
  }

  async function remove(member: Member) {
    await removeWorkspaceMember({ path: { userId: member.userId } });
    if (member.userId === props.userId) {
      window.location.assign('/');
      return;
    }
    setNotice(text('accessEnded', { name: personName(member) }));
    await readLists();
  }

  return (
    <div class={styles.page}>
      <ErrorMessage error={change.error()} />
      <Show when={notice()}>
        <p role="status" class="notice">
          {notice()}
        </p>
      </Show>
      <Show when={isOwner()}>
        <Show
          when={link()}
          keyed
          fallback={
            <InviteForm
              isBusy={change.working()}
              isWorking={change.working() && change.input()?.isInvitation === true}
              onInvite={(role) => change.start({ isInvitation: true, run: () => invite(role) })}
            />
          }
        >
          {(shown) => <LinkReveal link={shown} onDone={forget} />}
        </Show>
      </Show>
      <section class={styles.group} aria-labelledby="people">
        <h2 id="people">{peopleHeading(props.workspace, props.isOwn)}</h2>
        <Show when={!isOwner()}>
          <p class={styles.lead}>{text('ownersInvite')}</p>
        </Show>
        <Rows list={people} loading={text('peopleLoading')} failed={text('peopleFailed')}>
          {(members) => (
            <SettingsList label={peopleHeading(props.workspace, props.isOwn)}>
              <For each={members()} keyed={(member) => member.userId}>
                {(member) => (
                  <MemberRow
                    member={member()}
                    isSelf={member().userId === props.userId}
                    mayManage={isOwner()}
                    isBusy={change.working()}
                    onRole={(role) => {
                      const changed = member();
                      change.start({ run: () => changeRole(changed, role) });
                    }}
                    onRemove={() => {
                      const removed = member();
                      change.start({ run: () => remove(removed) });
                    }}
                  />
                )}
              </For>
            </SettingsList>
          )}
        </Rows>
      </section>
      <Show when={isOwner()}>
        <section class={styles.group} aria-labelledby="invitations">
          <h2 id="invitations">{text('invitations')}</h2>
          <Rows list={invitations} loading={text('invitationsLoading')} failed={text('invitationsFailed')}>
            {(sent) => (
              <Show when={sent().length > 0} fallback={<p class="muted">{text('noInvitations')}</p>}>
                <SettingsList label={text('invitations')}>
                  <For each={sent()} keyed={(invitation) => invitation.id}>
                    {(invitation) => (
                      <InvitationRow
                        invitation={invitation()}
                        isBusy={change.working()}
                        onRevoke={() => {
                          const revoked = invitation();
                          change.start({ run: () => revoke(revoked) });
                        }}
                      />
                    )}
                  </For>
                </SettingsList>
              </Show>
            )}
          </Rows>
        </section>
      </Show>
    </div>
  );
}

/** The people of the workspace this browser works in. */
export default function Team() {
  const choice = query(() => ({ key: choiceKey, read: readWorkspaces, freshFor: choiceFreshFor }));
  const place = () => choice.data()?.workspaces.findIndex(({ tenant }) => tenant === choice.data()?.current) ?? -1;
  const current = () => choice.data()?.workspaces[place()];
  return (
    <Switch fallback={<LoadingRows label={text('workspaceLoading')} />}>
      <Match when={current()}>
        {(workspace) => (
          <OpenTeam workspace={workspace()} isOwn={place() === 0} userId={choice.data()?.userId ?? ''} />
        )}
      </Match>
      <Match when={!choice.pending()}>
        <Failed message={text('workspacesFailed')} onAgain={() => choice.readAgain()} />
      </Match>
    </Switch>
  );
}

// SPDX-License-Identifier: Apache-2.0
// One person of the team: their role, which an owner changes, and the way out for them.
import { SettingsRow } from '@ever-pinler/kit-ui';
import type { listWorkspaceMembers } from '@ever-pinler/runtime-api-client/api';
import type { WorkspaceRole } from '@ever-pinler/runtime-web-client';
import { createEffect, createSignal, createUniqueId, onSettled, Show } from 'solid-js';
import { personName, roleName } from './people.ts';
import { text } from './texts/texts.ts';

export type Member = Awaited<ReturnType<typeof listWorkspaceMembers>>[number];

interface MemberRowProps {
  member: Member;
  isSelf: boolean;
  /** The person who looks at the page is an owner of the workspace. */
  mayManage: boolean;
  isBusy: boolean;
  onRole: (role: WorkspaceRole) => void;
  onRemove: () => void;
}

/** What the row asks before it does it. */
type Question = { asks: 'go' } | { asks: 'role'; role: WorkspaceRole };

/** The keys that give a closed list another value at once. */
const movingKeys = ['ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight', 'Home', 'End', 'PageUp', 'PageDown'];

/** Whether the key would change a closed list, a letter that jumps to an option included. */
function movesClosedList({ key, altKey, ctrlKey, metaKey }: KeyboardEvent): boolean {
  if (altKey || ctrlKey || metaKey) return false;
  return movingKeys.includes(key) || (key.length === 1 && key !== ' ');
}

/** A role counts at once, so a key that only moves through the list opens it and picks nothing. */
function openInstead(event: KeyboardEvent & { currentTarget: HTMLSelectElement }) {
  if (!movesClosedList(event)) return;
  event.preventDefault();
  try {
    event.currentTarget.showPicker();
  } catch {
    // This browser opens a list with Space or Enter only.
  }
}

function RolePicker(props: {
  label: string;
  role: WorkspaceRole;
  disabled: boolean;
  onPick: (role: WorkspaceRole) => void;
  ref: (element: HTMLSelectElement) => void;
}) {
  function pick(event: Event & { currentTarget: HTMLSelectElement }) {
    const picked = event.currentTarget.value as WorkspaceRole;
    // The page shows the role the person has, so the choice stands only once the server has taken it.
    event.currentTarget.value = props.role;
    props.onPick(picked);
  }
  return (
    <select
      ref={props.ref}
      aria-label={props.label}
      value={props.role}
      disabled={props.disabled}
      onKeyDown={openInstead}
      onChange={pick}
    >
      <option value="viewer">{text('roleViewer')}</option>
      <option value="editor">{text('roleEditor')}</option>
      <option value="owner">{text('roleOwner')}</option>
    </select>
  );
}

/** The two answers to the warning. The one that changes nothing has the focus. */
function Confirmation(props: {
  label: string;
  describedBy: string;
  isBusy: boolean;
  onConfirm: () => void;
  onCancel: () => void;
}) {
  let cancel: HTMLButtonElement | undefined;
  onSettled(() => cancel?.focus());
  return (
    <>
      <button type="button" aria-describedby={props.describedBy} disabled={props.isBusy} onClick={() => props.onConfirm()}>
        {props.label}
      </button>
      <button
        ref={(element) => {
          cancel = element;
        }}
        type="button"
        onClick={() => props.onCancel()}
      >
        {text('cancel')}
      </button>
    </>
  );
}

export function MemberRow(props: MemberRowProps) {
  const lineId = createUniqueId();
  const [question, setQuestion] = createSignal<Question>();
  let way: HTMLButtonElement | undefined;
  let picker: HTMLSelectElement | undefined;
  function stay() {
    const asked = question()?.asks;
    if (!asked) return;
    setQuestion(undefined);
    // What was used is there again once the row is drawn, and a person with a keyboard goes on from it.
    requestAnimationFrame(() => (asked === 'role' ? picker : way)?.focus());
  }
  // The role is the new one now, so the question about it is answered.
  createEffect(() => props.member.role, stay);
  const name = () => personName(props.member);
  const mayChangeRole = () => props.mayManage && props.member.removable;
  const isLeaving = () => props.isSelf && props.member.removable;
  const mayGo = () => mayChangeRole() || isLeaving();
  const goLabel = () => (isLeaving() ? text('leaveWorkspace') : text('removeNamed', { name: name() }));
  const goWarning = () => {
    if (isLeaving()) return `${text('leavingWarning')} ${text('yourKeysStay')}`;
    return `${text('removalWarning', { name: name() })} ${text('theirKeysStay')}`;
  };
  const goAnswer = () => (isLeaving() ? text('confirmLeave') : text('confirmRemove'));
  const isLowering = () => props.isSelf && props.member.role === 'owner';
  /** Gives a role. One that is hard to take back is asked about first. */
  function pick(role: WorkspaceRole) {
    if (role === 'owner' || isLowering()) setQuestion({ asks: 'role', role });
    else props.onRole(role);
  }
  const roleWarning = () => (isLowering() ? text('lowerSelfWarning') : text('makeOwnerWarning', { name: name() }));
  const roleAnswer = () => (isLowering() ? text('confirmLowerSelf') : text('confirmMakeOwner'));
  const isAboutRole = () => question()?.asks === 'role';
  const warning = () => (isAboutRole() ? roleWarning() : goWarning());
  function confirm() {
    const asked = question();
    if (asked?.asks === 'role') props.onRole(asked.role);
    else props.onRemove();
  }
  // Whoever has no name is called by their address, which then stands there once.
  const address = () => (props.member.email === name() ? undefined : props.member.email);
  const line = () => (question() ? warning() : address());
  return (
    <SettingsRow
      name={
        <>
          {name()}
          <Show when={props.isSelf}>
            {' '}
            <span class="muted">{text('you')}</span>
          </Show>
        </>
      }
      line={line() && <span id={lineId}>{line()}</span>}
      action={
        <Show
          when={!question()}
          fallback={
            <Confirmation
              label={isAboutRole() ? roleAnswer() : goAnswer()}
              describedBy={lineId}
              isBusy={props.isBusy}
              onConfirm={confirm}
              onCancel={stay}
            />
          }
        >
          <Show when={mayChangeRole()} fallback={<span class="muted">{roleName(props.member.role)}</span>}>
            <RolePicker
              label={text('roleOf', { name: name() })}
              role={props.member.role}
              disabled={props.isBusy}
              onPick={pick}
              ref={(element) => {
                picker = element;
              }}
            />
          </Show>
          <Show when={mayGo()}>
            <button
              ref={(element) => {
                way = element;
              }}
              type="button"
              aria-label={goLabel()}
              disabled={props.isBusy}
              onClick={() => setQuestion({ asks: 'go' })}
            >
              {isLeaving() ? text('leaveWorkspace') : text('remove')}
            </button>
          </Show>
        </Show>
      }
    />
  );
}

// SPDX-License-Identifier: Apache-2.0
import { sharedKeys } from '@ever-pinler/contract-feature';
import { NativeSelect } from '@ever-pinler/kit-ui';
import { mutation, query } from '@ever-pinler/runtime-data';
import { chooseWorkspace, ownerOf, readWorkspaces, type Workspace } from '@ever-pinler/runtime-web-client';
import { createEffect, createMemo, Show } from 'solid-js';
import { text } from '../texts/texts.ts';

const freshFor = 60_000;
const openStart = () => window.location.assign('/');

function labelFor(workspace: Workspace, isOwn: boolean) {
  if (isOwn) return text('ownWorkspace');
  const owner = ownerOf(workspace);
  if (owner) return text('ownersWorkspace', { owner });
  return workspace.tenant;
}

/** The workspaces of a person with an account, and the change to another one. The frame reads them once for the name
 * at the foot and for the choice in the menu. */
export function createWorkspaceChoice(hasAccount: () => boolean) {
  const choice = query(() => ({ key: [sharedKeys.workspaceChoice], read: readWorkspaces, freshFor, when: hasAccount() }));
  const choose = mutation({ run: chooseWorkspace, onDone: openStart });
  const workspaces = () => choice.data()?.workspaces ?? [];
  const choices = createMemo(() =>
    workspaces().map((workspace, index) => ({ value: workspace.tenant, label: labelFor(workspace, index === 0) })),
  );
  const current = () => choice.data()?.current;
  createEffect(
    () => choice.data()?.cleared === true,
    (cleared) => {
      if (cleared) openStart();
    },
  );
  return {
    choices,
    current,
    name: () => choices().find(({ value }) => value === current())?.label ?? text('workspace'),
    readsOnly: () => workspaces().some(({ tenant, role }) => tenant === current() && role === 'viewer'),
    choose,
  };
}

/** Shown once a person belongs to more than one workspace, so nothing changes for anyone who was never invited. */
export function WorkspaceSwitcher(props: { of: ReturnType<typeof createWorkspaceChoice> }) {
  return (
    <Show when={props.of.choices().length > 1}>
      <div class="workspace-switch">
        <label for="workspace">{text('workspace')}</label>
        <NativeSelect
          id="workspace"
          value={props.of.current() ?? ''}
          choices={props.of.choices()}
          disabled={props.of.choose.working()}
          describedBy={props.of.readsOnly() ? 'workspace-reader' : undefined}
          onPick={props.of.choose.start}
        />
        <Show when={props.of.readsOnly()}>
          <p id="workspace-reader" class="workspace-note">
            {text('readOnly')}
          </p>
        </Show>
        <Show when={props.of.choose.error()}>
          {(error) => (
            <p role="alert" class="workspace-note">
              {(error() as Error).message}
            </p>
          )}
        </Show>
      </div>
    </Show>
  );
}

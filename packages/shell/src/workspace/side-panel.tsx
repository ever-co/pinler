// SPDX-License-Identifier: Apache-2.0
import type { Viewer } from '@ever-pinler/contract-feature';
import { Part, screenOf } from '@ever-pinler/contract-feature/view';
import type { Project } from '@ever-pinler/runtime-api-client';
import { createMemo, Show } from 'solid-js';
import { useSession } from '../session.tsx';
import type { Workspace } from './state.ts';

/** The panel of the open project. It is built anew with the project, so nothing of one shows in another. */
export function WorkspacePanel(props: { workspace: Workspace; viewer: Viewer }) {
  const session = useSession();
  const projectId = createMemo(() => {
    if (!session.features().sidePanel) return undefined;
    return props.workspace.project()?.id;
  });
  return (
    <Show when={projectId()} keyed>
      {(_projectId) => {
        const panel = session.features().sidePanel;
        if (!panel) return null;
        const Panel = screenOf(panel.feature, panel.entry.view);
        return (
          <Part>
            <Panel
              project={props.workspace.project() as Project}
              place={props.workspace.panelPlace()}
              onPlace={props.workspace.movePanel}
              onFollow={props.workspace.leavePanel}
              visitor={props.viewer.visitor}
            />
          </Part>
        );
      }}
    </Show>
  );
}

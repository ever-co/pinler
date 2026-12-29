// SPDX-License-Identifier: Apache-2.0
import { mayChange, type Viewer } from '@ever-pinler/contract-feature';
import type { JSX } from '@solidjs/web';
import { Show } from 'solid-js';
import { FootMenu } from './foot-menu.tsx';
import { ProjectNavigation } from './navigation.tsx';
import { NewProjectLink, ProjectPicker } from './project-picker.tsx';
import type { Workspace } from './state.ts';

export interface SidebarContentProps {
  workspace: Workspace;
  viewer: Viewer;
  /** What stands before the choice of the project. */
  mark?: JSX.Element;
  /** What stands before the areas. */
  first?: JSX.Element;
  onKeys: () => void;
  onSignOut?: () => void;
}

/** The project, its areas and the menu at the foot, beside the page or in the menu over it. */
export function SidebarContent(props: SidebarContentProps) {
  return (
    <>
      <div class="sidebar-head">
        {props.mark}
        <Show when={props.workspace.hasProjects()}>
          <div class="project-control">
            <ProjectPicker workspace={props.workspace} />
          </div>
        </Show>
      </div>
      <Show when={props.workspace.hasProjects() && mayChange(props.viewer)}>
        <NewProjectLink current={props.workspace.creating()} />
      </Show>
      <Show when={props.workspace.project()}>
        <ProjectNavigation workspace={props.workspace}>{props.first}</ProjectNavigation>
      </Show>
      <div class="sidebar-foot">
        <FootMenu viewer={props.viewer} onKeys={props.onKeys} onSignOut={props.onSignOut} />
      </div>
    </>
  );
}

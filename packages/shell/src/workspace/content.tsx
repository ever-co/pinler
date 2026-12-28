// SPDX-License-Identifier: Apache-2.0
import { createMayChange, screenOf, useFrame } from '@ever-pinler/contract-feature/view';
import { Empty, Link, LoadingRows, WhoCanChange } from '@ever-pinler/kit-ui';
import type { JSX } from '@solidjs/web';
import { Match, Show, Switch } from 'solid-js';
import { Refused } from '../pages/refused.tsx';
import { text } from '../texts/texts.ts';
import type { Workspace } from './state.ts';

function CreateProject() {
  const frame = useFrame();
  return (
    <Show when={frame.features().emptyWorkspace?.entry.view} keyed>
      {(view) => {
        const feature = frame.features().emptyWorkspace?.feature;
        if (!feature) return null;
        const Create = screenOf(feature, view);
        return <Create />;
      }}
    </Show>
  );
}

/** The form of a new project. Somebody who may only read the workspace learns who can make one. */
function NewProject(props: { workspace: Workspace }) {
  const frame = useFrame();
  const mayChange = createMayChange();
  return (
    <Switch>
      <Match when={mayChange()}>
        <CreateProject />
      </Match>
      <Match when={props.workspace.isNew()}>
        <Refused refusal={{ state: 'not_your_role', role: 'editor' }} viewer={frame.viewer()} />
      </Match>
      <Match when={!props.workspace.isNew()}>
        <Empty title={text('noProjectYet')}>
          <WhoCanChange role="editor" />
        </Empty>
      </Match>
    </Switch>
  );
}

/** In place of a page of a project, when the workspace has no projects at all. */
function WithoutProjects(props: { workspace: Workspace }) {
  return (
    <Show
      when={props.workspace.isProjectsOff()}
      fallback={
        <Empty title={text('noProjectsTitle')}>
          <p>{text('noProjectsHint')}</p>
        </Empty>
      }
    >
      <Empty title={text('projectsOffTitle')}>
        <p>{text('offHint')}</p>
      </Empty>
    </Show>
  );
}

/** In place of the first page of a person who just signed in, until what they did before is here. */
function WorkOnItsWay() {
  return (
    <div role="status">
      <Empty title={text('movingInTitle')}>
        <p>{text('movingInHint')}</p>
      </Empty>
    </div>
  );
}

/** The open page, or what stands in its place while there is no project to show. */
export function WorkspaceContent(props: { workspace: Workspace; children: JSX.Element }) {
  const mode = () => props.workspace.place.project();
  return (
    <Switch fallback={<div class="section-content">{props.children}</div>}>
      <Match when={mode() === 'none'}>{props.children}</Match>
      <Match when={!props.workspace.hasProjects()}>
        <WithoutProjects workspace={props.workspace} />
      </Match>
      <Match when={props.workspace.projects.pending()}>
        <LoadingRows label={text('loadingProjects')} />
      </Match>
      <Match when={mode() === 'first'}>{props.children}</Match>
      <Match when={props.workspace.awaiting()}>
        <WorkOnItsWay />
      </Match>
      <Match when={props.workspace.creating()}>
        <NewProject workspace={props.workspace} />
      </Match>
      <Match when={!props.workspace.project()}>
        <Show when={props.workspace.projects.succeeded()}>
          <Empty title={text('projectUnavailable')}>
            <Link href="/">{text('returnToWorkspace')}</Link>
          </Empty>
        </Show>
      </Match>
    </Switch>
  );
}

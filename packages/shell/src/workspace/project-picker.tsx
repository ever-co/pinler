// SPDX-License-Identifier: Apache-2.0
import { Icon, Link, type NativeChoice, NativeSelect } from '@ever-pinler/kit-ui';
import { useNavigate } from '@solidjs/router';
import { createMemo } from 'solid-js';
import { text } from '../texts/texts.ts';
import type { Workspace } from './state.ts';

export function ProjectPicker(props: { workspace: Workspace }) {
  const navigate = useNavigate();
  const choices = createMemo((): NativeChoice[] => {
    const projects = props.workspace.projects.data() ?? [];
    return [
      { value: '', label: text('selectProject'), disabled: true },
      ...projects.map(({ id, name }) => ({ value: id, label: name })),
    ];
  });
  return (
    <>
      <label for="project">{text('project')}</label>
      <NativeSelect
        id="project"
        value={props.workspace.project()?.id ?? ''}
        choices={choices()}
        onPick={(id) => navigate(`/projects/${encodeURIComponent(id)}/overview`)}
      />
    </>
  );
}

/** Where a new project starts. */
export function NewProjectLink(props: { current: boolean }) {
  return (
    <Link href="/projects/new" class="new-project" aria-current={props.current ? 'page' : undefined}>
      <Icon name="circle-plus" />
      <span class="frame-label">{text('newProject')}</span>
    </Link>
  );
}

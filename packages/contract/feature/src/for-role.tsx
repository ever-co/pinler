// SPDX-License-Identifier: Apache-2.0
import { WhoCanChange } from '@ever-pinler/kit-ui';
import type { JSX } from '@solidjs/web';
import { Show } from 'solid-js';
import { allows } from './condition.ts';
import { useFrame } from './view.tsx';

/** Editors change the work of the workspace. Its accounts, and what holds for everybody in it, only owners change. */
type Changer = 'editor' | 'owner';

/** Whether this person may change something here. The server refuses it either way. */
export function createMayChange(role: Changer = 'editor'): () => boolean {
  const frame = useFrame();
  return () => allows({ role }, frame.viewer());
}

export interface ForRoleProps {
  /** What stands here starts the first one of an empty page. Whoever cannot do that learns who can. */
  first?: boolean;
  /** The sentence that says what is not there yet, where the page does not say it above. */
  missing?: string;
  children: JSX.Element;
}

function ForRole(props: ForRoleProps & { role: Changer }) {
  const mayChange = createMayChange(props.role);
  return (
    <Show when={mayChange()} fallback={props.first ? <WhoCanChange role={props.role} missing={props.missing} /> : undefined}>
      {props.children}
    </Show>
  );
}

/**
 * What changes the workspace: a form, or a button. Somebody who may only read does not get it, and the frame says why
 * under the title of the page.
 */
export function ForEditors(props: ForRoleProps) {
  return (
    <ForRole role="editor" first={props.first} missing={props.missing}>
      {props.children}
    </ForRole>
  );
}

/** The same for what only owners change. The page says so, since an editor changes everything else on it. */
export function ForOwners(props: ForRoleProps) {
  return (
    <ForRole role="owner" first={props.first} missing={props.missing}>
      {props.children}
    </ForRole>
  );
}

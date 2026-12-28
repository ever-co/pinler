// SPDX-License-Identifier: Apache-2.0
import type { Viewer } from '@ever-pinler/contract-feature';
import { Link, PageState } from '@ever-pinler/kit-ui';
import { Show } from 'solid-js';
import { settingsPath } from '../addresses.ts';
import { useSession } from '../session.tsx';
import { text } from '../texts/texts.ts';
import { ToTheStart } from './missing.tsx';
import { Notice } from './notice.tsx';

/** Why a page of this build stays closed to a person who may know that it exists. */
export type Refusal =
  | { state: 'off_workspace' }
  | { state: 'not_installed'; name: string }
  | { state: 'not_your_role'; role: Viewer['role'] };

const roles = { owner: 'roleOwner', editor: 'roleEditor', viewer: 'roleViewer' } as const;

/** Whoever holds the access key of the installation runs it, and so does the one person of a local one. */
const isOperator = (viewer: Viewer) => viewer.credential !== 'account' && viewer.demoRole === undefined;

function titleOf(refusal: Refusal): string {
  if (refusal.state === 'off_workspace') return text('offTitle');
  if (refusal.state === 'not_installed') return text('leftOutTitle', { name: refusal.name });
  return text(refusal.role === 'owner' ? 'ownersTitle' : 'editorsTitle');
}

function hintOf(refusal: Refusal, viewer: Viewer): string {
  if (refusal.state === 'off_workspace') return text('offHint');
  if (refusal.state === 'not_installed') return text(isOperator(viewer) ? 'leftOutSetting' : 'leftOutHint');
  return text('yourRole', { role: text(roles[viewer.role]) });
}

/** The way to the switch, for the person who may use it. */
function ToSettings(props: { refusal: Refusal; viewer: Viewer }) {
  const session = useSession();
  const canSwitch = () =>
    props.refusal.state === 'off_workspace' && props.viewer.role === 'owner' && session.features().settingsSections.length > 0;
  return (
    <Show when={canSwitch()}>
      <Link href={settingsPath} class="button-link primary">
        {text('offAction')}
      </Link>
    </Show>
  );
}

/** In place of a page inside the frame, whose menu leads on. */
export function Refused(props: { refusal: Refusal; viewer: Viewer }) {
  return (
    <PageState
      state={props.refusal.state}
      title={titleOf(props.refusal)}
      action={<ToSettings refusal={props.refusal} viewer={props.viewer} />}
    >
      <p>{hintOf(props.refusal, props.viewer)}</p>
    </PageState>
  );
}

/** The same for a page that stands alone, such as a report to print. It has no menu, so it leads to the start. */
export function RefusedAlone(props: { refusal: Refusal; viewer: Viewer }) {
  return (
    <Notice state={props.refusal.state} title={titleOf(props.refusal)} hint={hintOf(props.refusal, props.viewer)}>
      <ToTheStart />
    </Notice>
  );
}

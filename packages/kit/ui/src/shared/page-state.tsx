// SPDX-License-Identifier: Apache-2.0
import type { JSX } from '@solidjs/web';
import { Icon, type IconName } from '../icon.tsx';

/** What a page can be instead of full. */
export const pageStates = [
  'nothing_yet',
  'not_set_up',
  'off_project',
  'off_workspace',
  'not_your_role',
  'not_installed',
  'nothing_found',
  'failed',
] as const;
export type PageStateName = (typeof pageStates)[number];

const icons: Readonly<Record<PageStateName, IconName>> = {
  nothing_yet: 'layers',
  not_set_up: 'plug',
  off_project: 'settings',
  off_workspace: 'settings',
  not_your_role: 'key-round',
  not_installed: 'cable',
  nothing_found: 'search',
  failed: 'x',
};

/**
 * Stands in place of a page that has nothing to show: why, what it needs, and the one thing to do about it. The page
 * says it in its own words. `data-state` names the state, so a test does not look for a sentence.
 */
export function PageState(props: {
  state: PageStateName;
  title: string;
  /** What will stand here, for a page of nothing yet. The other states have a mark of their own. */
  icon?: IconName;
  /** One link or button at most. A page nobody can do anything about has none. */
  action?: JSX.Element;
  children?: JSX.Element;
}) {
  return (
    <section class="empty" data-state={props.state} role={props.state === 'failed' ? 'alert' : undefined}>
      <span class="empty-mark">
        <Icon name={props.icon ?? icons[props.state]} />
      </span>
      <h2>{props.title}</h2>
      {props.children}
      {props.action}
    </section>
  );
}

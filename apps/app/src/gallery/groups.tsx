// SPDX-License-Identifier: Apache-2.0
import type { JSX } from '@solidjs/web';
import { For } from 'solid-js';

/** The pages of the kit, one per group of parts and classes. */
export const groups = [
  { path: '/kit', name: 'Primitives' },
  { path: '/kit/base', name: 'Base' },
  { path: '/kit/vocabulary', name: 'Vocabulary' },
  { path: '/kit/parts', name: 'Parts' },
  { path: '/kit/records', name: 'Records' },
  { path: '/kit/turns', name: 'Your turn and steps' },
  { path: '/kit/plans', name: 'Plans' },
  { path: '/kit/research', name: 'Research' },
  { path: '/kit/entry', name: 'Sign in' },
  { path: '/kit/assistant', name: 'Chat' },
  { path: '/kit/icons', name: 'Icons' },
  { path: '/kit/native', name: 'Native controls' },
  { path: '/kit/fragment', name: 'Places inside a page' },
  { path: '/kit/frame', name: 'Frame' },
  { path: '/kit/charts', name: 'Charts' },
  { path: '/kit/table', name: 'Table' },
  { path: '/kit/long-table', name: 'Long table' },
  { path: '/kit/error', name: 'Error page' },
  { path: '/kit/report', name: 'Report' },
] as const;

/** The links between the pages of the kit. */
export function KitGroups(props: { current: string }) {
  return (
    <nav aria-label="Kit groups" class="pager">
      <For each={groups}>
        {(group) => (
          <a href={group.path} aria-current={group.path === props.current ? 'page' : undefined}>
            {group.name}
          </a>
        )}
      </For>
    </nav>
  );
}

/** A part shown on its own, with a heading that names it and its classes. */
export function Specimen(props: { name: string; classes?: string; children: JSX.Element }) {
  const id = () => `specimen-${props.name.toLowerCase().replaceAll(/[^a-z0-9]+/g, '-')}`;
  return (
    <section class="panel stack" aria-labelledby={id()}>
      <h2 id={id()} class="panel-title">
        {props.name}
      </h2>
      {props.classes && <p class="muted">{props.classes}</p>}
      {props.children}
    </section>
  );
}

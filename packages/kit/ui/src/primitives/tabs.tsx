// SPDX-License-Identifier: Apache-2.0
import * as Parts from '@kobalte/core/tabs';
import type { JSX } from '@solidjs/web';
import { For } from 'solid-js';
import styles from './primitives.module.css';

export interface Tab {
  id: string;
  label: string;
  content: () => JSX.Element;
}

/** What one page shows, chosen among a few parts. The pages of a section are links instead: `SectionPages`. */
export function Tabs(props: { label: string; tabs: readonly Tab[] }) {
  return (
    <Parts.Root>
      <Parts.List class={styles.tabs} aria-label={props.label}>
        <For each={props.tabs}>
          {(tab) => (
            <Parts.Trigger value={tab.id} class={styles.tab}>
              {tab.label}
            </Parts.Trigger>
          )}
        </For>
      </Parts.List>
      <For each={props.tabs}>{(tab) => <Parts.Content value={tab.id}>{tab.content()}</Parts.Content>}</For>
    </Parts.Root>
  );
}

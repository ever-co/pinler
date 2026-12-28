// SPDX-License-Identifier: Apache-2.0
// A list of settings in one panel: each row a name, a muted line under it and one action at its end.
import type { JSX } from '@solidjs/web';
import { Show } from 'solid-js';
import { Icon, type IconName } from '../icon.tsx';
import styles from './settings-list.module.css';

export interface SettingsListProps {
  /** Names the list for screen readers when no heading above it does. */
  label?: string;
  children: JSX.Element;
}

export function SettingsList(props: SettingsListProps) {
  return (
    <ul class={styles.list} aria-label={props.label}>
      {props.children}
    </ul>
  );
}

export interface SettingsRowProps {
  name: JSX.Element;
  /** One quiet line under the name, as what the setting is now. */
  line?: JSX.Element;
  icon?: IconName;
  /** The one thing to do with the setting, such as a button or a link. */
  action?: JSX.Element;
}

export function SettingsRow(props: SettingsRowProps) {
  return (
    <li class={styles.row}>
      <span class={styles.lead}>
        <Show when={props.icon}>{(name) => <Icon name={name()} class={styles.icon} />}</Show>
        <span class={styles.text}>
          <span class={styles.name}>{props.name}</span>
          <Show when={props.line}>
            <span class={styles.line}>{props.line}</span>
          </Show>
        </span>
      </span>
      <Show when={props.action}>
        <span class={styles.action}>{props.action}</span>
      </Show>
    </li>
  );
}

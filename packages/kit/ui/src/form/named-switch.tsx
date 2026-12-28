// SPDX-License-Identifier: Apache-2.0
import { createUniqueId, Show } from 'solid-js';
import styles from './form.module.css';
import { Switch } from './switch.tsx';

export interface NamedSwitchProps {
  /** What is on or off, and never "Enable": "Single keys". */
  name: string;
  /** What changes with it. */
  line?: string;
  on: boolean;
  disabled?: boolean;
  onSwitch: (on: boolean) => void;
}

/** A switch with its name in front of it. The name switches it too. */
export function NamedSwitch(props: NamedSwitchProps) {
  const id = createUniqueId();
  const lineId = `${id}-line`;
  return (
    <div class={styles.namedSwitch}>
      <div class={styles.switchWords}>
        <label for={id}>{props.name}</label>
        <Show when={props.line}>
          <p id={lineId}>{props.line}</p>
        </Show>
      </div>
      <Switch id={id} on={props.on} disabled={props.disabled} describedBy={props.line ? lineId : undefined} onSwitch={props.onSwitch} />
    </div>
  );
}

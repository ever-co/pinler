// SPDX-License-Identifier: Apache-2.0
import styles from './form.module.css';

export interface SwitchProps {
  id?: string;
  /** The name, where no label is tied to its id. */
  label?: string;
  on: boolean;
  disabled?: boolean;
  describedBy?: string;
  onSwitch: (on: boolean) => void;
}

/** On or off. It always shows `on`: a click only asks, and whoever answers it changes `on`. */
export function Switch(props: SwitchProps) {
  return (
    <input
      type="checkbox"
      role="switch"
      class={styles.switch}
      id={props.id}
      aria-label={props.label}
      aria-describedby={props.describedBy}
      checked={props.on}
      disabled={props.disabled}
      onChange={({ currentTarget }) => {
        const wanted = currentTarget.checked;
        currentTarget.checked = props.on;
        props.onSwitch(wanted);
      }}
    />
  );
}

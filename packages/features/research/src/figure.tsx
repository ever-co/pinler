// SPDX-License-Identifier: Apache-2.0
import { Show } from 'solid-js';

/** One figure of a band: its name, its value, and what to know about it. */
export function Figure(props: { label: string; value: string; note?: string }) {
  return (
    <div>
      <dt>{props.label}</dt>
      <dd>
        <strong>{props.value}</strong>
        <Show when={props.note}>{(note) => <span>{note()}</span>}</Show>
      </dd>
    </div>
  );
}

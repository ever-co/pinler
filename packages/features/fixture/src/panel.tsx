// SPDX-License-Identifier: Apache-2.0
import type { PanelPlace, SidePanelProps } from '@ever-pinler/contract-feature';
import '@ever-pinler/kit-ui/assistant.css';
import { Link } from '@ever-pinler/kit-ui';
import { For, Show } from 'solid-js';

const places: [PanelPlace, string][] = [
  ['left', 'Place on left'],
  ['right', 'Place on right'],
  ['full', 'Expand panel'],
  ['closed', 'Close Ever SI'],
];

export default function Panel(props: SidePanelProps) {
  return (
    <Show when={props.place !== 'closed'}>
      <aside id="ever-si-panel" class="assistant-panel" aria-label="Ever SI">
        <p>About {props.project.name}</p>
        <For each={places}>
          {([place, label]) => (
            <button type="button" onClick={() => props.onPlace(place)}>
              {label}
            </button>
          )}
        </For>
        <Link href={`/projects/${props.project.id}/alerts`} onClick={() => props.onFollow()}>
          Open alerts
        </Link>
      </aside>
    </Show>
  );
}

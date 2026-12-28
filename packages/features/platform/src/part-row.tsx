// SPDX-License-Identifier: Apache-2.0
import { ErrorMessage, Switch } from '@ever-pinler/kit-ui';
import type { Module, Phase } from '@ever-pinler/runtime-api-client/platform';
import { mutation } from '@ever-pinler/runtime-data';
import type { JSX } from '@solidjs/web';
import { createSignal, createUniqueId, Show } from 'solid-js';
import { useParts } from './parts.ts';
import styles from './platform.module.css';
import { text } from './texts/texts.ts';

const phases: Record<Phase, 'preview' | 'retiring' | undefined> = {
  preview: 'preview',
  stable: undefined,
  retiring: 'retiring',
};

function PhaseNote(props: { phase: Phase }) {
  return <Show when={phases[props.phase]}>{(phase) => <span class="optional">{text(phase())}</span>}</Show>;
}

/** A switch that moves at once and goes back when the server refuses. */
function PartSwitch(props: PartRowProps) {
  const lockId = createUniqueId();
  const [wanted, setWanted] = createSignal(false);
  const { readAfterConflict } = useParts();
  const change = mutation({ run: (on: boolean) => props.onSwitch(on), onFailed: readAfterConflict });
  const shown = () => {
    if (change.working()) return wanted();
    return props.part.on;
  };
  function ask(on: boolean) {
    if (change.working()) return;
    setWanted(on);
    change.start(on);
  }
  const isLocked = () => props.part.on && props.part.lock !== null;
  return (
    <>
      <div class={styles.control}>
        <Switch
          label={props.part.title}
          on={shown()}
          disabled={isLocked()}
          describedBy={props.part.lock ? lockId : undefined}
          onSwitch={ask}
        />
      </div>
      <Show when={props.part.lock}>
        {(lock) => (
          <p id={lockId} class={styles.note}>
            {lock().sentence}
          </p>
        )}
      </Show>
      <div class={styles.below}>
        <ErrorMessage error={change.error()} />
      </div>
    </>
  );
}

export interface PartRowProps {
  part: Pick<Module, 'title' | 'summary' | 'phase' | 'on' | 'lock'>;
  /** For links that lead to this row. */
  id?: string;
  mayChange: boolean;
  onSwitch: (on: boolean) => Promise<unknown>;
  children?: JSX.Element;
}

/** A module or a plugin in its list. Who may change nothing reads whether it is on. */
export function PartRow(props: PartRowProps) {
  return (
    <li id={props.id} class={`plan-item ${styles.part}`} tabindex={props.id ? '-1' : undefined}>
      <div class={styles.words}>
        <h3>
          {props.part.title} <PhaseNote phase={props.part.phase} />
        </h3>
        <p>{props.part.summary}</p>
      </div>
      <Show
        when={props.mayChange}
        fallback={<span class={`muted ${styles.control}`}>{props.part.on ? text('on') : text('off')}</span>}
      >
        <PartSwitch {...props} />
      </Show>
      {props.children}
    </li>
  );
}

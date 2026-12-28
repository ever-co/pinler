// SPDX-License-Identifier: Apache-2.0
import { createSignal, onSettled, Show } from 'solid-js';
import { text } from '../texts/texts.ts';
import styles from './copy.module.css';

type Outcome = 'waiting' | 'copied' | 'refused';

/** Copies with the browser's clipboard. Without https, or without permission, the person copies by hand. */
function createCopy(value: () => string) {
  const [outcome, setOutcome] = createSignal<Outcome>('waiting');
  async function copy() {
    try {
      await navigator.clipboard.writeText(value());
      setOutcome('copied');
    } catch {
      setOutcome('refused');
    }
  }
  return { outcome, copy };
}

/** The most lines a text shows at once. A longer one scrolls. */
const mostLines = 12;

function ByHand(props: { label: string; value: string }) {
  let field: HTMLInputElement | HTMLTextAreaElement | undefined;
  onSettled(() => field?.select());
  const keep = (element: HTMLInputElement | HTMLTextAreaElement) => {
    field = element;
  };
  // A field of one line takes the line breaks out of a text.
  const lines = () => props.value.split('\n').length;
  return (
    <span class={styles.byHand}>
      <Show when={lines() > 1} fallback={<input ref={keep} readonly aria-label={props.label} value={props.value} />}>
        <textarea ref={keep} readonly aria-label={props.label} rows={Math.min(lines(), mostLines)} value={props.value} />
      </Show>
      <span role="status">{text('copyByHand')}</span>
    </span>
  );
}

/** A small button that copies a text the page does not show in full. */
export function CopyButton(props: { label: string; text: string }) {
  const { outcome, copy } = createCopy(() => props.text);
  return (
    <Show when={outcome() !== 'refused'} fallback={<ByHand label={props.label} value={props.text} />}>
      <button type="button" class="text-button" onClick={copy}>
        <Show when={outcome() === 'copied'} fallback={props.label}>
          {text('copied')}
        </Show>
      </button>
    </Show>
  );
}

export interface CopyFieldProps {
  label: string;
  value: string;
  /** The name of the button. Without it: "Copy" with the label in small letters. */
  copyLabel?: string;
  class?: string;
  type?: 'text' | 'password';
}

/** Says that the clipboard refused, once the field above can be copied by hand. */
function RefusedNote(props: { onShown: () => void }) {
  onSettled(() => props.onShown());
  return <p role="status">{text('copyByHand')}</p>;
}

/** A value to take along, with a button that copies it. */
export function CopyField(props: CopyFieldProps) {
  let field: HTMLInputElement | undefined;
  const { outcome, copy } = createCopy(() => props.value);
  const copyLabel = () => props.copyLabel ?? text('copy', { label: props.label.toLowerCase() });
  const isHidden = () => props.type === 'password';
  // A browser copies nothing out of a password field, so a hidden value shows when the clipboard refuses.
  const shownType = () => {
    if (outcome() === 'refused') {
      return 'text';
    }
    return props.type ?? 'text';
  };
  function offerByHand() {
    if (isHidden()) {
      field?.focus();
    }
  }
  return (
    <div class={props.class}>
      <label>
        {props.label}
        <input
          ref={(element) => {
            field = element;
          }}
          readonly
          type={shownType()}
          value={props.value}
          onFocus={(event) => event.currentTarget.select()}
        />
      </label>
      <button type="button" onClick={copy}>
        <Show when={outcome() === 'copied'} fallback={copyLabel()}>
          {text('copied')}
        </Show>
      </button>
      <Show when={outcome() === 'refused'}>
        <RefusedNote onShown={offerByHand} />
      </Show>
    </div>
  );
}

/** A new key or link, shown once, as plain text only when the clipboard refuses it. */
export function IssuedToken(props: { label: string; value: string; class?: string }) {
  return <CopyField label={props.label} value={props.value} class={props.class ?? styles.token} type="password" />;
}

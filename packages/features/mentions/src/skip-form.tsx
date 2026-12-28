// SPDX-License-Identifier: Apache-2.0
import { Field } from '@ever-pinler/kit-ui';
import { createSignal } from 'solid-js';
import { focusWhenShown } from './focus.ts';
import styles from './mentions.module.css';
import { prospectLimits } from './prospects.ts';
import { text } from './texts/texts.ts';

interface SkipFormProps {
  example: string;
  /** What the button that skips says. */
  label: string;
  working: boolean;
  onSkip: (reason: string) => void;
  onCancel: () => void;
}

/** Asks why a prospect or a pitch is set aside. Nothing is skipped without a reason. */
export function SkipForm(props: SkipFormProps) {
  const [reason, setReason] = createSignal('');
  const focusReason = focusWhenShown();
  function submit(event: SubmitEvent) {
    event.preventDefault();
    const typed = reason().trim();
    if (typed) props.onSkip(typed);
  }
  return (
    <form class={styles.inline} onSubmit={submit}>
      <Field label={text('whySkip')}>
        {(control) => (
          <input
            id={control.id}
            ref={focusReason}
            value={reason()}
            required
            maxlength={prospectLimits.skipReason}
            placeholder={props.example}
            onInput={(event) => setReason(event.currentTarget.value)}
          />
        )}
      </Field>
      <div class={styles.actions}>
        <button type="submit" disabled={props.working}>
          {props.working ? text('skipping') : props.label}
        </button>
        <button type="button" class="quiet" onClick={() => props.onCancel()}>
          {text('cancel')}
        </button>
      </div>
    </form>
  );
}

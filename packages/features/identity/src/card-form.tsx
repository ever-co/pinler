// SPDX-License-Identifier: Apache-2.0
// The fields of one mode of the sign-in card.
import { Icon } from '@ever-pinler/kit-ui';
import { Show } from 'solid-js';
import styles from './identity.module.css';
import { text } from './texts/texts.ts';

export type FormMode = 'signin' | 'signup' | 'magic' | 'forgot' | 'key';

const submitLabels = {
  signin: 'submitSignIn',
  signup: 'submitSignUp',
  magic: 'submitMagic',
  forgot: 'submitForgot',
  key: 'submitKey',
} as const;

export interface CardFormProps {
  mode: FormMode;
  busy: boolean;
  /** The address typed so far, kept from one mode to the next. */
  email: string;
  onEmail: (email: string) => void;
  onSubmit: (form: FormData) => void;
}

/** A form that is sent before the page script runs goes out as a POST, so no key or password lands in the address. */
export function CardForm(props: CardFormProps) {
  const isNew = () => props.mode === 'signup';
  const asksPassword = () => props.mode === 'signin' || props.mode === 'signup';
  const submit = (event: SubmitEvent) => {
    event.preventDefault();
    props.onSubmit(new FormData(event.currentTarget as HTMLFormElement));
  };
  return (
    <form method="post" class={styles.form} onSubmit={submit}>
      <Show
        when={props.mode !== 'key'}
        fallback={
          <label>
            {text('key')}
            <input type="password" name="token" required minlength="32" maxlength="512" autocomplete="current-password" />
          </label>
        }
      >
        <Show when={isNew()}>
          <label>
            {text('name')}
            <input name="name" autocomplete="name" required />
          </label>
        </Show>
        <label>
          {text('email')}
          <input
            name="email"
            type="email"
            autocomplete="email"
            required
            value={props.email}
            onInput={(event) => props.onEmail(event.currentTarget.value)}
          />
        </label>
        <Show when={asksPassword()}>
          <label>
            {text('password')}
            <input
              type="password"
              name="password"
              required
              minlength={isNew() ? '12' : undefined}
              maxlength="128"
              autocomplete={isNew() ? 'new-password' : 'current-password'}
            />
          </label>
        </Show>
      </Show>
      <button class="primary" type="submit" disabled={props.busy}>
        {props.busy ? text('wait') : text(submitLabels[props.mode])}
        <Icon name="arrow-right" />
      </button>
    </form>
  );
}

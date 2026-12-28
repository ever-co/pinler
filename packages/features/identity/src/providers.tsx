// SPDX-License-Identifier: Apache-2.0
// The buttons of the servers a person signs in at: Ever ID first, with its two logo pictures, then the others.
import type { SignIn } from '@ever-pinler/runtime-web-client';
import { For, Show } from 'solid-js';
import { EverIdWord, EverStar } from './ever-id.tsx';
import styles from './identity.module.css';
import { text } from './texts/texts.ts';

const providerNames = ['google', 'github', 'facebook', 'linkedin'] as const;

type Known = (typeof providerNames)[number];

const isKnown = (id: string): id is Known => providerNames.some((known) => known === id);

/** The name of a provider as people know it. */
export function providerName(id: string): string {
  return isKnown(id) ? text(id) : id;
}

export interface ProvidersProps {
  methods: SignIn['methods'];
  busy: boolean;
  /** Opens a provider; `registration` opens the registration form of Ever ID. */
  onOpen: (provider: string, registration: boolean) => void;
}

/** Ever ID, the other providers, and the line that leads to the form below them. */
export function Providers(props: ProvidersProps) {
  return (
    <div class={styles.methods}>
      <Show when={props.methods.everId}>
        <button
          type="button"
          class={`primary ${styles.wide}`}
          disabled={props.busy}
          aria-label={text('signInWithEverId')}
          onClick={() => props.onOpen('ever-id', false)}
        >
          <EverStar class={styles.star} />
          {text('signInWith')}
          <EverIdWord class={styles.wordmark} />
        </button>
        <button type="button" class={styles.wide} disabled={props.busy} onClick={() => props.onOpen('ever-id', true)}>
          {text('createEverId')}
        </button>
      </Show>
      <Show when={props.methods.social.length > 0}>
        <div class={styles.social}>
          <For each={props.methods.social}>
            {(id) => (
              <button
                type="button"
                disabled={props.busy}
                aria-label={text('signInWithProvider', { provider: providerName(id) })}
                onClick={() => props.onOpen(id, false)}
              >
                {providerName(id)}
              </button>
            )}
          </For>
        </div>
      </Show>
      <Show when={props.methods.emailPassword}>
        <span class={styles.or}>{text('orEmail')}</span>
      </Show>
    </div>
  );
}

// SPDX-License-Identifier: Apache-2.0
import { ApiError } from '@ever-pinler/runtime-api-client';
import { createContext, Show, useContext } from 'solid-js';
import { text } from '../texts/texts.ts';

/** Ends a session that does not count any more and opens the sign-in screen. The frame provides it. */
export const ReconnectContext = createContext<() => void>(() => window.location.reload());

const signedOut = 401;

/** Why something did not work, in the words of the server. Draws nothing without an error. */
export function ErrorMessage(props: { error: unknown }) {
  const reconnect = useContext(ReconnectContext);
  const message = () => {
    if (props.error instanceof Error) return props.error.message;
    return text('requestFailed');
  };
  const sessionEnded = () => props.error instanceof ApiError && props.error.status === signedOut;
  return (
    <Show when={props.error}>
      <div class="notice error" role="alert">
        {message()}{' '}
        <Show when={sessionEnded()}>
          <button type="button" class="text-button" onClick={() => reconnect()}>
            {text('reconnect')}
          </button>
        </Show>
      </div>
    </Show>
  );
}

/** Stands where a part of the page failed to load or to draw. The rest of the page goes on. */
export function BrokenPart(props: { onRetry: () => void }) {
  return (
    <div class="notice error" role="alert">
      {text('partFailed')}{' '}
      <button type="button" class="text-button" onClick={() => props.onRetry()}>
        {text('tryAgain')}
      </button>
    </div>
  );
}

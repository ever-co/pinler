// SPDX-License-Identifier: Apache-2.0
import { ErrorMessage } from '@ever-pinler/kit-ui';
import type { Query } from '@ever-pinler/runtime-data';
import type { JSX } from '@solidjs/web';
import { Show } from 'solid-js';
import { text } from '../texts/texts.ts';

/** How many items of a list an answer names. Its page has the rest. */
export const mostNamed = 8;

/** What an answer stands on: a line while it is read, why it could not be, or what was found. */
export function Read<Found>(props: { from: Query<Found>; children: (found: () => Found) => JSX.Element }) {
  return (
    <>
      <ErrorMessage error={props.from.error()} />
      <Show when={props.from.loading()}>
        <p role="status">{text('readingResearch')}</p>
      </Show>
      <Show when={props.from.data()}>{(found) => props.children(found as () => Found)}</Show>
    </>
  );
}

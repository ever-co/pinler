// SPDX-License-Identifier: Apache-2.0
// A page opened by a link someone shared: see `shared-reader.ts` for what reaches the server.
import { DataScope } from '@ever-pinler/runtime-data';
import type { JSX } from '@solidjs/web';
import { createSignal, onCleanup, Show } from 'solid-js';
import { type ReadShared, readerFor, tokenOf } from './shared-reader.ts';

/**
 * Draws `children` with a reader for the token after `#`, built anew with nothing kept whenever that part changes. A
 * part without the shape the page expects draws `refused` and reads nothing. The page brings its own sentences.
 */
export function SharedPage(props: { shape: RegExp; refused: JSX.Element; children: (read: ReadShared) => JSX.Element }) {
  const [token, setToken] = createSignal(tokenOf());
  const follow = () => setToken(tokenOf());
  window.addEventListener('hashchange', follow);
  onCleanup(() => window.removeEventListener('hashchange', follow));
  const shapedToken = () => {
    const current = token();
    if (props.shape.test(current)) return current;
    return undefined;
  };
  return (
    <Show when={shapedToken()} keyed fallback={props.refused}>
      {(current) => <DataScope keepNothing>{props.children(readerFor(current))}</DataScope>}
    </Show>
  );
}

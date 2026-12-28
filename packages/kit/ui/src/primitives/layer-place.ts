// SPDX-License-Identifier: Apache-2.0
import { createContext } from 'solid-js';

/**
 * Where a layer is put that opens from inside another one. A drawer hides everything outside itself from screen readers,
 * so what opens from it has to stand in it. Everywhere else a layer stands at the end of the page.
 */
export const LayerPlace = createContext<() => HTMLElement | undefined>(() => undefined);

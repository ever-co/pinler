// SPDX-License-Identifier: Apache-2.0
/** Keeps one thing to do for when a layer is closed, and does it once. */
export function createNext() {
  let kept: (() => void) | undefined;
  return {
    keep(what: () => void) {
      kept = what;
    },
    run() {
      const what = kept;
      kept = undefined;
      what?.();
    },
  };
}

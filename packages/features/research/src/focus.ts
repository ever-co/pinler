// SPDX-License-Identifier: Apache-2.0

/**
 * Gives the focus to the control with this id once the part that held the focus is gone or drawn again. When that control
 * is gone as well, the part `instead` takes it. Somebody who went on meanwhile keeps their place.
 */
export function keepFocus(id: string, instead?: string) {
  requestAnimationFrame(() => {
    if (document.activeElement && document.activeElement !== document.body) return;
    const next = document.getElementById(id) ?? document.getElementById(instead ?? '');
    next?.focus();
  });
}

// SPDX-License-Identifier: Apache-2.0
/** Whether a click opens one of the entries here. One that opens a link somewhere else leaves everything as it is. */
export function opensHere(event: MouseEvent, entries: string): boolean {
  const isEntry = event.target instanceof Element && event.target.closest(entries) !== null;
  return isEntry && event.button === 0 && !(event.ctrlKey || event.metaKey || event.shiftKey || event.altKey);
}

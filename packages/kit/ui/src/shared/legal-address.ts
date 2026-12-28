// SPDX-License-Identifier: Apache-2.0

/** An address a browser opens as a page, http or https, written in full; anything else is not shown. */
export function legalAddress(value: string | undefined): string | undefined {
  const address = value?.trim();
  if (!address) return undefined;
  if (!URL.canParse(address)) return undefined;
  const { protocol, href } = new URL(address);
  const opensInBrowser = protocol === 'https:' || protocol === 'http:';
  if (!opensInBrowser) return undefined;
  return href;
}

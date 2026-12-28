// SPDX-License-Identifier: Apache-2.0

/** An address that may become a link. Answers of other services can name anything, `javascript:` included. */
export function safeUrl(raw?: string): string | undefined {
  if (!raw || !URL.canParse(raw)) return undefined;
  const url = new URL(raw);
  const isWebPage = url.protocol === 'http:' || url.protocol === 'https:';
  if (!isWebPage) return undefined;
  return url.href;
}

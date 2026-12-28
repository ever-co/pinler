// SPDX-License-Identifier: Apache-2.0
// A page opened by a link someone shared. Its token stands after `#`, which the browser never sends: it reaches the
// server only as a header of the page's own calls, without cookie and without referrer, so no address the server or a
// proxy writes down holds it. What was read for one token is dropped when the part after `#` changes.
import { ApiError, failureTexts } from '@ever-pinler/runtime-api-client';

/** Reads an address of this app's server with the token of the page. */
export type ReadShared = <Answer>(address: string, signal?: AbortSignal) => Promise<Answer>;

// The kind of credential the header names, a word of HTTP that no person reads.
const scheme = 'Bearer';

/** The part of the address after `#`. */
export const tokenOf = () => window.location.hash.slice(1);

function messageOf(value: unknown): string {
  if (!value || typeof value !== 'object') return failureTexts.refused;
  const { message } = value as { message?: unknown };
  if (typeof message === 'string') return message;
  return failureTexts.refused;
}

async function readValue(response: Response): Promise<unknown> {
  try {
    return await response.json();
  } catch {
    return undefined;
  }
}

async function send(address: string, init: RequestInit): Promise<Response> {
  try {
    return await fetch(address, init);
  } catch (cause) {
    if (init.signal?.aborted) throw cause;
    throw new ApiError(failureTexts.noAnswer, 0, { cause });
  }
}

/** A reader that sends `token` as a header and nothing else of the browser. */
export function readerFor(token: string): ReadShared {
  return async <Answer>(address: string, signal?: AbortSignal) => {
    const init: RequestInit = {
      headers: { Authorization: `${scheme} ${token}` },
      credentials: 'omit',
      referrerPolicy: 'no-referrer',
      cache: 'no-store',
    };
    if (signal) init.signal = signal;
    const response = await send(address, init);
    const value = await readValue(response);
    if (!response.ok) throw new ApiError(messageOf(value), response.status);
    return value as Answer;
  };
}

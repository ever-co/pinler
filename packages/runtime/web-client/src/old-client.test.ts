// SPDX-License-Identifier: Apache-2.0
// Every rule of the old `apps/web/src/lib/client.ts`, line by line, held by the calls of the new app: the routes on the
// app host (this package) and the API (`@ever-pinler/runtime-api-client`, which both build on). Two sentences of the old
// relay in front of the API (`app/api/research/[...segments]/route.ts:30-38`) belong to the client now.
import { ApiError, callApi, type Page, readAll, whenSessionEnds } from '@ever-pinler/runtime-api-client';
import { afterEach, describe, expect, test, vi } from 'vitest';
import { chooseWorkspace, endSession, readWorkspaces } from './index.ts';

const answers = vi.fn<typeof fetch>();
vi.stubGlobal('fetch', answers);
afterEach(() => answers.mockReset());

function answer(body: string | null, status = 200) {
  answers.mockResolvedValueOnce(new Response(body, { status }));
}

function sentRequest(): RequestInit {
  const init = answers.mock.calls[0]?.[1];
  if (!init) throw new Error('Nothing was sent.');
  return init;
}

async function refusalOf(call: Promise<unknown>): Promise<ApiError> {
  const outcome = await call.then(
    () => undefined,
    (cause: unknown) => cause,
  );
  if (!(outcome instanceof ApiError)) throw new Error('The call was not refused.');
  return outcome;
}

describe('a request (client.ts:11-27)', () => {
  test('always says it sends JSON, and a request key only when there is one (18-19)', async () => {
    answer('{}');
    await chooseWorkspace('t1');
    expect(sentRequest().headers).toEqual({ 'Content-Type': 'application/json' });
    answers.mockReset();
    answer('{}');
    await callApi('projects', { method: 'POST', body: {}, requestKey: 'k-1' });
    expect(sentRequest().headers).toEqual({ 'Content-Type': 'application/json', 'Idempotency-Key': 'k-1' });
  });

  test('carries the cookie of this site and is never answered from a cache (22-24)', async () => {
    answer('{"workspaces":[]}');
    await readWorkspaces();
    expect(sentRequest()).toMatchObject({ method: 'GET', credentials: 'same-origin', cache: 'no-store' });
  });

  test('hands on the signal that ends it (25)', async () => {
    const leaving = new AbortController();
    answer('{"workspaces":[]}');
    await readWorkspaces(leaving.signal);
    expect(sentRequest().signal).toBe(leaving.signal);
  });

  test('has a body only when there is one, written as JSON (26)', async () => {
    answer('{"workspaces":[]}');
    await readWorkspaces();
    expect(sentRequest().body).toBeUndefined();
    answers.mockReset();
    answer('{}');
    await chooseWorkspace('t1');
    expect(sentRequest().body).toBe('{"tenant":"t1"}');
  });
});

describe('an answer (client.ts:28-41)', () => {
  test.each([
    ['message', '{"message":"Choose a market."}', 'Choose a market.'],
    ['detail without message', '{"detail":"Choose one of them."}', 'Choose one of them.'],
    ['detail when message is null', '{"message":null,"detail":"Choose one of them."}', 'Choose one of them.'],
    ['a list, joined', '{"detail":["Choose a market","Choose a language"]}', 'Choose a market. Choose a language'],
    ['neither', '{"code":"bad"}', 'This request could not be completed.'],
    ['a message that is no text', '{"message":42}', 'This request could not be completed.'],
    ['a list as the whole answer', '["Choose a market"]', 'This request could not be completed.'],
    ['no JSON at all', '<html>', 'This request could not be completed.'],
    ['nothing', null, 'This request could not be completed.'],
  ])('a refusal reads its sentence from %s, and keeps its status (29-38)', async (_case, body, sentence) => {
    answer(body, 409);
    const refusal = await refusalOf(chooseWorkspace('t1'));
    expect(refusal.message).toBe(sentence);
    expect(refusal.status).toBe(409);
  });

  test('an empty answer is nothing (28, 40)', async () => {
    answer(null, 204);
    await expect(callApi('projects/p1', { method: 'DELETE' })).resolves.toBeNull();
    answer(null, 204);
    await expect(endSession()).resolves.toBe('/');
  });

  test('an answer that is no JSON says so, as the relay did with a 502 (route.ts:30-31)', async () => {
    answer('<html>');
    const refusal = await refusalOf(readWorkspaces());
    expect(refusal.message).toBe('The research API returned an unexpected response.');
  });

  test('no answer at all says so, as the relay did with a 503 (route.ts:37-38)', async () => {
    answers.mockRejectedValueOnce(new TypeError('Failed to fetch'));
    const refusal = await refusalOf(readWorkspaces());
    expect(refusal).toMatchObject({ status: 0, message: 'Unable to reach the research API.' });
  });

  test('a call the screen ended stays ended, with no sentence (25)', async () => {
    const leaving = new AbortController();
    leaving.abort();
    const stopped = new DOMException('Stopped', 'AbortError');
    answers.mockRejectedValueOnce(stopped);
    await expect(readWorkspaces(leaving.signal)).rejects.toBe(stopped);
  });

  test('an ended session is told to the shell, which shows "Reconnect" (components/shared.tsx:25-35)', async () => {
    const listener = vi.fn();
    const stop = whenSessionEnds(listener);
    answer('{"message":"Reconnect to your workspace."}', 401);
    const refusal = await refusalOf(readWorkspaces());
    expect(refusal).toMatchObject({ status: 401, message: 'Reconnect to your workspace.' });
    expect(listener).toHaveBeenCalledOnce();
    stop();
  });
});

describe('a list read to its end (client.ts:42-57)', () => {
  const items = (count: number, from = 0) => Array.from({ length: count }, (_, index) => from + index);

  function pagesOf(total: number) {
    return vi.fn(async ({ limit, offset }: Page) => items(Math.max(0, Math.min(limit, total - offset)), offset));
  }

  test('asks for pages of 100 until a short page (45-55)', async () => {
    const readPage = pagesOf(250);
    await expect(readAll(readPage)).resolves.toEqual(items(250));
    expect(readPage.mock.calls.map(([page]) => page)).toEqual([
      { limit: 100, offset: 0 },
      { limit: 100, offset: 100 },
      { limit: 100, offset: 200 },
    ]);
  });

  test('asks once more after a full last page, and takes the empty one as the end (55)', async () => {
    const readPage = pagesOf(200);
    await expect(readAll(readPage)).resolves.toHaveLength(200);
    expect(readPage).toHaveBeenCalledTimes(3);
  });

  test('a short first page is the whole list (55)', async () => {
    const readPage = pagesOf(0);
    await expect(readAll(readPage)).resolves.toEqual([]);
    expect(readPage).toHaveBeenCalledOnce();
  });

  test('a refused page refuses the whole list (47-53)', async () => {
    const refusal = new ApiError('Reconnect to your workspace.', 401);
    const readPage = vi.fn(async ({ offset }: Page) => {
      if (offset > 0) throw refusal;
      return items(100);
    });
    await expect(readAll(readPage)).rejects.toBe(refusal);
  });
});

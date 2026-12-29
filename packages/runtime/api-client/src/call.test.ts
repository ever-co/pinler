// SPDX-License-Identifier: Apache-2.0
import { afterEach, expect, test, vi } from 'vitest';
import {
  ApiError,
  call,
  callApi,
  openInWorkspace,
  type Page,
  readAll,
  whenMembershipEnds,
  whenModuleIsOff,
  whenSessionEnds,
  whenWorkspaceChanges,
  whenWorkspaceReturns,
} from './index.ts';

const answers = vi.fn<typeof fetch>();
vi.stubGlobal('fetch', answers);
afterEach(() => answers.mockReset());

function answer(body: string, status = 200) {
  answers.mockResolvedValueOnce(new Response(body, { status }));
}

test('sends JSON with the cookie, the request key and no cache', async () => {
  answer('{"id":"p1"}');
  await callApi('projects', { method: 'POST', body: { name: 'Example shop' }, requestKey: 'once' });
  expect(answers).toHaveBeenCalledWith('/api/v1/projects', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json', 'Idempotency-Key': 'once' },
    credentials: 'same-origin',
    cache: 'no-store',
    body: '{"name":"Example shop"}',
  });
});

test('names the workspace the app was opened in with every call', async () => {
  const named = () => new Headers(answers.mock.lastCall?.[1]?.headers).get('X-Pinler-Page-Workspace');
  openInWorkspace('user:ines');
  answer('[]');
  await callApi('projects');
  expect(named()).toBe('user:ines');
  openInWorkspace(undefined);
  answer('[]');
  await callApi('projects');
  expect(named()).toBeNull();
});

test('tells when this browser works in another workspace, or the person is in it no longer', async () => {
  const [onChange, onEnd] = [vi.fn(), vi.fn()];
  const stop = [whenWorkspaceChanges(onChange), whenMembershipEnds(onEnd)];
  answer('{"code":"workspace_changed","message":"Load the page again."}', 409);
  await expect(callApi('projects')).rejects.toThrow('Load the page again.');
  expect([onChange.mock.calls.length, onEnd.mock.calls.length]).toEqual([1, 0]);
  const left = '{"code":"not_a_member","message":"You are not a member of this workspace."}';
  answer(left, 403);
  await expect(call('/api/workspace', { method: 'POST' })).rejects.toThrow();
  expect(onEnd, 'only the choice was refused').not.toHaveBeenCalled();
  answer(left, 403);
  await expect(callApi('projects')).rejects.toThrow();
  expect(onEnd).toHaveBeenCalledOnce();
  for (const one of stop) one();
});

test('tells once when this browser is back in the workspace of the page', async () => {
  const onReturn = vi.fn();
  const stop = whenWorkspaceReturns(onReturn);
  answer('{"code":"workspace_changed","message":"Load the page again."}', 409);
  await expect(callApi('projects')).rejects.toThrow();
  answer('{}');
  await call('/api/boot');
  expect(onReturn, 'only the API compares the workspaces').not.toHaveBeenCalled();
  for (const _ of ['back', 'as before']) {
    answer('[]');
    await callApi('projects');
  }
  expect(onReturn).toHaveBeenCalledOnce();
  stop();
});

test.each([
  ['{"message":"Choose a market."}', 'Choose a market.'],
  ['{"message":["Choose a market","Choose a language"]}', 'Choose a market. Choose a language'],
  ['{"detail":"Choose one of them."}', 'Choose one of them.'],
  ['{}', 'This request could not be completed.'],
  ['<html>', 'This request could not be completed.'],
])('shows the reason of a refusal: %s', async (body, sentence) => {
  answer(body, 422);
  const refusal = await call('/api/boot').catch((cause: unknown) => cause);
  expect(refusal).toBeInstanceOf(ApiError);
  expect(refusal).toMatchObject({ status: 422, message: sentence });
});

test('says when no answer came', async () => {
  answers.mockRejectedValueOnce(new TypeError('Failed to fetch'));
  await expect(call('/api/boot')).rejects.toMatchObject({ status: 0, message: 'Unable to reach the research API.' });
});

test('says when the answer is no JSON, and takes an empty one', async () => {
  answer('<html>');
  await expect(call('/api/boot')).rejects.toThrow('The research API returned an unexpected response.');
  answers.mockResolvedValueOnce(new Response(null, { status: 204 }));
  await expect(call('/api/session')).resolves.toBeNull();
});

test('leaves a stopped call alone', async () => {
  const leaving = new AbortController();
  leaving.abort();
  const stopped = new DOMException('Stopped', 'AbortError');
  answers.mockRejectedValueOnce(stopped);
  await expect(call('/api/boot', { signal: leaving.signal })).rejects.toBe(stopped);
});

test('reads a list until a short page', async () => {
  const readPage = vi.fn(async ({ offset }: Page) => {
    if (offset === 0) return Array.from({ length: 100 }, (_, index) => index);
    return [100];
  });
  await expect(readAll(readPage)).resolves.toHaveLength(101);
  expect(readPage.mock.calls).toEqual([[{ limit: 100, offset: 0 }], [{ limit: 100, offset: 100 }]]);
});

test('tells when the session has ended, until nobody listens', async () => {
  const listener = vi.fn();
  const stop = whenSessionEnds(listener);
  answer('{"message":"Reconnect to your workspace."}', 401);
  await expect(callApi('projects')).rejects.toMatchObject({ status: 401 });
  expect(listener).toHaveBeenCalledOnce();
  stop();
  answer('{}', 401);
  await expect(callApi('projects')).rejects.toMatchObject({ status: 401 });
  expect(listener).toHaveBeenCalledOnce();
});

test('tells when a module is off, and the refusal carries the word for it', async () => {
  const listener = vi.fn();
  const stop = whenModuleIsOff(listener);
  answer('{"code":"forbidden","message":"Only an owner can do this."}', 403);
  await expect(callApi('words')).rejects.toMatchObject({ code: 'forbidden' });
  expect(listener).not.toHaveBeenCalled();
  answer('{"code":"module_off","message":"This module is switched off here."}', 403);
  await expect(callApi('words')).rejects.toMatchObject({
    status: 403,
    code: 'module_off',
    message: 'This module is switched off here.',
  });
  expect(listener).toHaveBeenCalledOnce();
  stop();
});

test('names the fields that were refused, and leaves out what is no such answer', async () => {
  const problem = { path: 'limit', message: 'It must be 100 or less.' };
  answer(JSON.stringify({ message: 'Some values are not right.', errors: [problem, 'limit', { path: 1 }] }), 400);
  await expect(callApi('platform/plugins')).rejects.toMatchObject({ status: 400, problems: [problem] });
  answer('{"message":"Not yours."}', 403);
  await expect(callApi('platform/plugins')).rejects.toMatchObject({ problems: [] });
});

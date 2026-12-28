// SPDX-License-Identifier: Apache-2.0
import { afterEach, expect, test, vi } from 'vitest';
import { ApiError } from '../call.ts';
import { askChat, type ChatFrame, frameOf, splitEvents } from './index.ts';

afterEach(() => vi.unstubAllGlobals());

test('a stream is cut into whole events, and the start of the next one waits for the rest', () => {
  const { events, rest } = splitEvents('event: delta\ndata: {"a":1}\n\nevent: done\r\ndata: {}\r\n\r\nevent: del');
  expect(events).toEqual([
    { name: 'delta', data: '{"a":1}' },
    { name: 'done', data: '{}' },
  ]);
  expect(rest).toBe('event: del');
});

test('an event becomes its frame, and one this app does not know is left out', () => {
  expect(frameOf({ name: 'delta', data: '{"messageId":"m-2","text":"Two "}' })).toEqual({
    kind: 'delta',
    messageId: 'm-2',
    text: 'Two ',
  });
  expect(frameOf({ name: 'done', data: '{}' })).toEqual({ kind: 'done' });
  expect(frameOf({ name: 'ping', data: '{}' })).toBeUndefined();
  expect(frameOf({ name: 'delta', data: 'not json' })).toBeUndefined();
});

test('a question sends the stream header and hands each frame over as it comes, even cut in two', async () => {
  const pieces = ['event: delta\ndata: {"messageId":"m","text":"Hel', 'lo"}\n\nevent: done\ndata: {}\n\n'];
  const body = new ReadableStream({
    start(controller) {
      for (const piece of pieces) controller.enqueue(new TextEncoder().encode(piece));
      controller.close();
    },
  });
  const fetched = vi.fn(async () => new Response(body, { status: 200 }));
  vi.stubGlobal('fetch', fetched);
  const frames: ChatFrame[] = [];
  await askChat('c-1', { text: 'Hello' }, (frame) => frames.push(frame));
  expect(frames).toEqual([{ kind: 'delta', messageId: 'm', text: 'Hello' }, { kind: 'done' }]);
  const [address, init] = fetched.mock.calls[0] as unknown as [string, RequestInit];
  expect(address).toBe('/api/v1/chats/c-1/messages');
  expect(init.headers).toMatchObject({ Accept: 'text/event-stream' });
  expect(init.body).toBe('{"text":"Hello"}');
});

test('a refusal is thrown with the sentence of the server', async () => {
  const refusal = { code: 'no_model', message: 'Connect a model first.' };
  vi.stubGlobal('fetch', vi.fn(async () => Response.json(refusal, { status: 409 })));
  const asked = askChat('c-1', { text: 'Hello' }, () => undefined);
  await expect(asked).rejects.toBeInstanceOf(ApiError);
  await expect(asked).rejects.toMatchObject({ status: 409, code: 'no_model', message: 'Connect a model first.' });
});

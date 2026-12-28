// SPDX-License-Identifier: Apache-2.0
import { afterEach, expect, expectTypeOf, test, vi } from 'vitest';
import { addWord, listWords, orderPrint, readPicture, readWord, removeWord } from './example/client/calls.ts';
import type { WordState, WordView } from './example/client/types.ts';
import { operation } from './operation.ts';

const answers = vi.fn<typeof fetch>();
vi.stubGlobal('fetch', answers);
afterEach(() => answers.mockReset());

const word: WordView = { id: 'w 1', text: 'Bicycle', state: 'new' };

function lastCall() {
  const [address, init] = answers.mock.lastCall ?? [];
  const headers = new Headers(init?.headers);
  return { address, method: init?.method, body: init?.body, key: headers.get('Idempotency-Key'), signal: init?.signal };
}

test('an operation without any input is called by its name', async () => {
  answers.mockResolvedValueOnce(Response.json([word]));
  await expect(listWords()).resolves.toEqual([word]);
  expect(lastCall()).toMatchObject({ address: '/api/v1/words', method: 'GET', body: undefined, key: null });
});

test('a query holds what is given and leaves out the rest', async () => {
  answers.mockResolvedValueOnce(Response.json([]));
  const { signal } = new AbortController();
  await listWords({ query: { limit: 100, offset: 0, state: undefined }, signal });
  expect(lastCall()).toMatchObject({ address: '/api/v1/words?limit=100&offset=0', signal });
});

test('a list in a query is sent as the same name several times', async () => {
  answers.mockResolvedValueOnce(Response.json([]));
  interface Shape {
    parameters: { query: { state: string[] } };
    responses: { 200: { content: { 'application/json': string[] } } };
  }
  const find = operation<Shape>('GET', '/v1/words');
  await find({ query: { state: ['new', 'a&b'] } });
  expect(lastCall().address).toBe('/api/v1/words?state=new&state=a%26b');
});

test('a value in the address cannot change the address', async () => {
  answers.mockResolvedValueOnce(Response.json(word));
  await readWord({ path: { id: '../users?x=1' } });
  expect(lastCall().address).toBe('/api/v1/words/..%2Fusers%3Fx%3D1');
  expect(() => readWord({ path: { id: '' } })).toThrow('needs a value for "id"');
});

test('a body goes out as JSON, with the key of the request', async () => {
  answers.mockResolvedValueOnce(Response.json(word, { status: 201 }));
  await expect(addWord({ body: { text: 'Bicycle' }, requestKey: 'once' })).resolves.toEqual(word);
  expect(lastCall()).toMatchObject({ address: '/api/v1/words', method: 'POST', body: '{"text":"Bicycle"}', key: 'once' });
});

test('an answer without a body is nothing', async () => {
  answers.mockResolvedValueOnce(new Response(null, { status: 204 }));
  await expect(removeWord({ path: { id: word.id } })).resolves.toBeNull();
  expect(lastCall()).toMatchObject({ address: '/api/v1/words/w%201', method: 'DELETE' });
});

// A browser shortens `/v1/words/../orders` to `/v1/orders`, and these values can come from a link somebody prepared.
test.each(['', '.', '..'])('a value that would change the address is refused before anything is sent: "%s"', (id) => {
  expect(() => readWord({ path: { id } })).toThrow('needs a value for "id"');
  expect(() => orderPrint({ path: { id }, body: { copies: 1 }, requestKey: 'once' })).toThrow('needs a value for "id"');
  expect(answers).not.toHaveBeenCalled();
});

test.each(['...', '%2e%2e', 'a/../b', '..\\', '?a=1#b'])('any other value stays one part of the address: "%s"', async (id) => {
  answers.mockResolvedValueOnce(Response.json(word));
  await readWord({ path: { id } });
  const { pathname, search, hash } = new URL(String(answers.mock.calls[0]?.[0]), 'http://127.0.0.1');
  expect(pathname).toBe(`/api/v1/words/${encodeURIComponent(id)}`);
  expect(search + hash).toBe('');
});

test('a page or a file is given by its address, and nothing is asked', () => {
  expect(readPicture({ path: { id: word.id } })).toBe('/api/v1/words/w%201/picture.svg');
  expect(() => readPicture({ path: { id: '..' } })).toThrow('needs a value for "id"');
  expect(answers).not.toHaveBeenCalled();
});

test('a refusal is an error with the sentence of the server', async () => {
  answers.mockResolvedValueOnce(Response.json({ detail: 'Enter a word.' }, { status: 400 }));
  await expect(addWord({ body: { text: '' } })).rejects.toMatchObject({ status: 400, message: 'Enter a word.' });
});

// The compiler checks this test: a line that is wrongly accepted fails the type check.
test('the description decides what a call takes and gives', () => {
  expectTypeOf(listWords).returns.resolves.toEqualTypeOf<WordView[]>();
  expectTypeOf(orderPrint).returns.resolves.toEqualTypeOf<WordView>();
  expectTypeOf(removeWord).returns.resolves.toEqualTypeOf<null>();
  expectTypeOf<WordState>().toEqualTypeOf<'new' | 'measured'>();
  expectTypeOf<WordView['length']>().toEqualTypeOf<number | null | undefined>();
  const refused = [
    // @ts-expect-error the address needs an id
    () => readWord(),
    // @ts-expect-error there is no such filter
    () => listWords({ query: { colour: 'red' } }),
    // @ts-expect-error the state is one of two words
    () => listWords({ query: { state: 'old' } }),
    // @ts-expect-error a word needs its text
    () => addWord({ body: {} }),
    // @ts-expect-error the server does not read a key here
    () => removeWord({ path: { id: 'w1' }, requestKey: 'once' }),
    // @ts-expect-error the server wants a key here
    () => orderPrint({ path: { id: 'w1' }, body: { copies: 1 } }),
  ];
  expect(refused).toHaveLength(6);
});

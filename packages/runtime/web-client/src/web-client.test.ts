// SPDX-License-Identifier: Apache-2.0
import { afterEach, expect, test, vi } from 'vitest';
import { endSession, readBoot } from './index.ts';

const boot = { session: 'key', modules: ['platform'] };
const answers = vi.fn<typeof fetch>();
vi.stubGlobal('fetch', answers);
afterEach(() => answers.mockReset());

test('the boot document comes from the page once, then from the server', async () => {
  const element = { textContent: JSON.stringify(boot), remove: vi.fn() };
  const find = vi.fn().mockReturnValueOnce(element).mockReturnValue(null);
  vi.stubGlobal('document', { getElementById: find });
  await expect(readBoot()).resolves.toEqual(boot);
  expect(element.remove).toHaveBeenCalledOnce();
  expect(answers).not.toHaveBeenCalled();
  answers.mockResolvedValueOnce(Response.json({ ...boot, session: 'none' }));
  await expect(readBoot()).resolves.toMatchObject({ session: 'none' });
  expect(answers.mock.calls[0]?.[0]).toBe('/api/boot');
});

test('a page without the document asks the server', async () => {
  vi.stubGlobal('document', { getElementById: () => ({ textContent: 'null', remove() {} }) });
  answers.mockResolvedValueOnce(Response.json(boot));
  await expect(readBoot()).resolves.toEqual(boot);
});

test('signing out opens the address the server names, else the start', async () => {
  answers.mockResolvedValueOnce(Response.json({ url: 'https://id.example.com/out' }));
  await expect(endSession()).resolves.toBe('https://id.example.com/out');
  answers.mockResolvedValueOnce(new Response(null, { status: 204 }));
  await expect(endSession()).resolves.toBe('/');
});

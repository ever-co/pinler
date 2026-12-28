// SPDX-License-Identifier: Apache-2.0
import * as api from '@ever-pinler/runtime-api-client/api';
import { afterEach, expect, test, vi } from 'vitest';

const answers = vi.fn<typeof fetch>();
vi.stubGlobal('fetch', answers);
afterEach(() => answers.mockReset());

test('a feature calls an operation of the API through the generated client', async () => {
  const modules = [
    { id: 'notes', lock: null, on: true, phase: 'stable', summary: 'keeps notes', title: 'notes', version: '1.0.0' },
  ];
  answers.mockResolvedValueOnce(Response.json(modules));
  await expect(api.listModules()).resolves.toEqual(modules);
  expect(answers).toHaveBeenCalledWith('/api/v1/platform/modules', expect.objectContaining({ method: 'GET' }));
});

test('the client offers a feature no operation that is closed to a browser', () => {
  const offered = Object.keys(api);
  expect(offered).toContain('listModules');
  expect(offered).not.toContain('getMe');
  expect(offered).not.toContain('listSeams');
  expect(offered).not.toContain('listTools');
});

// SPDX-License-Identifier: Apache-2.0
import { expect, test } from 'vitest';
import { newsSearch } from './news.ts';
import { supplierFor } from './suppliers.ts';
import { videoReading } from './video-articles.ts';
import { videoSearch } from './videos.ts';

const ready = { capabilities: ['rank'], configured: true, enabled: true };

test('the video search uses the first connected and enabled provider that can search videos', () => {
  const others = [
    { ...ready, id: 'a' },
    { ...ready, id: 'b', capabilities: ['videos'], configured: false },
    { ...ready, id: 'c', capabilities: ['videos'], enabled: false },
  ];
  const able = [
    { ...ready, id: 'd', capabilities: ['rank', 'videos'] },
    { ...ready, id: 'e', capabilities: ['videos'] },
  ];
  expect(supplierFor([...others, ...able], videoSearch)?.id).toBe('d');
  expect(supplierFor(others, videoSearch)).toBeUndefined();
});

test('each search goes to a provider that offers its own operation', () => {
  const listed = [
    { ...ready, id: 'videos', capabilities: ['videos'] },
    { ...ready, id: 'news', capabilities: ['news'] },
    { ...ready, id: 'words', capabilities: ['transcript'] },
  ];
  expect([newsSearch, videoSearch, videoReading].map((operation) => supplierFor(listed, operation)?.id)).toEqual(['news', 'videos', 'words']);
});

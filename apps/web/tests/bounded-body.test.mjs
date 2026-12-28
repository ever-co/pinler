import assert from 'node:assert/strict';
import { test } from 'node:test';
import { readBoundedText } from '../src/lib/bounded-body.mjs';

test('sign-in forms enforce their byte limit across chunks and preserve multibyte text', async () => {
  const bytes = new TextEncoder().encode('Zoë');
  const stream = () => new ReadableStream({ start(controller) {
    controller.enqueue(bytes.slice(0, 3));
    controller.enqueue(bytes.slice(3));
    controller.close();
  } });
  assert.equal(await readBoundedText(stream(), 4), 'Zoë');
  assert.equal(await readBoundedText(stream(), 3), null);
  assert.equal(await readBoundedText(null, 4), '');
});

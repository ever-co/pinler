// SPDX-License-Identifier: Apache-2.0
import { cleanup, render } from '@solidjs/testing-library';
import { createSignal, Show } from 'solid-js';
import { afterEach, expect, test, vi } from 'vitest';
import { type Cache, DataScope, mutation, type QuerySettings, query, useCache } from './index.ts';

afterEach(cleanup);

// Draws what a screen would draw, so the tests see what a person sees.
function Reader(props: { settings: QuerySettings<string>; onCache?: (cache: Cache) => void }) {
  const result = query(() => props.settings);
  const cache = useCache();
  return (
    <>
      <button type="button" onClick={() => props.onCache?.(cache)}>
        Act
      </button>
      <output>
        <Show when={!result.pending()} fallback="waiting">
          {result.data() ?? `failed: ${(result.error() as Error).message}`}
        </Show>
      </output>
    </>
  );
}

const shown = (container: Element) => expect.poll(() => container.querySelector('output')?.textContent);

test('two readers of one key make one call', async () => {
  const read = vi.fn(async () => 'answer');
  const settings = { key: ['runs', 'p1'], read };
  const { container } = render(() => (
    <DataScope>
      <Reader settings={settings} />
      <Reader settings={settings} />
    </DataScope>
  ));
  await shown(container).toBe('answer');
  expect(read).toHaveBeenCalledTimes(1);
});

test('a failure is shown and not tried again', async () => {
  const read = vi.fn(async () => {
    throw new Error('Unable to reach the research API.');
  });
  const { container } = render(() => (
    <DataScope>
      <Reader settings={{ key: ['runs'], read }} />
    </DataScope>
  ));
  await shown(container).toBe('failed: Unable to reach the research API.');
  expect(read).toHaveBeenCalledTimes(1);
});

test('a new key never shows the data of the old one', async () => {
  const [project, setProject] = createSignal('p1');
  let finish = (_value: string) => {};
  const read = (id: string) => {
    if (id === 'p1') return Promise.resolve('of p1');
    return new Promise<string>((resolve) => {
      finish = resolve;
    });
  };
  const { container } = render(() => (
    <DataScope>
      <Reader settings={{ key: ['runs', project()], read: () => read(project()) }} />
    </DataScope>
  ));
  await shown(container).toBe('of p1');
  setProject('p2');
  await shown(container).toBe('waiting');
  finish('of p2');
  await shown(container).toBe('of p2');
});

test('the last page stays when the settings ask for it', async () => {
  const [page, setPage] = createSignal(1);
  const read = vi.fn((signal: AbortSignal) => {
    const number = page();
    if (number === 1) return Promise.resolve('page 1');
    return new Promise<string>((_, reject) => signal.addEventListener('abort', () => reject(new Error('left'))));
  });
  const { container } = render(() => (
    <DataScope>
      <Reader settings={{ key: ['runs', page()], read, keepPrevious: true }} />
    </DataScope>
  ));
  await shown(container).toBe('page 1');
  setPage(2);
  await expect.poll(() => read.mock.calls.length).toBe(2);
  expect(container.querySelector('output')?.textContent).toBe('page 1');
});

test('the first parts of a key are enough to read again, and a change can be written at once', async () => {
  let version = 1;
  const settings = { key: ['runs', 'p1'], read: async () => `version ${version}` };
  let act: (cache: Cache) => void = () => {};
  const { container } = render(() => (
    <DataScope>
      <Reader settings={settings} onCache={(cache) => act(cache)} />
    </DataScope>
  ));
  await shown(container).toBe('version 1');
  act = (cache) => cache.write<string>(['runs', 'p1'], (previous) => `${previous}, changed`);
  container.querySelector('button')?.click();
  await shown(container).toBe('version 1, changed');
  version = 2;
  act = (cache) => cache.invalidate(['runs']);
  container.querySelector('button')?.click();
  await shown(container).toBe('version 2');
});

test('polling follows the data and stops with it', async () => {
  let count = 0;
  const read = vi.fn(async () => {
    count += 1;
    return `step ${count}`;
  });
  const poll = (data: string | undefined) => {
    if (data === 'step 3') return false;
    return 10;
  };
  const { container } = render(() => (
    <DataScope>
      <Reader settings={{ key: ['run'], read, poll }} />
    </DataScope>
  ));
  await shown(container).toBe('step 3');
  await new Promise((resolve) => setTimeout(resolve, 80));
  expect(read).toHaveBeenCalledTimes(3);
});

test('leaving the screen ends the call', async () => {
  let signal: AbortSignal | undefined;
  const read = (given: AbortSignal) => {
    signal = given;
    return new Promise<string>(() => {});
  };
  const { unmount } = render(() => (
    <DataScope>
      <Reader settings={{ key: ['runs'], read }} />
    </DataScope>
  ));
  await expect.poll(() => signal?.aborted).toBe(false);
  unmount();
  await expect.poll(() => signal?.aborted).toBe(true);
});

test('nothing is read while the settings say so', async () => {
  const [ready, setReady] = createSignal(false);
  const read = vi.fn(async () => 'answer');
  const { container } = render(() => (
    <DataScope>
      <Reader settings={{ key: ['runs'], read, when: ready() }} />
    </DataScope>
  ));
  await shown(container).toBe('waiting');
  expect(read).not.toHaveBeenCalled();
  setReady(true);
  await shown(container).toBe('answer');
});

test('a change runs once, shows that it works, and tells how it ended', async () => {
  const run = vi.fn(async (name: string) => {
    if (!name) throw new Error('Name the project.');
    return `made ${name}`;
  });
  const onDone = vi.fn();
  function Writer() {
    const change = mutation({ run, onDone });
    return (
      <>
        <button type="button" onClick={() => change.start('Example shop')}>
          Good
        </button>
        <button type="button" onClick={() => change.start('')}>
          Bad
        </button>
        <output>{change.error() instanceof Error ? (change.error() as Error).message : change.answer()}</output>
      </>
    );
  }
  const { container } = render(() => (
    <DataScope>
      <Writer />
    </DataScope>
  ));
  const [good, bad] = container.querySelectorAll('button');
  good?.click();
  await shown(container).toBe('made Example shop');
  expect(onDone).toHaveBeenCalledTimes(1);
  bad?.click();
  await shown(container).toBe('Name the project.');
  expect(run).toHaveBeenCalledTimes(2);
});

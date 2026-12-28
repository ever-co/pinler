// SPDX-License-Identifier: Apache-2.0
// What a screen does with the cache after a change: 69 places invalidate by the first parts of a key, 30 write the
// answer of a change, one removes a key, the shared pages clear everything. Places are files under
// `apps/web/src/components/` of the old app.
import { createSignal, Show } from 'solid-js';
import { expect } from 'vitest';
import { cacheHolder, countedReads, expectSoon, heldReads, mount, pause, reader, type Suite } from './tools.tsx';

export function cacheCases(suite: Suite) {
  const { layer, check } = suite;

  suite.group('invalidating', () => {
    check('the first parts of a key read again what begins with them, and nothing else (submissions.tsx:771-774)', async () => {
      const counts = new Map<string, number>();
      const readerOf = (key: string[]) => {
        const read = async () => {
          counts.set(key.join('/'), (counts.get(key.join('/')) ?? 0) + 1);
          return key.join('/');
        };
        return reader(layer, () => ({ key, read }));
      };
      const one = readerOf(['submission', 'p1', 's1']);
      const all = readerOf(['submission', 'p1']);
      const list = readerOf(['submissions', 'p1']);
      const other = readerOf(['submission', 'p2']);
      const holder = cacheHolder(layer);
      mount(layer, () => (
        <>
          <holder.Holder />
          <one.Reader />
          <all.Reader />
          <list.Reader />
          <other.Reader />
        </>
      ));
      await expectSoon(suite, () => counts.size).toBe(4);
      void holder.cache.invalidate(['submission', 'p1']);
      await expectSoon(suite, () => counts.get('submission/p1/s1')).toBe(2);
      await expectSoon(suite, () => counts.get('submission/p1')).toBe(2);
      await pause(50);
      expect(counts.get('submissions/p1')).toBe(1);
      expect(counts.get('submission/p2')).toBe(1);
    });

    check('a key no screen shows is not read, and the next screen reads it although 15 s did not pass (research.tsx:242)', async () => {
      const { read, count } = countedReads('version 1', 'version 2');
      const [shown, setShown] = createSignal(true);
      const screen = reader(layer, () => ({ key: ['runs', 'p1'], read }));
      const holder = cacheHolder(layer);
      mount(layer, () => (
        <>
          <holder.Holder />
          <Show when={shown()}>
            <screen.Reader />
          </Show>
        </>
      ));
      await expectSoon(suite, () => screen.result.data()).toBe('version 1');
      setShown(false);
      await pause(30);
      await holder.cache.invalidate(['runs', 'p1']);
      await pause(50);
      expect(count()).toBe(1);
      setShown(true);
      await expectSoon(suite, () => screen.result.data()).toBe('version 2');
      expect(count()).toBe(2);
    });

    check('invalidating ends when the screens have their new data (team.tsx:183, integration-keys.tsx:104)', async () => {
      const reads = heldReads<string>();
      const screen = reader(layer, () => ({ key: ['team-members'], read: reads.read }));
      const holder = cacheHolder(layer);
      mount(layer, () => (
        <>
          <holder.Holder />
          <screen.Reader />
        </>
      ));
      await expectSoon(suite, reads.count).toBe(1);
      reads.call(1).answer('version 1');
      await expectSoon(suite, () => screen.result.data()).toBe('version 1');
      let ended = false;
      const done = holder.cache.invalidate(['team-members']).then(() => {
        ended = true;
      });
      await expectSoon(suite, reads.count).toBe(2);
      await pause(30);
      expect(ended).toBe(false);
      reads.call(2).answer('version 2');
      await done;
      expect(screen.result.data()).toBe('version 2');
    });

    check('invalidating while a read is under way ends that read and reads anew (content-publishing.tsx:238-245)', async () => {
      const reads = heldReads<string>({ hearsEnd: false });
      const screen = reader(layer, () => ({ key: ['content-deliveries', 'p1'], read: reads.read }));
      const holder = cacheHolder(layer);
      mount(layer, () => (
        <>
          <holder.Holder />
          <screen.Reader />
        </>
      ));
      await expectSoon(suite, reads.count).toBe(1);
      reads.call(1).answer('sending');
      await expectSoon(suite, () => screen.result.data()).toBe('sending');
      screen.result.readAgain();
      await expectSoon(suite, reads.count).toBe(2);
      const done = holder.cache.invalidate(['content-deliveries']);
      await expectSoon(suite, reads.count).toBe(3);
      expect(reads.call(2).signal.aborted).toBe(true);
      reads.call(3).answer('sent');
      await done;
      expect(screen.result.data()).toBe('sent');
      reads.call(2).answer('still sending');
      await pause(50);
      expect(screen.result.data()).toBe('sent');
      expect(screen.errors).toEqual([]);
    });
  });

  suite.group('writing', () => {
    check('a written value shows at once and counts as fresh (content-links.tsx:192, listing-badge.tsx:18)', async () => {
      const { read, count } = countedReads('version 1');
      const [late, setLate] = createSignal(false);
      const settings = () => ({ key: ['content-settings', 'p1'], read });
      const first = reader(layer, settings);
      const second = reader(layer, settings);
      const holder = cacheHolder(layer);
      mount(layer, () => (
        <>
          <holder.Holder />
          <first.Reader />
          <Show when={late()}>
            <second.Reader />
          </Show>
        </>
      ));
      await expectSoon(suite, () => first.result.data()).toBe('version 1');
      holder.cache.write(['content-settings', 'p1'], 'saved');
      await expectSoon(suite, () => first.result.data()).toBe('saved');
      setLate(true);
      await expectSoon(suite, () => second.result.data()).toBe('saved');
      await pause(50);
      expect(count()).toBe(1);
    });

    check('a write can build on what is kept, also when nothing is kept yet (projects.tsx:24-27)', async () => {
      const holder = cacheHolder(layer);
      mount(layer, () => <holder.Holder />);
      await expectSoon(suite, () => holder.cache).toBeDefined();
      holder.cache.write<string[]>(['projects'], (previous) => ['p2', ...(previous ?? [])]);
      expect(holder.cache.peek(['projects'])).toEqual(['p2']);
      holder.cache.write<string[]>(['projects'], (previous) => [...(previous ?? []), 'p1']);
      expect(holder.cache.peek(['projects'])).toEqual(['p2', 'p1']);
    });

    check('a value written before any screen reads it is shown at once by the next screen (research.tsx:241)', async () => {
      const { read, count } = countedReads('from the server');
      const [opened, setOpened] = createSignal(false);
      const run = reader(layer, () => ({ key: ['run', 'p1', 'r1'], read }));
      const holder = cacheHolder(layer);
      mount(layer, () => (
        <>
          <holder.Holder />
          <Show when={opened()}>
            <run.Reader />
          </Show>
        </>
      ));
      await expectSoon(suite, () => holder.cache).toBeDefined();
      holder.cache.write(['run', 'p1', 'r1'], 'just started');
      setOpened(true);
      await expectSoon(suite, () => run.result.data()).toBe('just started');
      await pause(50);
      expect(count()).toBe(0);
    });

    check('a read can look at what is kept without reading (content.tsx:44, content-articles.tsx:153)', async () => {
      const { read, count } = countedReads('queue');
      const screen = reader(layer, () => ({ key: ['content-queue', 'p1'], read }));
      const holder = cacheHolder(layer);
      mount(layer, () => (
        <>
          <holder.Holder />
          <screen.Reader />
        </>
      ));
      expect(holder.cache.peek(['content-queue', 'p2'])).toBeUndefined();
      await expectSoon(suite, () => holder.cache.peek(['content-queue', 'p1'])).toBe('queue');
      expect(holder.cache.peek(['content-queue'])).toBeUndefined();
      expect(count()).toBe(1);
    });
  });

  suite.group('forgetting', () => {
    check('a removed key is read from nothing by the next screen, other keys stay (provider-settings.tsx:116)', async () => {
      const reads = heldReads<string>();
      const providers = countedReads('providers');
      const [shown, setShown] = createSignal(true);
      const properties = reader(layer, () => ({ key: ['google-properties', 'p1'], read: reads.read }));
      const list = reader(layer, () => ({ key: ['providers'], read: providers.read }));
      const holder = cacheHolder(layer);
      mount(layer, () => (
        <>
          <holder.Holder />
          <list.Reader />
          <Show when={shown()}>
            <properties.Reader />
          </Show>
        </>
      ));
      await expectSoon(suite, reads.count).toBe(1);
      reads.call(1).answer('properties');
      await expectSoon(suite, () => properties.result.data()).toBe('properties');
      setShown(false);
      await pause(30);
      holder.cache.remove(['google-properties']);
      expect(holder.cache.peek(['google-properties', 'p1'])).toBeUndefined();
      expect(holder.cache.peek(['providers'])).toBe('providers');
      setShown(true);
      await expectSoon(suite, reads.count).toBe(2);
      expect(properties.result.data()).toBeUndefined();
      reads.call(2).answer('new properties');
      await expectSoon(suite, () => properties.result.data()).toBe('new properties');
    });

    check('removing a key a screen shows reads it again at once, and invalidating still reaches it (provider-settings.tsx:116)', async () => {
      const reads = heldReads<string>();
      const properties = reader(layer, () => ({ key: ['google-properties', 'p1'], read: reads.read }));
      const holder = cacheHolder(layer);
      mount(layer, () => (
        <>
          <holder.Holder />
          <properties.Reader />
        </>
      ));
      await expectSoon(suite, reads.count).toBe(1);
      reads.call(1).answer('properties');
      await expectSoon(suite, () => properties.result.data()).toBe('properties');
      holder.cache.remove(['google-properties']);
      await expectSoon(suite, reads.count).toBe(2);
      await expectSoon(suite, () => properties.result.data()).toBeUndefined();
      reads.call(2).answer('new properties');
      await expectSoon(suite, () => properties.result.data()).toBe('new properties');
      void holder.cache.invalidate(['google-properties']);
      await expectSoon(suite, reads.count).toBe(3);
      reads.call(3).answer('newer properties');
      await expectSoon(suite, () => properties.result.data()).toBe('newer properties');
    });

    check('clearing with a key on the screen reads it again at once (agency-summary.tsx:119)', async () => {
      const reads = heldReads<string>();
      const report = reader(layer, () => ({ key: ['shared-agency', 'r1'], read: reads.read }));
      const holder = cacheHolder(layer);
      mount(layer, () => (
        <>
          <holder.Holder />
          <report.Reader />
        </>
      ));
      await expectSoon(suite, reads.count).toBe(1);
      reads.call(1).answer('report');
      await expectSoon(suite, () => report.result.data()).toBe('report');
      holder.cache.clear();
      await expectSoon(suite, reads.count).toBe(2);
      await expectSoon(suite, () => report.result.data()).toBeUndefined();
      reads.call(2).answer('report again');
      await expectSoon(suite, () => report.result.data()).toBe('report again');
    });

    check('clearing forgets every key, and a screen drawn again shows nothing old (agency-summary.tsx:118-125)', async () => {
      const reads = heldReads<string>();
      const [shown, setShown] = createSignal(true);
      const report = reader(layer, () => ({ key: ['shared-agency', 'r1'], read: reads.read }));
      const holder = cacheHolder(layer);
      mount(layer, () => (
        <>
          <holder.Holder />
          <Show when={shown()}>
            <report.Reader />
          </Show>
        </>
      ));
      await expectSoon(suite, reads.count).toBe(1);
      reads.call(1).answer('for the first token');
      await expectSoon(suite, () => report.result.data()).toBe('for the first token');
      // As the old page: clear first, then the screen is drawn anew for the next token.
      setShown(false);
      holder.cache.clear();
      await pause(30);
      expect(holder.cache.peek(['shared-agency', 'r1'])).toBeUndefined();
      setShown(true);
      await expectSoon(suite, reads.count).toBe(2);
      expect(report.result.data()).toBeUndefined();
      reads.call(2).answer('for the second token');
      await expectSoon(suite, () => report.result.data()).toBe('for the second token');
    });

    check('clearing while a read is under way never shows its late answer (agency-summary.tsx:118-120, a new link)', async () => {
      const reads = heldReads<string>({ hearsEnd: false });
      const [token, setToken] = createSignal('t1');
      // As the old page, the key holds no token: the read of the same key changes with the link.
      const report = reader(layer, () => {
        const current = token();
        const read = (signal: AbortSignal) => reads.read(signal).then((answer) => `${answer} for ${current}`);
        return { key: ['shared-agency', 'r1'], read };
      });
      const holder = cacheHolder(layer);
      mount(layer, () => (
        <>
          <holder.Holder />
          <report.Reader />
        </>
      ));
      await expectSoon(suite, reads.count).toBe(1);
      holder.cache.clear();
      setToken('t2');
      await expectSoon(suite, reads.count).toBe(2);
      reads.call(1).answer('report');
      await pause(50);
      expect(report.result.data()).toBeUndefined();
      reads.call(2).answer('report');
      await expectSoon(suite, () => report.result.data()).toBe('report for t2');
      await pause(50);
      expect(report.result.data()).toBe('report for t2');
    });
  });
}

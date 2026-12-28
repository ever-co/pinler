// SPDX-License-Identifier: Apache-2.0
// Changes a person makes: 138 in the old app, none tried again (`workspace.tsx:95`). Places are files under
// `apps/web/src/components/` of the old app.
import { createSignal, Show } from 'solid-js';
import { expect } from 'vitest';
import {
  cacheHolder,
  changer,
  expectSoon,
  heldReads,
  mount,
  pause,
  reader,
  type Suite,
} from './tools.tsx';

/** A change that makes a project of a name, and refuses an empty one. */
function makeProject(steps: string[] = []) {
  return async (name: string) => {
    steps.push('run');
    if (!name) throw new Error('name the project');
    return `made ${name}`;
  };
}

/** A promise the case ends when it wants. */
function later() {
  let finish = () => {};
  const promise = new Promise<void>((resolve) => {
    finish = resolve;
  });
  return { promise, finish: () => finish() };
}

export function changeCases(suite: Suite) {
  const { layer, check } = suite;

  suite.group('changes', () => {
    check('a change runs once per start and a failure is not tried again (workspace.tsx:95)', async () => {
      const steps: string[] = [];
      const screen = changer(layer, { run: makeProject(steps) });
      mount(layer, () => <screen.Changer />);
      screen.change.start('shop');
      await expectSoon(suite, () => screen.change.answer()).toBe('made shop');
      expect(screen.change.succeeded()).toBe(true);
      screen.change.start('');
      await expectSoon(suite, () => screen.change.failed()).toBe(true);
      expect((screen.change.error() as Error).message).toBe('name the project');
      await pause(100);
      expect(steps).toEqual(['run', 'run']);
    });

    check('the steps of a change come in order: before, call, end, settled (integration-keys.tsx:106, content-indexing.tsx:114)', async () => {
      const steps: string[] = [];
      const screen = changer(layer, {
        run: makeProject(steps),
        onStart: () => steps.push('start'),
        onDone: () => steps.push('done'),
        onFailed: () => steps.push('failed'),
        onSettled: () => steps.push('settled'),
      });
      mount(layer, () => <screen.Changer />);
      screen.change.start('shop');
      await expectSoon(suite, () => screen.change.succeeded()).toBe(true);
      screen.change.start('');
      await expectSoon(suite, () => screen.change.failed()).toBe(true);
      expect(steps).toEqual(['start', 'run', 'done', 'settled', 'start', 'run', 'failed', 'settled']);
    });

    check('a change is working until what its end returns has settled (pitches.tsx:1087, prospects.tsx:353)', async () => {
      const done = later();
      const failed = later();
      const screen = changer(layer, {
        run: makeProject(),
        onDone: () => done.promise,
        onFailed: () => failed.promise,
      });
      mount(layer, () => <screen.Changer />);
      screen.change.start('shop');
      await expectSoon(suite, () => screen.change.working()).toBe(true);
      await pause(50);
      expect(screen.change.working()).toBe(true);
      expect(screen.change.succeeded()).toBe(false);
      done.finish();
      await expectSoon(suite, () => screen.change.succeeded()).toBe(true);
      screen.change.start('');
      await pause(50);
      expect(screen.change.working()).toBe(true);
      failed.finish();
      await expectSoon(suite, () => screen.change.failed()).toBe(true);
    });

    check('a change that reads a list again on its end is working until the list is there (content-publishing.tsx:245)', async () => {
      const reads = heldReads<string>();
      const list = reader(layer, () => ({ key: ['content-webhooks', 'p1'], read: reads.read }));
      const holder = cacheHolder(layer);
      const retry = changer(layer, {
        run: async (id: string) => id,
        onDone: () => holder.cache.invalidate(['content-webhooks', 'p1']),
      });
      mount(layer, () => (
        <>
          <holder.Holder />
          <list.Reader />
          <retry.Changer />
        </>
      ));
      await expectSoon(suite, reads.count).toBe(1);
      reads.call(1).answer('failed once');
      await expectSoon(suite, () => list.result.data()).toBe('failed once');
      retry.change.start('w1');
      await expectSoon(suite, reads.count).toBe(2);
      expect(retry.change.working()).toBe(true);
      reads.call(2).answer('sent');
      await expectSoon(suite, () => retry.change.working()).toBe(false);
      expect(list.result.data()).toBe('sent');
    });

    check('a change whose list fails to read again still succeeded, and the list keeps its data (content-publishing.tsx:245)', async () => {
      const steps: string[] = [];
      const busy = new Error('the server is busy');
      const reads = heldReads<string>();
      const list = reader(layer, () => ({ key: ['content-webhooks', 'p1'], read: reads.read }));
      const holder = cacheHolder(layer);
      const retry = changer(layer, {
        run: async (id: string) => id,
        onDone: () => {
          steps.push('done');
          return holder.cache.invalidate(['content-webhooks', 'p1']);
        },
        onFailed: () => steps.push('failed'),
      });
      mount(layer, () => (
        <>
          <holder.Holder />
          <list.Reader />
          <retry.Changer />
        </>
      ));
      await expectSoon(suite, reads.count).toBe(1);
      reads.call(1).answer('failed once');
      await expectSoon(suite, () => list.result.data()).toBe('failed once');
      retry.change.start('w1');
      await expectSoon(suite, reads.count).toBe(2);
      reads.call(2).fail(busy);
      await expectSoon(suite, () => retry.change.working()).toBe(false);
      expect(retry.change.succeeded()).toBe(true);
      expect(retry.change.failed()).toBe(false);
      expect(steps).toEqual(['done']);
      await expectSoon(suite, () => list.result.failed()).toBe(true);
      expect(list.result.error()).toBe(busy);
      expect(list.result.data()).toBe('failed once');
    });

    check("what one start asks for runs after the change's own end (content-cms.tsx:79, content-page-sets.tsx:180)", async () => {
      const steps: string[] = [];
      const screen = changer(layer, {
        run: makeProject(),
        onDone: () => steps.push('own end'),
        onFailed: () => steps.push('own failure'),
      });
      mount(layer, () => <screen.Changer />);
      screen.change.start('shop', { onDone: (answer) => steps.push(`this start: ${answer}`) });
      await expectSoon(suite, () => steps.length).toBe(2);
      screen.change.start('', { onFailed: (error) => steps.push(`this start: ${(error as Error).message}`) });
      await expectSoon(suite, () => steps.length).toBe(4);
      expect(steps).toEqual(['own end', 'this start: made shop', 'own failure', 'this start: name the project']);
    });

    check('a change goes on when its screen leaves; its own end runs, the end of one start does not (library default)', async () => {
      const steps: string[] = [];
      const answer = later();
      const [shown, setShown] = createSignal(true);
      const screen = changer(layer, {
        run: async (name: string) => {
          await answer.promise;
          return name;
        },
        onDone: () => steps.push('own end'),
      });
      mount(layer, () => (
        <Show when={shown()}>
          <screen.Changer />
        </Show>
      ));
      screen.change.start('shop', { onDone: () => steps.push('this start') });
      await expectSoon(suite, () => screen.change.working()).toBe(true);
      setShown(false);
      await pause(30);
      answer.finish();
      await expectSoon(suite, () => steps).toEqual(['own end']);
      await pause(50);
      expect(steps).toEqual(['own end']);
    });

    check('the input of the change under way can be read (submissions.tsx:643, content-export.tsx:44)', async () => {
      const answer = later();
      const screen = changer(layer, {
        run: async (destination: string) => {
          await answer.promise;
          return destination;
        },
      });
      mount(layer, () => <screen.Changer />);
      expect(screen.change.input()).toBeUndefined();
      screen.change.start('destination-2');
      await expectSoon(suite, () => screen.change.working()).toBe(true);
      expect(screen.change.input()).toBe('destination-2');
      answer.finish();
      await expectSoon(suite, () => screen.change.succeeded()).toBe(true);
      expect(screen.change.input()).toBe('destination-2');
    });

    check('reset forgets the last outcome (integration-keys.tsx:128, research.tsx:203)', async () => {
      const screen = changer(layer, { run: makeProject() });
      mount(layer, () => <screen.Changer />);
      screen.change.start('');
      await expectSoon(suite, () => screen.change.failed()).toBe(true);
      screen.change.reset();
      await expectSoon(suite, () => screen.change.failed()).toBe(false);
      expect(screen.change.error()).toBeFalsy();
      expect(screen.change.answer()).toBeUndefined();
      expect(screen.change.input()).toBeUndefined();
    });

    check('the error of a change is what it threw, and run hands the outcome over (shared.tsx:24-35)', async () => {
      const ended = Object.assign(new Error('reconnect to your workspace'), { status: 401 });
      const screen = changer(layer, {
        run: async (name: string) => {
          if (name === 'ended') throw ended;
          return `made ${name}`;
        },
      });
      mount(layer, () => <screen.Changer />);
      await expect(screen.change.run('shop')).resolves.toBe('made shop');
      await expect(screen.change.run('ended')).rejects.toBe(ended);
      await expectSoon(suite, () => screen.change.error()).toBe(ended);
    });
  });
}

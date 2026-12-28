// SPDX-License-Identifier: Apache-2.0
// Caches of their own, and calls that end when nobody looks any more. The old app had four caches: the workspace
// (`workspace.tsx:92-95`), the print pages (`submission-report.tsx:15-17`), the invitation page (`join-invitation.tsx:151`)
// and the two shared pages, which keep nothing (`agency-summary.tsx:116`, `submission-report.tsx:116`). Outside the
// workspace the library defaults held: data old at once, read again when the window gets the focus.
import { render } from '@solidjs/testing-library';
import { createSignal, Show } from 'solid-js';
import { expect } from 'vitest';
import {
  cacheHolder,
  countedReads,
  expectSoon,
  heldReads,
  mount,
  pause,
  reader,
  type Suite,
  showPage,
} from './tools.tsx';

export function scopeCases(suite: Suite) {
  const { layer, check } = suite;
  const { DataScope } = layer;

  suite.group('scopes', () => {
    check('two scopes keep apart what they read, write and clear (submission-report.tsx:15-17)', async () => {
      const framed = countedReads('in the frame');
      const printed = countedReads('on paper');
      const inFrame = reader(layer, () => ({ key: ['submission-report', 'p1'], read: framed.read }));
      const onPaper = reader(layer, () => ({ key: ['submission-report', 'p1'], read: printed.read }));
      const frame = cacheHolder(layer);
      const paper = cacheHolder(layer);
      render(() => (
        <>
          <DataScope>
            <frame.Holder />
            <inFrame.Reader />
          </DataScope>
          <DataScope outsideWorkspace>
            <paper.Holder />
            <onPaper.Reader />
          </DataScope>
        </>
      ));
      await expectSoon(suite, () => onPaper.result.data()).toBe('on paper');
      await expectSoon(suite, () => inFrame.result.data()).toBe('in the frame');
      frame.cache.write(['submission-report', 'p1'], 'written in the frame');
      await expectSoon(suite, () => inFrame.result.data()).toBe('written in the frame');
      expect(paper.cache.peek(['submission-report', 'p1'])).toBe('on paper');
      expect(onPaper.result.data()).toBe('on paper');
      paper.cache.clear();
      expect(frame.cache.peek(['submission-report', 'p1'])).toBe('written in the frame');
      expect(inFrame.result.data()).toBe('written in the frame');
    });

    check('a scope drawn anew starts with nothing kept (agency-summary.tsx:116, a cache per page)', async () => {
      const reads = heldReads<string>();
      const [shown, setShown] = createSignal(true);
      const screen = reader(layer, () => ({ key: ['projects'], read: reads.read }));
      render(() => (
        <Show when={shown()}>
          <DataScope>
            <screen.Reader />
          </DataScope>
        </Show>
      ));
      await expectSoon(suite, reads.count).toBe(1);
      reads.call(1).answer('before');
      await expectSoon(suite, () => screen.result.data()).toBe('before');
      setShown(false);
      await pause(30);
      setShown(true);
      await expectSoon(suite, reads.count).toBe(2);
      expect(screen.result.data()).toBeUndefined();
      reads.call(2).answer('after');
      await expectSoon(suite, () => screen.result.data()).toBe('after');
    });

    check('outside the workspace a screen that comes reads again, and so does the focus (submission-report.tsx:16)', async () => {
      const { read, count } = countedReads('report');
      const [late, setLate] = createSignal(false);
      const settings = () => ({ key: ['submission-report', 'p1'], read });
      const first = reader(layer, settings);
      const second = reader(layer, settings);
      mount(
        layer,
        () => (
          <>
            <first.Reader />
            <Show when={late()}>
              <second.Reader />
            </Show>
          </>
        ),
        { outsideWorkspace: true },
      );
      await expectSoon(suite, () => first.result.data()).toBe('report');
      showPage();
      await expectSoon(suite, count).toBe(2);
      setLate(true);
      await expectSoon(suite, count).toBe(3);
    });

    check('outside the workspace a failed read is made once too (join-invitation.tsx:151, agency-summary.tsx:116)', async () => {
      const refusal = new Error('this invitation is no longer valid');
      const { read, count } = countedReads<string>(refusal);
      const invitation = reader(layer, () => ({ key: ['invitation'], read }));
      mount(layer, () => <invitation.Reader />, { outsideWorkspace: true });
      await expectSoon(suite, () => invitation.result.failed()).toBe(true);
      await pause(100);
      expect(count()).toBe(1);
    });

    check('a scope that keeps nothing forgets a screen as soon as it leaves (agency-summary.tsx:116)', async () => {
      const reads = heldReads<string>();
      const [shown, setShown] = createSignal(true);
      const report = reader(layer, () => ({ key: ['shared-agency', 'r1'], read: reads.read }));
      mount(
        layer,
        () => (
          <Show when={shown()}>
            <report.Reader />
          </Show>
        ),
        { keepNothing: true },
      );
      await expectSoon(suite, reads.count).toBe(1);
      reads.call(1).answer('report');
      await expectSoon(suite, () => report.result.data()).toBe('report');
      showPage();
      await expectSoon(suite, reads.count).toBe(2);
      reads.call(2).answer('report again');
      await expectSoon(suite, () => report.result.data()).toBe('report again');
      setShown(false);
      await pause(50);
      setShown(true);
      await expectSoon(suite, reads.count).toBe(3);
      expect(report.result.data()).toBeUndefined();
      expect(report.result.pending()).toBe(true);
    });
  });

  suite.group('leaving', () => {
    check('leaving the screen ends its call (every read of the old app hands on the signal)', async () => {
      const reads = heldReads<string>();
      const [shown, setShown] = createSignal(true);
      const screen = reader(layer, () => ({ key: ['runs', 'p1'], read: reads.read }));
      mount(layer, () => (
        <Show when={shown()}>
          <screen.Reader />
        </Show>
      ));
      await expectSoon(suite, reads.count).toBe(1);
      expect(reads.call(1).signal.aborted).toBe(false);
      setShown(false);
      await expectSoon(suite, () => reads.call(1).signal.aborted).toBe(true);
    });

    check('the call goes on while another screen still reads the key (library default)', async () => {
      const reads = heldReads<string>();
      const [firstShown, setFirstShown] = createSignal(true);
      const [secondShown, setSecondShown] = createSignal(true);
      const settings = () => ({ key: ['projects'], read: reads.read });
      const first = reader(layer, settings);
      const second = reader(layer, settings);
      mount(layer, () => (
        <>
          <Show when={firstShown()}>
            <first.Reader />
          </Show>
          <Show when={secondShown()}>
            <second.Reader />
          </Show>
        </>
      ));
      await expectSoon(suite, reads.count).toBe(1);
      setFirstShown(false);
      await pause(50);
      expect(reads.call(1).signal.aborted).toBe(false);
      setSecondShown(false);
      await expectSoon(suite, () => reads.call(1).signal.aborted).toBe(true);
    });

    check('moving to another key ends the call of the key before, whose late answer never shows (workspace.tsx:319)', async () => {
      const reads = heldReads<string>({ hearsEnd: false });
      const [run, setRun] = createSignal('r1');
      const screen = reader(layer, () => ({ key: ['run', 'p1', run()], read: reads.read }));
      mount(layer, () => <screen.Reader />);
      await expectSoon(suite, reads.count).toBe(1);
      setRun('r2');
      await expectSoon(suite, reads.count).toBe(2);
      await expectSoon(suite, () => reads.call(1).signal.aborted).toBe(true);
      reads.call(2).answer('of r2');
      await expectSoon(suite, () => screen.result.data()).toBe('of r2');
      reads.call(1).answer('of r1');
      await pause(50);
      expect(screen.result.data()).toBe('of r2');
    });

    check('a screen that leaves and comes back within 15 s reads again, and never shows the ended call (client.ts:25)', async () => {
      const reads = heldReads<string>();
      const [shown, setShown] = createSignal(true);
      const screen = reader(layer, () => ({ key: ['runs', 'p1'], read: reads.read }));
      mount(layer, () => (
        <Show when={shown()}>
          <screen.Reader />
        </Show>
      ));
      await expectSoon(suite, reads.count).toBe(1);
      setShown(false);
      await expectSoon(suite, () => reads.call(1).signal.aborted).toBe(true);
      setShown(true);
      await expectSoon(suite, reads.count).toBe(2);
      reads.call(2).answer('runs');
      await expectSoon(suite, () => screen.result.data()).toBe('runs');
      expect(screen.result.failed()).toBe(false);
      expect(screen.errors).toEqual([]);
    });

    check('coming back to a key whose call was ended reads it again, with no error (workspace.tsx:319)', async () => {
      const reads = heldReads<string>();
      const [run, setRun] = createSignal('r1');
      const screen = reader(layer, () => ({ key: ['run', 'p1', run()], read: reads.read }));
      mount(layer, () => <screen.Reader />);
      await expectSoon(suite, reads.count).toBe(1);
      setRun('r2');
      await expectSoon(suite, reads.count).toBe(2);
      reads.call(2).answer('of r2');
      await expectSoon(suite, () => screen.result.data()).toBe('of r2');
      setRun('r1');
      await expectSoon(suite, reads.count).toBe(3);
      expect(screen.result.data()).toBeUndefined();
      reads.call(3).answer('of r1');
      await expectSoon(suite, () => screen.result.data()).toBe('of r1');
      expect(screen.result.failed()).toBe(false);
      expect(screen.errors).toEqual([]);
    });
  });
}

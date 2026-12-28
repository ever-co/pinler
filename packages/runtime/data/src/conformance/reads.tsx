// SPDX-License-Identifier: Apache-2.0
// Reading in the workspace. The old frame set the habits once: no retry, fresh for 15 seconds, no read when the window
// gets the focus (`components/workspace.tsx:92-95` of the old app). The rest are defaults of the library it used, which
// the old screens leaned on without naming them. Places are files under `apps/web/src/components/` of the old app.
import { createSignal, Show, untrack } from 'solid-js';
import { expect } from 'vitest';
import {
  cacheHolder,
  clock,
  countedReads,
  expectSoon,
  goOffline,
  goOnline,
  heldReads,
  mount,
  pause,
  reader,
  type Suite,
  showPage,
} from './tools.tsx';

const fresh = 15_000;

export function readCases(suite: Suite) {
  const { layer, check } = suite;

  suite.group('the habits of the workspace', () => {
    check('two screens that read one key make one call (library default; the frame and the picker read the projects)', async () => {
      const { read, count } = countedReads('answer');
      const first = reader(layer, () => ({ key: ['projects'], read }));
      const second = reader(layer, () => ({ key: ['projects'], read }));
      mount(layer, () => (
        <>
          <first.Reader />
          <second.Reader />
        </>
      ));
      await expectSoon(suite, () => second.result.data()).toBe('answer');
      expect(first.result.data()).toBe('answer');
      expect(count()).toBe(1);
    });

    check('what was read stays fresh for 15 seconds: a screen that comes later reads nothing (workspace.tsx:94)', async () => {
      const time = clock();
      const { read, count } = countedReads('answer');
      const [late, setLate] = createSignal(false);
      const first = reader(layer, () => ({ key: ['runs', 'p1'], read }));
      const second = reader(layer, () => ({ key: ['runs', 'p1'], read }));
      mount(layer, () => (
        <>
          <first.Reader />
          <Show when={late()}>
            <second.Reader />
          </Show>
        </>
      ));
      await expectSoon(suite, () => first.result.data()).toBe('answer');
      time.pass(fresh / 2);
      setLate(true);
      await expectSoon(suite, () => second.result.data()).toBe('answer');
      await pause(50);
      expect(count()).toBe(1);
    });

    check('after 15 seconds a screen that comes reads again and shows the old data meanwhile (workspace.tsx:94)', async () => {
      const time = clock();
      const reads = heldReads<string>();
      const [late, setLate] = createSignal(false);
      const first = reader(layer, () => ({ key: ['runs', 'p1'], read: reads.read }));
      const second = reader(layer, () => ({ key: ['runs', 'p1'], read: reads.read }));
      mount(layer, () => (
        <>
          <first.Reader />
          <Show when={late()}>
            <second.Reader />
          </Show>
        </>
      ));
      await expectSoon(suite, reads.count).toBe(1);
      reads.call(1).answer('version 1');
      await expectSoon(suite, () => first.result.data()).toBe('version 1');
      time.pass(fresh + 1);
      setLate(true);
      await expectSoon(suite, reads.count).toBe(2);
      expect(second.result.data()).toBe('version 1');
      expect(second.result.reading()).toBe(true);
      expect(second.result.loading()).toBe(false);
      reads.call(2).answer('version 2');
      await expectSoon(suite, () => first.result.data()).toBe('version 2');
    });

    check('a screen may name its own freshness (dashboard.tsx:56 reads every time, workspace-switcher.tsx:13 keeps 60 s)', async () => {
      const time = clock();
      const always = countedReads('dashboard');
      const longer = countedReads('workspaces');
      const [dashboardLater, setDashboardLater] = createSignal(false);
      const [workspacesLater, setWorkspacesLater] = createSignal(false);
      const dashboard = () => ({ key: ['dashboard', 'p1'], read: always.read, freshFor: 0 });
      const workspaces = () => ({ key: ['workspace-choice'], read: longer.read, freshFor: 60_000 });
      const firstDashboard = reader(layer, dashboard);
      const firstWorkspaces = reader(layer, workspaces);
      const laterDashboard = reader(layer, dashboard);
      const laterWorkspaces = reader(layer, workspaces);
      mount(layer, () => (
        <>
          <firstDashboard.Reader />
          <firstWorkspaces.Reader />
          <Show when={dashboardLater()}>
            <laterDashboard.Reader />
          </Show>
          <Show when={workspacesLater()}>
            <laterWorkspaces.Reader />
          </Show>
        </>
      ));
      await expectSoon(suite, longer.count).toBe(1);
      await expectSoon(suite, always.count).toBe(1);
      // Within the 15 s of the workspace: only a freshness of its own reads the dashboard again.
      time.pass(5_000);
      setDashboardLater(true);
      await expectSoon(suite, always.count).toBe(2);
      // Past the 15 s of the workspace: only a freshness of its own keeps the workspaces.
      time.pass(25_000);
      setWorkspacesLater(true);
      await expectSoon(suite, () => laterWorkspaces.result.data()).toBe('workspaces');
      await pause(50);
      expect(longer.count()).toBe(1);
    });

    check('a failed read is made once and shows what it threw (workspace.tsx:94)', async () => {
      const refusal = new Error('unable to reach the server');
      const { read, count } = countedReads<string>(refusal);
      const screen = reader(layer, () => ({ key: ['runs'], read }));
      mount(layer, () => <screen.Reader />);
      await expectSoon(suite, () => screen.result.failed()).toBe(true);
      expect(screen.result.error()).toBe(refusal);
      await pause(100);
      expect(count()).toBe(1);
      expect(screen.errors).toEqual([refusal]);
    });

    check('the window getting the focus reads nothing again, also old data (workspace.tsx:94)', async () => {
      const time = clock();
      const { read, count } = countedReads('answer');
      const screen = reader(layer, () => ({ key: ['runs'], read }));
      mount(layer, () => <screen.Reader />);
      await expectSoon(suite, () => screen.result.data()).toBe('answer');
      time.pass(60_000);
      showPage();
      await pause(150);
      expect(count()).toBe(1);
    });

    check('old data on the screen is read again when the connection comes back, fresh data is not (library default)', async () => {
      const time = clock();
      const { read, count } = countedReads('answer');
      const screen = reader(layer, () => ({ key: ['runs'], read }));
      mount(layer, () => <screen.Reader />);
      await expectSoon(suite, () => screen.result.data()).toBe('answer');
      goOffline();
      goOnline();
      await pause(100);
      expect(count()).toBe(1);
      time.pass(fresh + 1);
      goOffline();
      goOnline();
      await expectSoon(suite, count).toBe(2);
    });

    // A wanted difference: the old app waited with a read until the browser said it was online again. Here the server may
    // be the same computer, which answers without a network.
    check('a read goes out while the browser says it is offline', async () => {
      goOffline();
      const { read } = countedReads('answer');
      const screen = reader(layer, () => ({ key: ['runs'], read }));
      mount(layer, () => <screen.Reader />);
      await expectSoon(suite, () => screen.result.data()).toBe('answer');
    });

    check('what a screen read is still there when it comes back, without a call while fresh (library default)', async () => {
      const { read, count } = countedReads('answer', 'read again');
      const [shown, setShown] = createSignal(true);
      const screen = reader(layer, () => ({ key: ['briefs', 'p1'], read }));
      mount(layer, () => (
        <Show when={shown()}>
          <screen.Reader />
        </Show>
      ));
      await expectSoon(suite, () => screen.result.data()).toBe('answer');
      setShown(false);
      await pause(30);
      setShown(true);
      await expectSoon(suite, () => screen.result.data()).toBe('answer');
      await pause(50);
      expect(count()).toBe(1);
      expect(screen.result.data()).toBe('answer');
    });
  });

  suite.group('what a screen sees of a read', () => {
    check('nothing is read while the screen says so, and the result waits without loading (content-news.tsx:62)', async () => {
      const { read, count } = countedReads('answer');
      const [ready, setReady] = createSignal(false);
      const screen = reader(layer, () => ({ key: ['content-news-run', 'p1'], read, when: ready() }));
      mount(layer, () => <screen.Reader />);
      await pause(50);
      expect(count()).toBe(0);
      expect(screen.result.pending()).toBe(true);
      expect(screen.result.loading()).toBe(false);
      setReady(true);
      await expectSoon(suite, () => screen.result.data()).toBe('answer');
    });

    check('a screen is loading from its first look, before its call went out (research-packs.tsx:52)', async () => {
      const reads = heldReads<string>();
      let firstLook: { loading: boolean; reading: boolean } | undefined;
      function Packs() {
        const packs = layer.query(() => ({ key: ['research-packs'], read: reads.read }));
        firstLook = untrack(() => ({ loading: packs.loading(), reading: packs.reading() }));
        return (
          <Show when={packs.loading()}>
            <p role="status" />
          </Show>
        );
      }
      mount(layer, () => <Packs />);
      expect(firstLook).toEqual({ loading: true, reading: true });
      expect(document.querySelector('[role="status"]')).not.toBeNull();
      await expectSoon(suite, reads.count).toBe(1);
    });

    check('loading only during the first read, reading during every read (alerts.tsx:84, content-news.tsx:97)', async () => {
      const reads = heldReads<string>();
      const screen = reader(layer, () => ({ key: ['alerts', 'p1'], read: reads.read }));
      mount(layer, () => <screen.Reader />);
      await expectSoon(suite, reads.count).toBe(1);
      expect(screen.result.pending()).toBe(true);
      expect(screen.result.loading()).toBe(true);
      expect(screen.result.reading()).toBe(true);
      reads.call(1).answer('version 1');
      await expectSoon(suite, () => screen.result.data()).toBe('version 1');
      expect(screen.result.loading()).toBe(false);
      expect(screen.result.reading()).toBe(false);
      expect(screen.result.succeeded()).toBe(true);
      expect(screen.result.failed()).toBe(false);
      screen.result.readAgain();
      await expectSoon(suite, () => screen.result.reading()).toBe(true);
      expect(screen.result.loading()).toBe(false);
      expect(screen.result.data()).toBe('version 1');
      reads.call(2).answer('version 2');
      await expectSoon(suite, () => screen.result.data()).toBe('version 2');
      expect(screen.result.reading()).toBe(false);
    });

    check('reading again on request also reads fresh data (agency-summary.tsx:109, audit-campaign.tsx:156)', async () => {
      const { read, count } = countedReads('version 1', 'version 2');
      const screen = reader(layer, () => ({ key: ['agency-summary', 'r1'], read }));
      mount(layer, () => <screen.Reader />);
      await expectSoon(suite, () => screen.result.data()).toBe('version 1');
      screen.result.readAgain();
      await expectSoon(suite, () => screen.result.data()).toBe('version 2');
      expect(count()).toBe(2);
    });

    check('a failed read again keeps what is shown and tells the error (content-publishing.tsx:247-248)', async () => {
      const refusal = new Error('the server is busy');
      const { read } = countedReads<string>('version 1', refusal, 'version 3');
      const screen = reader(layer, () => ({ key: ['content-webhooks', 'p1'], read }));
      mount(layer, () => <screen.Reader />);
      await expectSoon(suite, () => screen.result.data()).toBe('version 1');
      screen.result.readAgain();
      await expectSoon(suite, () => screen.result.failed()).toBe(true);
      expect(screen.result.error()).toBe(refusal);
      expect(screen.result.data()).toBe('version 1');
      screen.result.readAgain();
      await expectSoon(suite, () => screen.result.data()).toBe('version 3');
      expect(screen.result.error()).toBeFalsy();
      expect(screen.result.failed()).toBe(false);
    });

    check('the error reaches the screen as it was thrown, with its status, for "Reconnect" (shared.tsx:24-35)', async () => {
      const ended = Object.assign(new Error('reconnect to your workspace'), { status: 401 });
      const { read } = countedReads<string>(ended);
      const screen = reader(layer, () => ({ key: ['projects'], read }));
      mount(layer, () => <screen.Reader />);
      await expectSoon(suite, () => screen.result.error()).toBe(ended);
      expect(screen.result.error()).toMatchObject({ status: 401, message: 'reconnect to your workspace' });
    });

    check('a new key never shows the data of the key before (workspace.tsx:313, a section per project)', async () => {
      const reads = heldReads<string>();
      const [project, setProject] = createSignal('p1');
      const screen = reader(layer, () => ({ key: ['runs', project()], read: reads.read }));
      mount(layer, () => <screen.Reader />);
      await expectSoon(suite, reads.count).toBe(1);
      reads.call(1).answer('of p1');
      await expectSoon(suite, () => screen.result.data()).toBe('of p1');
      setProject('p2');
      await expectSoon(suite, reads.count).toBe(2);
      expect(screen.result.data()).toBeUndefined();
      expect(screen.result.pending()).toBe(true);
      reads.call(2).answer('of p2');
      await expectSoon(suite, () => screen.result.data()).toBe('of p2');
    });

    check('the data of the key before stays, marked, while the next page loads (pitches.tsx:157, press-releases.tsx:443)', async () => {
      const reads = heldReads<string>();
      const [page, setPage] = createSignal(1);
      const screen = reader(layer, () => ({ key: ['pitches', 'p1', page()], read: reads.read, keepPrevious: true }));
      mount(layer, () => <screen.Reader />);
      await expectSoon(suite, reads.count).toBe(1);
      reads.call(1).answer('page 1');
      await expectSoon(suite, () => screen.result.data()).toBe('page 1');
      expect(screen.result.previous()).toBe(false);
      setPage(2);
      await expectSoon(suite, reads.count).toBe(2);
      expect(screen.result.data()).toBe('page 1');
      expect(screen.result.previous()).toBe(true);
      reads.call(2).answer('page 2');
      await expectSoon(suite, () => screen.result.data()).toBe('page 2');
      expect(screen.result.previous()).toBe(false);
    });

    check('the time of the data is when it was read or written (outreach-report.tsx:58, submission-report.tsx:161)', async () => {
      const time = clock();
      const { read } = countedReads('lines');
      const screen = reader(layer, () => ({ key: ['outreach-report', 'p1'], read }));
      const holder = cacheHolder(layer);
      const before = Date.now();
      mount(layer, () => (
        <>
          <holder.Holder />
          <screen.Reader />
        </>
      ));
      expect(screen.result.readAt()).toBe(0);
      await expectSoon(suite, () => screen.result.data()).toBe('lines');
      const readAt = screen.result.readAt();
      expect(readAt).toBeGreaterThanOrEqual(before);
      expect(readAt).toBeLessThanOrEqual(Date.now());
      time.pass(20_000);
      holder.cache.write(['outreach-report', 'p1'], 'written lines');
      await expectSoon(suite, () => screen.result.data()).toBe('written lines');
      expect(screen.result.readAt()).toBeGreaterThanOrEqual(readAt + 20_000);
    });
  });
}

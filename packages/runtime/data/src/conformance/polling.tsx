// SPDX-License-Identifier: Apache-2.0
// Reading again by itself. One place of the old app polls at a fixed pause, twelve choose the pause from what they just
// read (`alerts.tsx:56`; `reports.tsx:25`, `:142`; `content.tsx:50` and the content screens; `pitches.tsx:471`;
// `submissions.tsx:540`, `:769`, under `apps/web/src/components/` of the old app). The cases use short pauses.
import { createSignal, Show } from 'solid-js';
import { expect } from 'vitest';
import { countedReads, expectSoon, hidePage, mount, pause, reader, type Suite, showPage } from './tools.tsx';

interface Run {
  status: 'running' | 'completed';
}

const step = 20;
const isActive = (run: Run) => run.status === 'running';

/** The rule of the run page, `reports.tsx:142`: while there is no error, poll until the run is no longer active. */
function whileRunning(run: Run | undefined, error: unknown) {
  const goesOn = !error && (!run || isActive(run));
  if (goesOn) return step;
  return false;
}

/** The rule of the content queue, `content.tsx:50-53`: poll while something is under way, from the data alone. */
function whileUnderWay(run: Run | undefined) {
  if (run && isActive(run)) return step;
  return false;
}

export function pollingCases(suite: Suite) {
  const { layer, check } = suite;

  suite.group('polling', () => {
    check('a fixed pause reads again and again while the screen is there, and stops when it leaves (alerts.tsx:56)', async () => {
      const { read, count } = countedReads('inbox');
      const [shown, setShown] = createSignal(true);
      const inbox = reader(layer, () => ({ key: ['research-alerts', 'p1', 0], read, poll: step }));
      mount(layer, () => (
        <Show when={shown()}>
          <inbox.Reader />
        </Show>
      ));
      await expectSoon(suite, count).toBeGreaterThanOrEqual(3);
      setShown(false);
      await pause(step * 2);
      const afterLeaving = count();
      await pause(step * 6);
      expect(count()).toBe(afterLeaving);
    });

    check('a pause chosen from the data reads until the data says it is finished (reports.tsx:142)', async () => {
      const running: Run = { status: 'running' };
      const { read, count } = countedReads<Run>(running, running, { status: 'completed' });
      const run = reader(layer, () => ({ key: ['run', 'p1', 'r1'], read, poll: whileRunning }));
      mount(layer, () => <run.Reader />);
      await expectSoon(suite, () => run.result.data()?.status).toBe('completed');
      await pause(step * 6);
      expect(count()).toBe(3);
    });

    check('a fixed pause goes on after a failed read, and the next answer shows (alerts.tsx:56)', async () => {
      const lost = new Error('unable to reach the server');
      const { read, count } = countedReads<string>('inbox 1', lost, 'inbox 3');
      const inbox = reader(layer, () => ({ key: ['research-alerts', 'p1', 0], read, poll: step }));
      mount(layer, () => <inbox.Reader />);
      await expectSoon(suite, () => inbox.result.data()).toBe('inbox 3');
      expect(inbox.errors).toEqual([lost]);
      await expectSoon(suite, count).toBeGreaterThanOrEqual(5);
    });

    check('a pause chosen from the data alone gets the kept data with the error, and goes on (content.tsx:50-53)', async () => {
      const lost = new Error('unable to reach the server');
      const running: Run = { status: 'running' };
      const { read, count } = countedReads<Run>(running, lost, running, { status: 'completed' });
      const given: Array<{ data: Run | undefined; error: unknown }> = [];
      const poll = (data: Run | undefined, error: unknown) => {
        given.push({ data, error });
        return whileUnderWay(data);
      };
      const queue = reader(layer, () => ({ key: ['content-queue', 'p1'], read, poll }));
      mount(layer, () => <queue.Reader />);
      await expectSoon(suite, () => queue.result.data()?.status).toBe('completed');
      expect(given).toContainEqual({ data: running, error: lost });
      await pause(step * 6);
      expect(count()).toBe(4);
    });

    check('a pause chosen from the error stops after a failed read (reports.tsx:142, content-news.tsx:66)', async () => {
      const lost = new Error('unable to reach the server');
      const { read, count } = countedReads<Run>({ status: 'running' }, lost);
      const run = reader(layer, () => ({ key: ['run', 'p1', 'r1'], read, poll: whileRunning }));
      mount(layer, () => <run.Reader />);
      await expectSoon(suite, () => run.result.failed()).toBe(true);
      expect(run.result.error()).toBe(lost);
      await pause(step * 6);
      expect(count()).toBe(2);
    });

    check('a hidden page does not poll, and polls again when it is shown (library default of the old app)', async () => {
      const { read, count } = countedReads('inbox');
      const inbox = reader(layer, () => ({ key: ['research-alerts', 'p1', 0], read, poll: step }));
      mount(layer, () => <inbox.Reader />);
      await expectSoon(suite, count).toBeGreaterThanOrEqual(2);
      hidePage();
      await pause(step * 2);
      const whenHidden = count();
      await pause(step * 6);
      expect(count()).toBe(whenHidden);
      showPage();
      await expectSoon(suite, count).toBeGreaterThan(whenHidden);
    });
  });
}

// SPDX-License-Identifier: Apache-2.0
/** The question between a click on a saved check and a run that costs money. */
import { ErrorMessage } from '@ever-pinler/kit-ui';
import { type Run, runWatch, type WatchItem } from '@ever-pinler/runtime-api-client/api';
import { mutation, useCache } from '@ever-pinler/runtime-data';
import type { JSX } from '@solidjs/web';
import { onSettled } from 'solid-js';
import { PriceNote, readPrice } from './price.tsx';
import styles from './research.module.css';
import { text } from './texts/texts.ts';

/** The saved check a question is about, and the project it belongs to. */
export interface AskProps {
  item: WatchItem;
  project: string;
  onCancel: () => void;
}

export const priceOf = (props: AskProps) =>
  readPrice(
    () => props.project,
    () => ({ providerId: props.item.providerId, capability: props.item.capability, input: props.item.input }),
  );

/** What stands between a click and something that costs money. It takes the focus, since the button that opened it is gone. */
export function Ask(props: { label: string; onAgree: () => void; children: JSX.Element }) {
  let form: HTMLFormElement | undefined;
  onSettled(() => form?.focus());
  return (
    <form
      ref={(element) => {
        form = element;
      }}
      class={styles.ask}
      aria-label={props.label}
      tabindex="-1"
      onSubmit={(event) => {
        event.preventDefault();
        props.onAgree();
      }}
    >
      {props.children}
    </form>
  );
}

export function AskButtons(props: { label: string; working: boolean; ready: boolean; onCancel: () => void }) {
  return (
    <div class={styles.buttons}>
      <button type="submit" disabled={props.working || !props.ready}>
        {props.working ? text('submitting') : props.label}
      </button>
      <button type="button" class="text-button" disabled={props.working} onClick={() => props.onCancel()}>
        {text('cancel')}
      </button>
    </div>
  );
}

interface AskToRunProps extends AskProps {
  /** What the button says that starts the run. */
  label: string;
  onStarted: (run: Run) => void;
  /** What stands before the price. */
  children?: JSX.Element;
}

/** What running a saved check costs, and the run once a person agrees. */
export function AskToRun(props: AskToRunProps) {
  const cache = useCache();
  const price = priceOf(props);
  // One key for as long as the question stands: a second click after a lost answer gets the run of the first one.
  const requestKey = crypto.randomUUID();
  const run = mutation({
    run: () => runWatch({ path: { id: props.project, itemId: props.item.id }, requestKey }),
    onDone: async (started) => {
      await cache.invalidate(['research', 'runs', props.project]);
      props.onStarted(started);
    },
  });
  return (
    <Ask label={text('costOfRunning', { name: props.item.name })} onAgree={() => run.start()}>
      <div class={styles.figures}>
        {props.children}
        <div role="status" class={styles.figures}>
          <PriceNote price={price.found()} isRead={price.isRead()} />
        </div>
      </div>
      <AskButtons label={props.label} working={run.working()} ready={price.isRead()} onCancel={props.onCancel} />
      <ErrorMessage error={run.error() ?? price.error()} />
    </Ask>
  );
}

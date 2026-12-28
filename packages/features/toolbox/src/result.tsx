// SPDX-License-Identifier: Apache-2.0
import { Link, Status } from '@ever-pinler/kit-ui';
import { getToolRun, type ToolboxRun } from '@ever-pinler/runtime-api-client/api';
import { query, useCache } from '@ever-pinler/runtime-data';
import { For, Match, Show, Switch } from 'solid-js';
import { addressOf } from './addresses.ts';
import { countOf, nameOf, stateColours, timeOf, usdOf } from './parts.tsx';
import { text } from './texts/texts.ts';
import styles from './toolbox.module.css';

type Row = Record<string, unknown>;

const mostColumns = 8;
const whileWorking = 2_000;

const isRow = (value: unknown): value is Row => typeof value === 'object' && value !== null && !Array.isArray(value);

/** A value in one cell or line: words for a simple one, compact JSON for the rest. */
export function valueText(value: unknown): string {
  if (value === null || value === undefined) return '';
  if (typeof value === 'string') return value;
  if (typeof value === 'number') return countOf(value);
  if (typeof value === 'boolean') return value ? text('yes') : text('no');
  const isSimpleList = Array.isArray(value) && value.every((one) => !isRow(one) && !Array.isArray(one));
  if (isSimpleList) return value.map(valueText).join(', ');
  return JSON.stringify(value);
}

/** The names of the columns of rows, in the order they first appear, at most eight. */
export function columnsOf(rows: readonly Row[]): string[] {
  const names = new Set<string>();
  for (const row of rows.slice(0, 50)) for (const name of Object.keys(row)) names.add(name);
  return [...names].slice(0, mostColumns);
}

/** A result in the shape of its job: rows as a table, one result as names with values, anything else as JSON. */
export function ResultView(props: { value: unknown; label: string }) {
  const rows = () => (Array.isArray(props.value) && props.value.every(isRow) ? (props.value as Row[]) : undefined);
  const one = () => (isRow(props.value) ? props.value : undefined);
  return (
    <Switch fallback={<pre aria-label={props.label}>{JSON.stringify(props.value, null, 2)}</pre>}>
      <Match when={rows()}>
        {(found) => (
          <div class="table-scroll" tabindex="0" role="region" aria-label={props.label}>
            <table aria-label={props.label}>
              <thead>
                <tr>
                  <For each={columnsOf(found())}>{(name) => <th scope="col">{name}</th>}</For>
                </tr>
              </thead>
              <tbody>
                <For each={found()}>
                  {(row) => (
                    <tr>
                      <For each={columnsOf(found())}>{(name) => <td>{valueText(row[name])}</td>}</For>
                    </tr>
                  )}
                </For>
              </tbody>
            </table>
          </div>
        )}
      </Match>
      <Match when={one()}>
        {(found) => (
          <dl class={styles.facts} aria-label={props.label}>
            <For each={Object.entries(found())}>
              {([name, value]) => (
                <div>
                  <dt>{name}</dt>
                  <dd>{valueText(value)}</dd>
                </div>
              )}
            </For>
          </dl>
        )}
      </Match>
    </Switch>
  );
}

/** What a run cost: dollars where known, else what the service counted. */
export function costOf(run: Pick<ToolboxRun, 'costUsd' | 'calls'>): string {
  if (run.costUsd !== null && run.costUsd !== undefined) return usdOf(run.costUsd);
  if (run.calls === 0) return usdOf(0);
  return text('costUnknown');
}

/** The receipt of a run: its state, the tool that answered, whose key, what it cost, and when. */
function Receipt(props: { run: ToolboxRun; base: string }) {
  return (
    <p class={styles.receipt}>
      <Status status={stateColours[props.run.state] ?? props.run.state} label={nameOf('state', props.run.state)} />
      <Link class="text-link" href={addressOf(props.base, 'tools', props.run.tool)}>
        {props.run.tool}
      </Link>
      <span>{nameOf('key', props.run.key)}</span>
      <span class={styles.figure}>{costOf(props.run)}</span>
      <span>{text('callsCount', { count: props.run.calls })}</span>
      <span>{timeOf(props.run.finishedAt ?? props.run.startedAt)}</span>
    </p>
  );
}

/** A run with its result, or why it found nothing or failed, and for a job the tools it asked before. */
export function RunView(props: { run: ToolboxRun; base: string; linked?: boolean }) {
  const tried = () => props.run.tried ?? [];
  return (
    <section class={styles.run} aria-label={text('runOf', { tool: props.run.tool })}>
      <Receipt run={props.run} base={props.base} />
      <Show when={props.run.error}>{(error) => <p class="notice error">{error().message}</p>}</Show>
      <Show when={props.run.state === 'nothing'}>
        <p class={styles.muted}>{text('foundNothing')}</p>
      </Show>
      <Show when={props.run.state === 'working'}>
        <p class={styles.muted} role="status">
          {text('stillWorking')}
        </p>
      </Show>
      <Show when={props.run.result !== null && props.run.result !== undefined}>
        <ResultView value={props.run.result} label={text('result')} />
      </Show>
      <Show when={(props.run.leftOut ?? []).length > 0}>
        <p class={styles.muted}>{text('leftOut', { names: (props.run.leftOut ?? []).join(', ') })}</p>
      </Show>
      <Show when={tried().length > 0}>
        <div>
          <h3 class={styles.subheading}>{text('askedBefore')}</h3>
          <ul class={styles.tried}>
            <For each={tried()}>
              {(one) => (
                <li>
                  <span>{one.tool}</span>
                  <span class={styles.muted}>{one.reason ?? nameOf('state', one.state)}</span>
                  <span class={styles.figure}>{costOf({ costUsd: one.costUsd ?? null, calls: one.calls ?? 0 })}</span>
                </li>
              )}
            </For>
          </ul>
        </div>
      </Show>
      <Show when={props.linked}>
        <Link class="text-link" href={`${props.base}/toolbox/runs/${props.run.id}`}>
          {text('openRun')}
        </Link>
      </Show>
    </section>
  );
}

/** Reads a run again while it works. The run a start answered with stands until the first read. */
export function readRun(id: () => string) {
  return query(() => ({
    key: ['toolbox', 'run', id()],
    read: (signal) => getToolRun({ path: { id: id() }, signal }),
    poll: (run) => (run?.state === 'working' ? whileWorking : false),
  }));
}

/** A run just started, followed until it ends. */
export function FollowRun(props: { run: ToolboxRun; base: string }) {
  const cache = useCache();
  cache.write(['toolbox', 'run', props.run.id], props.run);
  const run = readRun(() => props.run.id);
  return <RunView run={run.data() ?? props.run} base={props.base} linked />;
}

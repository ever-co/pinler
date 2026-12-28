// SPDX-License-Identifier: Apache-2.0
import type { SectionProps } from '@ever-pinler/contract-feature';
import { type Column, DataTable } from '@ever-pinler/kit-table';
import { Empty, ErrorMessage, Link, Status } from '@ever-pinler/kit-ui';
import { listRecipeRuns, listToolRuns, type ToolboxRecipeRun, type ToolboxRun } from '@ever-pinler/runtime-api-client/api';
import { query } from '@ever-pinler/runtime-data';
import { Show } from 'solid-js';
import { addressOf } from './addresses.ts';
import { nameOf, stateColours, timeOf, usdOf } from './parts.tsx';
import { costOf } from './result.tsx';
import { text } from './texts/texts.ts';
import styles from './toolbox.module.css';

const pageSize = 50;
const whileWorking = 3_000;

function StateCell(props: { state: string }) {
  return <Status status={stateColours[props.state] ?? props.state} label={nameOf('state', props.state)} />;
}

function toolColumns(base: string): Column<ToolboxRun>[] {
  return [
    {
      id: 'tool',
      label: text('tool'),
      value: (run) => run.tool,
      cell: (run) => (
        <Link class="row-title" href={`${base}/toolbox/runs/${run.id}`}>
          {run.tool}
        </Link>
      ),
      always: true,
    },
    { id: 'state', label: text('state'), value: (run) => nameOf('state', run.state), cell: (run) => <StateCell state={run.state} />, kind: 'choice' },
    { id: 'key', label: text('key'), value: (run) => nameOf('key', run.key), kind: 'choice' },
    { id: 'cost', label: text('cost'), value: (run) => run.costUsd, cell: (run) => <>{costOf(run)}</>, kind: 'number' },
    { id: 'started', label: text('started'), value: (run) => run.startedAt, cell: (run) => <>{timeOf(run.startedAt)}</> },
  ];
}

function recipeColumns(base: string): Column<ToolboxRecipeRun>[] {
  return [
    {
      id: 'recipe',
      label: text('recipe'),
      value: (run) => run.recipe,
      cell: (run) => (
        <Link class="row-title" href={addressOf(base, 'recipes', run.recipe)}>
          {run.recipe}
        </Link>
      ),
      always: true,
    },
    { id: 'state', label: text('state'), value: (run) => nameOf('state', run.state), cell: (run) => <StateCell state={run.state} />, kind: 'choice' },
    { id: 'cost', label: text('cost'), value: (run) => run.costUsd, cell: (run) => <>{usdOf(run.costUsd)}</>, kind: 'number' },
    { id: 'started', label: text('started'), value: (run) => run.startedAt, cell: (run) => <>{timeOf(run.startedAt)}</> },
  ];
}

/** The runs of the workspace, the newest first, with whose key each used and what it cost. */
export default function Runs(props: SectionProps) {
  const runs = query(() => ({
    key: ['toolbox', 'runs', 'tools'],
    read: (signal) => listToolRuns({ query: { limit: pageSize }, signal }),
    poll: (found) => (found?.some(({ state }) => state === 'working') ? whileWorking : false),
  }));
  const recipeRuns = query(() => ({ key: ['toolbox', 'runs', 'recipes'], read: (signal) => listRecipeRuns({ query: { limit: pageSize }, signal }) }));
  return (
    <div class={styles.page}>
      <ErrorMessage error={runs.error() ?? recipeRuns.error()} />
      <section class="panel" aria-labelledby="runs-title">
        <h2 class={styles.heading} id="runs-title">
          {text('toolRuns')}
        </h2>
        <p class={styles.muted}>{text('runsNote')}</p>
        <Show when={runs.data()}>
          {(found) => (
            <Show
              when={found().length > 0}
              fallback={
                <Empty title={text('noRuns')} icon="clock">
                  <Link class="button-link" href={`${props.base}/toolbox`}>
                    {text('findTool')}
                  </Link>
                </Empty>
              }
            >
              <div class={styles.runs}>
                <DataTable label={text('toolRuns')} fileName="toolbox-runs" rows={found()} columns={toolColumns(props.base)} rowId={(run) => run.id} />
              </div>
            </Show>
          )}
        </Show>
      </section>
      <Show when={(recipeRuns.data() ?? []).length > 0}>
        <section class="panel" aria-labelledby="recipe-runs-title">
          <h2 class={styles.heading} id="recipe-runs-title">
            {text('recipeRuns')}
          </h2>
          <DataTable
            label={text('recipeRuns')}
            fileName="toolbox-recipe-runs"
            rows={recipeRuns.data() ?? []}
            columns={recipeColumns(props.base)}
            rowId={(run) => run.id}
          />
        </section>
      </Show>
    </div>
  );
}

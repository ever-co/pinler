// SPDX-License-Identifier: Apache-2.0
import { type SectionProps, sharedKeys } from '@ever-pinler/contract-feature';
import { ForEditors } from '@ever-pinler/contract-feature/view';
import { type Column, DataTable } from '@ever-pinler/kit-table';
import { Empty, ErrorMessage, Icon, Link, NativeSelect, Status } from '@ever-pinler/kit-ui';
import { listProviders, listRuns, type Run, type RunStatus } from '@ever-pinler/runtime-api-client/api';
import { query } from '@ever-pinler/runtime-data';
import { displayTime } from '@ever-pinler/runtime-strings';
import { createSignal, Show } from 'solid-js';
import { costText, isWorking, subjectOf, suppliersOf } from './labels.ts';
import { operationName } from './names.ts';
import styles from './research.module.css';
import { text } from './texts/texts.ts';

const pageSize = 20;
/** The most the API answers at once. */
const mostAtOnce = 200;
const whileWorking = 3_000;
const states: readonly RunStatus[] = ['queued', 'running', 'completed', 'failed'];
const providersKey = [sharedKeys.providers] as const;

/** The runs that match, the newest first, up to `wanted`, read in as few calls as the API allows. */
async function readRuns(project: string, filters: { status?: RunStatus; provider?: string }, wanted: number, signal: AbortSignal) {
  const runs: Run[] = [];
  while (runs.length < wanted) {
    const limit = Math.min(mostAtOnce, wanted - runs.length);
    const page = await listRuns({ path: { id: project }, query: { ...filters, limit, offset: runs.length }, signal });
    runs.push(...page);
    if (page.length < limit) break;
  }
  return runs;
}

/** The runs of a project, the newest first, by state and supplier over every run, with a way to read more. */
export default function Runs(props: SectionProps) {
  const [status, setStatus] = createSignal<RunStatus>();
  const [provider, setProvider] = createSignal<string>();
  const [shown, setShown] = createSignal(pageSize);
  const providers = query(() => ({ key: providersKey, read: (signal) => listProviders({ signal }) }));
  const runs = query(() => ({
    key: ['research', 'runs', props.project.id, status(), provider(), shown()],
    // One more than shown says whether more follow.
    read: (signal) => readRuns(props.project.id, { status: status(), provider: provider() }, shown() + 1, signal),
    poll: (found) => (found?.some((run) => isWorking(run.status)) ? whileWorking : false),
    keepPrevious: true,
  }));
  const rows = () => runs.data()?.slice(0, shown()) ?? [];
  const hasMore = () => (runs.data()?.length ?? 0) > shown();
  const supplierName = (id: string) => providers.data()?.find((found) => found.id === id)?.name ?? id;
  const filter = (next: () => void) => {
    next();
    setShown(pageSize);
  };
  const columns: Column<Run>[] = [
    {
      id: 'started',
      label: text('started'),
      value: (run) => run.createdAt,
      cell: (run) => <time datetime={run.createdAt}>{displayTime(run.createdAt)}</time>,
    },
    {
      id: 'what',
      label: text('what'),
      value: (run) => subjectOf(run.input) ?? operationName(run.capability),
      always: true,
      cell: (run) => (
        <span class={styles.what}>
          <Link class="row-title" href={`${props.base}/runs/${run.id}`}>
            {subjectOf(run.input) ?? operationName(run.capability)}
          </Link>
          <Show when={run.scheduleId}>
            <span class={styles.clock} role="img" aria-label={text('fromSchedule')} title={text('fromSchedule')}>
              <Icon name="calendar-clock" />
            </span>
          </Show>
        </span>
      ),
    },
    {
      id: 'supplier',
      label: text('supplier'),
      value: (run) => `${supplierName(run.providerId)} · ${operationName(run.capability)}`,
    },
    {
      id: 'status',
      label: text('status'),
      value: (run) => text(`state.${run.status}`),
      kind: 'choice',
      cell: (run) => <Status status={run.status} label={text(`state.${run.status}`)} />,
    },
    { id: 'findings', label: text('observations'), value: (run) => run.observations.length, kind: 'number' },
    { id: 'cost', label: text('cost'), value: (run) => run.cost?.amount ?? null, kind: 'number', cell: (run) => costText(run.cost) },
  ];
  const isFiltered = () => status() !== undefined || provider() !== undefined;
  const isEmpty = () => runs.succeeded() && !isFiltered() && rows().length === 0;
  return (
    <section class={`panel ${styles.screen}`} aria-labelledby="runs-title">
      <h2 id="runs-title" class={styles.panelHeading}>
        {text('recorded')}
      </h2>
      <ErrorMessage error={runs.error() ?? providers.error()} />
      <Show
        when={!isEmpty()}
        fallback={
          <Empty title={text('noRuns')} icon="clock">
            <ForEditors first>
              <Link class="button-link" href={`${props.base}/research`}>
                {text('startResearch')}
              </Link>
            </ForEditors>
          </Empty>
        }
      >
        <div class={styles.filters}>
          <label>
            {text('status')}
            <NativeSelect
              value={status() ?? ''}
              choices={[{ value: '', label: text('allStates') }, ...states.map((state) => ({ value: state, label: text(`state.${state}`) }))]}
              onPick={(value) => filter(() => setStatus(states.find((state) => state === value)))}
            />
          </label>
          <label>
            {text('supplier')}
            <NativeSelect
              value={provider() ?? ''}
              choices={[
                { value: '', label: text('allSuppliers') },
                ...suppliersOf(providers.data() ?? []).map((found) => ({ value: found.id, label: found.name })),
              ]}
              onPick={(value) => filter(() => setProvider(value || undefined))}
            />
          </label>
        </div>
        <DataTable
          label={text('recorded')}
          fileName="research-runs"
          rows={rows()}
          columns={columns}
          rowId={(run) => run.id}
          loading={runs.loading()}
          empty={text('noMatch')}
        />
        <div class={styles.foot}>
          <Show when={runs.data()}>
            <p role="status">{text('shown', { count: rows().length })}</p>
          </Show>
          <Show when={hasMore()}>
            <button type="button" class="quiet" disabled={runs.reading()} onClick={() => setShown(shown() + pageSize)}>
              {runs.reading() ? text('loading') : text('loadMore')}
            </button>
          </Show>
        </div>
      </Show>
    </section>
  );
}

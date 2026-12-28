// SPDX-License-Identifier: Apache-2.0
import { type SectionProps, sharedKeys } from '@ever-pinler/contract-feature';
import { ForEditors } from '@ever-pinler/contract-feature/view';
import { type Column, DataTable } from '@ever-pinler/kit-table';
import { Empty, ErrorMessage, Link } from '@ever-pinler/kit-ui';
import { readAll } from '@ever-pinler/runtime-api-client';
import { listProviders, listSchedules, type Schedule, updateSchedule } from '@ever-pinler/runtime-api-client/api';
import { mutation, query, useCache } from '@ever-pinler/runtime-data';
import { displayTime } from '@ever-pinler/runtime-strings';
import { Show } from 'solid-js';
import { keepFocus } from './focus.ts';
import { intervalName } from './intervals.ts';
import { subjectOf } from './labels.ts';
import { operationName } from './names.ts';
import styles from './research.module.css';
import { text } from './texts/texts.ts';

/** The button that pauses or resumes a schedule. Its row is drawn again with the new state. */
const turnId = (schedule: string) => `schedule-${schedule}-turn`;
const nameOf = (schedule: Schedule) => subjectOf(schedule.input) ?? operationName(schedule.capability);

/** The research a project repeats: what is checked, how often and when next, with a way to pause it. */
export default function Schedules(props: SectionProps) {
  const cache = useCache();
  const key = () => [sharedKeys.schedules, props.project.id];
  const providers = query(() => ({ key: [sharedKeys.providers], read: (signal) => listProviders({ signal }) }));
  const schedules = query(() => ({
    key: key(),
    read: (signal) => readAll((page) => listSchedules({ path: { id: props.project.id }, query: page, signal })),
  }));
  const turn = mutation({
    run: ({ id, enabled }: Schedule) => updateSchedule({ path: { id: props.project.id, scheduleId: id }, body: { enabled: !enabled } }),
    onDone: async ({ id }) => {
      await cache.invalidate(key());
      keepFocus(turnId(id));
    },
  });
  const supplierName = (id: string) => providers.data()?.find((found) => found.id === id)?.name ?? id;
  const columns: Column<Schedule>[] = [
    { id: 'what', label: text('what'), value: nameOf, always: true },
    { id: 'operation', label: text('operation'), value: (schedule) => `${operationName(schedule.capability)} · ${supplierName(schedule.providerId)}` },
    { id: 'interval', label: text('interval'), value: (schedule) => intervalName(schedule.intervalMinutes) },
    {
      id: 'next',
      label: text('nextCheck'),
      value: (schedule) => (schedule.enabled ? schedule.nextRunAt : undefined),
      cell: (schedule) => (schedule.enabled ? <time datetime={schedule.nextRunAt}>{displayTime(schedule.nextRunAt)}</time> : undefined),
    },
    {
      id: 'state',
      label: text('state'),
      value: (schedule) => (schedule.enabled ? text('active') : text('paused')),
      kind: 'choice',
      cell: (schedule) => (
        <span class={styles.state}>
          {schedule.enabled ? text('active') : text('paused')}
          <ForEditors>
            <button
              type="button"
              id={turnId(schedule.id)}
              class="text-button"
              aria-label={text(schedule.enabled ? 'pauseOf' : 'resumeOf', { name: nameOf(schedule) })}
              disabled={turn.working()}
              onClick={() => turn.start(schedule)}
            >
              {schedule.enabled ? text('pause') : text('resume')}
            </button>
          </ForEditors>
        </span>
      ),
    },
  ];
  const isEmpty = () => schedules.succeeded() && schedules.data()?.length === 0;
  return (
    <section class={`panel ${styles.plans}`} aria-labelledby="schedules-title">
      <h2 id="schedules-title" class={styles.panelHeading}>
        {text('recurring')}
      </h2>
      <ErrorMessage error={schedules.error() ?? turn.error()} />
      <Show
        when={!isEmpty()}
        fallback={
          <Empty title={text('noSchedules')} icon="calendar-clock">
            <ForEditors first>
              <p>{text('noSchedulesHint')}</p>
              <Link class="button-link" href={`${props.base}/research`}>
                {text('setUpCheck')}
              </Link>
            </ForEditors>
          </Empty>
        }
      >
        <DataTable
          label={text('recurring')}
          fileName="research-schedules"
          rows={schedules.data() ?? []}
          columns={columns}
          rowId={(schedule) => schedule.id}
          loading={schedules.loading()}
        />
      </Show>
    </section>
  );
}

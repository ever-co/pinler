// SPDX-License-Identifier: Apache-2.0
// The reports a project makes over the counts of other projects, and what this project shares with reports of others.
import type { SectionProps } from '@ever-pinler/contract-feature';
import { ForEditors } from '@ever-pinler/contract-feature/view';
import { ErrorMessage, LoadingRows, NativeSelect } from '@ever-pinler/kit-ui';
import { readAll } from '@ever-pinler/runtime-api-client';
import { createAgencyReport, listAgencyReports } from '@ever-pinler/runtime-api-client/api';
import { mutation, query, useCache } from '@ever-pinler/runtime-data';
import { createSignal, Show } from 'solid-js';
import { reportsKey } from './agency.ts';
import styles from './agency.module.css';
import { GivenApprovals } from './agency-approvals.tsx';
import { ManagedReport } from './agency-managed.tsx';
import { text } from './texts/texts.ts';

const longestTitle = 100;

/** Makes a report. It begins empty: nobody has approved anything for it. */
function CreateReport(props: { project: string; onMade: (report: string) => void }) {
  const cache = useCache();
  const [title, setTitle] = createSignal('');
  const create = mutation({
    run: () => createAgencyReport({ path: { id: props.project }, body: { title: title().trim() } }),
    onDone: async (made) => {
      setTitle('');
      props.onMade(made.id);
      await cache.invalidate(reportsKey(props.project));
    },
  });
  return (
    <form
      class={styles.form}
      onSubmit={(event) => {
        event.preventDefault();
        create.start();
      }}
    >
      <label>
        {text('publicTitle')}
        <input required maxlength={longestTitle} value={title()} onInput={(event) => setTitle(event.currentTarget.value)} />
      </label>
      <button type="submit" disabled={create.working() || !title().trim()}>
        {text('createAgencyReport')}
      </button>
      <ErrorMessage error={create.error()} />
    </form>
  );
}

export default function AgencyReports(props: SectionProps) {
  const [picked, setPicked] = createSignal('');
  const reports = query(() => ({
    key: reportsKey(props.project.id),
    read: (signal) => readAll((page) => listAgencyReports({ path: { id: props.project.id }, query: page, signal })),
  }));
  const report = () => reports.data()?.find((one) => one.id === picked()) ?? reports.data()?.[0];
  const choices = () => (reports.data() ?? []).map((one) => ({ value: one.id, label: one.title }));
  return (
    <div class={styles.page}>
      <section class={`panel ${styles.part}`} aria-labelledby="agency-managed">
        <h2 id="agency-managed" class={styles.title}>
          {text('managedReports')}
        </h2>
        <ErrorMessage error={reports.error()} />
        <Show when={reports.loading()}>
          <LoadingRows label={text('loadingAgencyReports')} rows={2} />
        </Show>
        <div class={styles.pair}>
          <Show when={report()}>
            {(shown) => (
              <label class={styles.pick} for="agency-report">
                {text('managedReport')}
                <NativeSelect id="agency-report" value={shown().id} choices={choices()} onPick={setPicked} />
              </label>
            )}
          </Show>
          <ForEditors first={reports.data()?.length === 0} missing={text('noAgencyReports')}>
            <CreateReport project={props.project.id} onMade={setPicked} />
          </ForEditors>
        </div>
      </section>
      <Show when={report()?.id} keyed>
        {(id) => <Show when={report()}>{(shown) => <ManagedReport project={props.project.id} id={id} report={shown()} />}</Show>}
      </Show>
      <GivenApprovals project={props.project.id} />
    </div>
  );
}

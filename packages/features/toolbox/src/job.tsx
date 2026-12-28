// SPDX-License-Identifier: Apache-2.0
import type { SectionProps } from '@ever-pinler/contract-feature';
import { ForEditors } from '@ever-pinler/contract-feature/view';
import { ErrorMessage, Field, Link } from '@ever-pinler/kit-ui';
import { ApiError } from '@ever-pinler/runtime-api-client';
import { describeJob, runJob, type ToolboxJobDetails } from '@ever-pinler/runtime-api-client/api';
import { mutation, query, useCache } from '@ever-pinler/runtime-data';
import { useParams } from '@solidjs/router';
import { createSignal, For, Show } from 'solid-js';
import { addressOf, idOf } from './addresses.ts';
import { InputFields, problemsOf } from './form.tsx';
import { asBody, fieldsOf, type LocalProblem, togetherOf, valuesOf } from './input.ts';
import { countOf, nameOf, pricesOf } from './parts.tsx';
import { FollowRun } from './result.tsx';
import { text } from './texts/texts.ts';
import styles from './toolbox.module.css';

function About(props: { job: ToolboxJobDetails; base: string }) {
  return (
    <section class="panel" aria-labelledby="job-title">
      <div class={styles.itemHead}>
        <h2 class={styles.title} id="job-title">
          {props.job.title}
        </h2>
        <span class={styles.meta}>{props.job.area}</span>
      </div>
      <p class={styles.muted}>{props.job.about}</p>
      <p class={styles.meta}>
        {nameOf('gives', props.job.gives)}
        <Show when={props.job.personal}> · {text('aboutPersons')}</Show>
      </p>
      <Show when={props.job.asks.length > 0}>
        <ul class={styles.asks} aria-label={text('asks')}>
          <For each={props.job.asks}>{(ask) => <li>{ask}</li>}</For>
        </ul>
      </Show>
      <h3 class={styles.subheading}>{text('toolsCount', { count: props.job.toolList.length })}</h3>
      <ul class={styles.list}>
        <For each={props.job.toolList}>
          {(tool) => (
            <li class={styles.row}>
              <Link class="row-title" href={addressOf(props.base, 'tools', tool.id)}>
                {tool.title}
              </Link>
              <span class={styles.meta}>{tool.service.title}</span>
              <span class={styles.figure}>{pricesOf(tool.prices)}</span>
              <span class={styles.meta}>{tool.needsKey ? text('needsKey') : text('noKey')}</span>
            </li>
          )}
        </For>
      </ul>
    </section>
  );
}

/** The form of what the job takes, with the most the whole run may cost; the run asks its tools in turn. */
function RunForm(props: { job: ToolboxJobDetails; base: string }) {
  const cache = useCache();
  const fields = () => fieldsOf(props.job.input);
  const [local, setLocal] = createSignal<LocalProblem[]>([]);
  const start = mutation({
    run: (body: { input: Record<string, unknown>; mostUsd?: number }) => runJob({ path: { id: props.job.id }, body: { ...body, input: asBody(body.input) } }),
    onDone: () => cache.invalidate(['toolbox', 'runs']),
  });
  const serverProblems = () => {
    const error = start.error();
    return error instanceof ApiError ? error.problems : [];
  };
  function submit(event: SubmitEvent & { currentTarget: HTMLFormElement }) {
    event.preventDefault();
    const form = new FormData(event.currentTarget);
    const { values, problems } = valuesOf(fields(), form);
    const most = String(form.get('mostUsd') ?? '').trim();
    setLocal(problems);
    if (problems.length > 0) return;
    start.start({ input: values, mostUsd: most === '' ? undefined : Number(most) });
  }
  return (
    <section class="panel" aria-labelledby="run-job-title">
      <h2 class={styles.heading} id="run-job-title">
        {text('runJob')}
      </h2>
      <p class={styles.muted}>{text('runJobNote')}</p>
      <form class={styles.form} novalidate onSubmit={submit}>
        <InputFields fields={fields()} together={togetherOf(props.job.input)} problems={problemsOf(local(), serverProblems())} disabled={start.working()} />
        <Field label={text('mostForRun')} note={text('optional')} help={text('mostForRunHelp')}>
          {(control) => (
            <input id={control.id} name="mostUsd" type="number" min="0" step="any" inputmode="decimal" class={styles.narrow} aria-describedby={control.describedBy} disabled={start.working()} />
          )}
        </Field>
        <div class={styles.buttons}>
          <button type="submit" class="primary" disabled={start.working()}>
            {start.working() ? text('running') : text('run')}
          </button>
          <span class={styles.meta}>{text('keylessOfJob', { count: props.job.toolList.length, keyless: countOf(props.job.keylessTools) })}</span>
        </div>
      </form>
      <ErrorMessage error={start.error()} />
      <Show when={start.answer()} keyed>
        {(run) => <FollowRun run={run} base={props.base} />}
      </Show>
    </section>
  );
}

/** One job: what it does, the tools that do it, and a form to run it without naming a tool. */
export default function Job(props: SectionProps) {
  const params = useParams<{ job: string }>();
  const id = () => idOf(params.job);
  const job = query(() => ({ key: ['toolbox', 'job', id()], read: (signal) => describeJob({ path: { id: id() }, signal }) }));
  return (
    <div class={styles.page}>
      <ErrorMessage error={job.error()} />
      <Show when={job.data()}>
        {(found) => (
          <>
            <About job={found()} base={props.base} />
            <ForEditors>
              <RunForm job={found()} base={props.base} />
            </ForEditors>
          </>
        )}
      </Show>
    </div>
  );
}

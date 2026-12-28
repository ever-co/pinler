// SPDX-License-Identifier: Apache-2.0
import type { SectionProps } from '@ever-pinler/contract-feature';
import { ForEditors } from '@ever-pinler/contract-feature/view';
import { ErrorMessage, Link, Source } from '@ever-pinler/kit-ui';
import { ApiError } from '@ever-pinler/runtime-api-client';
import { describeTool, priceTool, runTool, type ToolboxPriced, type ToolboxToolDetails } from '@ever-pinler/runtime-api-client/api';
import { mutation, query, useCache } from '@ever-pinler/runtime-data';
import { useParams } from '@solidjs/router';
import { createSignal, Show } from 'solid-js';
import { addressOf, idOf } from './addresses.ts';
import { InputFields, problemsOf } from './form.tsx';
import { asBody, fieldsOf, type LocalProblem, togetherOf, valuesOf } from './input.ts';
import { nameOf, pricesOf, usdOf } from './parts.tsx';
import { FollowRun, ResultView } from './result.tsx';
import { text } from './texts/texts.ts';
import styles from './toolbox.module.css';

/** The most a run may cost, its figure set as a price tag, and whether it is long work. */
function Priced(props: { priced: ToolboxPriced }) {
  const most = () => (props.priced.mostUsd === null || props.priced.mostUsd === undefined ? text('priceUnknown') : usdOf(props.priced.mostUsd));
  return (
    <span class={styles.receipt} role="status">
      <span>
        {text('atMost')} <span class={styles.figure}>{most()}</span>
      </span>
      <Show when={props.priced.waits}>
        <span>{text('longWork')}</span>
      </Show>
    </span>
  );
}

function About(props: { tool: ToolboxToolDetails; base: string }) {
  const tool = () => props.tool;
  return (
    <section class="panel" aria-labelledby="tool-title">
      <div class={styles.itemHead}>
        <h2 class={styles.title} id="tool-title">
          {tool().title}
        </h2>
        <Source raw={tool().service.home} />
      </div>
      <p class={styles.muted}>{tool().about}</p>
      <Show when={tool().warning}>{(warning) => <p class="notice">{warning()}</p>}</Show>
      <dl class={styles.facts}>
        <div>
          <dt>{text('price')}</dt>
          <dd class={styles.figure}>{pricesOf(tool().prices)}</dd>
        </div>
        <div>
          <dt>{text('service')}</dt>
          <dd>{tool().service.title}</dd>
        </div>
        <div>
          <dt>{text('key')}</dt>
          <dd>
            <Show when={tool().needsKey} fallback={text('noKey')}>
              <Link class="text-link" href={addressOf(props.base, 'connections', tool().service.id)}>
                {text('connectService', { service: tool().service.title })}
              </Link>
            </Show>
          </dd>
        </div>
        <Show when={tool().job}>
          {(job) => (
            <div>
              <dt>{text('job')}</dt>
              <dd>
                <Link class="text-link" href={addressOf(props.base, 'jobs', job())}>
                  {job()}
                </Link>
              </dd>
            </div>
          )}
        </Show>
        <div>
          <dt>{text('effect')}</dt>
          <dd>{nameOf('effect', tool().effect)}</dd>
        </div>
        <div>
          <dt>{text('checked')}</dt>
          <dd>{tool().checked}</dd>
        </div>
      </dl>
      <Show when={tool().personal}>
        <p class={styles.muted}>{text('personalNote')}</p>
      </Show>
      <p class={styles.muted}>
        {text('termsOf', { service: tool().service.title })} <Source raw={tool().terms.source} />
        <Show when={tool().terms.note}>{(note) => <> {note()}</>}</Show>
      </p>
    </section>
  );
}

function Example(props: { tool: ToolboxToolDetails }) {
  return (
    <Show when={props.tool.example}>
      {(example) => (
        <details class={`panel ${styles.example}`}>
          <summary>{text('example')}</summary>
          <ResultView value={example().answer} label={text('exampleAnswer')} />
          <pre aria-label={text('exampleInput')}>{JSON.stringify(example().input, null, 2)}</pre>
        </details>
      )}
    </Show>
  );
}

/** The form made from what the tool takes, with its price before the run and the run once it started. */
function RunForm(props: { tool: ToolboxToolDetails; base: string }) {
  const cache = useCache();
  const fields = () => fieldsOf(props.tool.input);
  const [local, setLocal] = createSignal<LocalProblem[]>([]);
  const price = mutation({ run: (input: Record<string, unknown>) => priceTool({ path: { id: props.tool.id }, body: { input: asBody(input) } }) });
  const start = mutation({
    run: (input: Record<string, unknown>) => runTool({ path: { id: props.tool.id }, body: { input: asBody(input) } }),
    onDone: () => cache.invalidate(['toolbox', 'runs']),
  });
  const serverProblems = () => {
    const error = start.error() ?? price.error();
    return error instanceof ApiError ? error.problems : [];
  };
  function submit(event: SubmitEvent & { currentTarget: HTMLFormElement }) {
    event.preventDefault();
    const { values, problems } = valuesOf(fields(), new FormData(event.currentTarget));
    setLocal(problems);
    if (problems.length > 0) return;
    const wantsPrice = (event.submitter as HTMLButtonElement | null)?.value === 'price';
    if (wantsPrice) {
      start.reset();
      price.start(values);
    } else {
      price.reset();
      start.start(values);
    }
  }
  return (
    <section class="panel" aria-labelledby="run-title">
      <h2 class={styles.heading} id="run-title">
        {text('runTool')}
      </h2>
      <form class={styles.form} novalidate onSubmit={submit}>
        <InputFields fields={fields()} together={togetherOf(props.tool.input)} problems={problemsOf(local(), serverProblems())} disabled={start.working()} />
        <div class={styles.buttons}>
          <button type="submit" class="primary" value="run" disabled={start.working()}>
            {start.working() ? text('running') : text('run')}
          </button>
          <button type="submit" value="price" disabled={price.working() || start.working()}>
            {text('priceIt')}
          </button>
          <Show when={price.answer()}>
            {(priced) => (
              <Priced priced={priced()} />
            )}
          </Show>
        </div>
      </form>
      <ErrorMessage error={start.error() ?? price.error()} />
      <Show when={start.answer()} keyed>
        {(run) => <FollowRun run={run} base={props.base} />}
      </Show>
    </section>
  );
}

/** One tool: what it does, costs and takes, an example, and a form to run it. */
export default function Tool(props: SectionProps) {
  const params = useParams<{ tool: string }>();
  const id = () => idOf(params.tool);
  const tool = query(() => ({ key: ['toolbox', 'tool', id()], read: (signal) => describeTool({ path: { id: id() }, signal }) }));
  return (
    <div class={styles.page}>
      <ErrorMessage error={tool.error()} />
      <Show when={tool.data()}>
        {(found) => (
          <>
            <About tool={found()} base={props.base} />
            <Example tool={found()} />
            <ForEditors>
              <RunForm tool={found()} base={props.base} />
            </ForEditors>
          </>
        )}
      </Show>
    </div>
  );
}

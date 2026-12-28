// SPDX-License-Identifier: Apache-2.0
import { ForEditors } from '@ever-pinler/contract-feature/view';
import { ErrorMessage, Status } from '@ever-pinler/kit-ui';
import { ApiError } from '@ever-pinler/runtime-api-client';
import {
  describeRecipe,
  getRecipeRun,
  planRecipe,
  runRecipe,
  type ToolboxRecipe,
  type ToolboxRecipePlan,
  type ToolboxRecipeRun,
} from '@ever-pinler/runtime-api-client/api';
import { mutation, query, useCache } from '@ever-pinler/runtime-data';
import { useParams } from '@solidjs/router';
import { createSignal, For, Show } from 'solid-js';
import { idOf } from './addresses.ts';
import { InputFields, problemsOf } from './form.tsx';
import { fieldsOf, type LocalProblem, togetherOf, valuesOf } from './input.ts';
import { countOf, nameOf, stateColours, timeOf, usdOf } from './parts.tsx';
import { ResultView, valueText } from './result.tsx';
import { text } from './texts/texts.ts';
import styles from './toolbox.module.css';

type Step = { id: string; title: string; job?: string; tool?: string; each?: string; optional?: boolean };

const whileWorking = 2_000;

function stepsOf(recipe: ToolboxRecipe): Step[] {
  return Array.isArray(recipe.steps) ? (recipe.steps as Step[]) : [];
}

function Plan(props: { plan: ToolboxRecipePlan }) {
  const most = () => (props.plan.mostUsd === null || props.plan.mostUsd === undefined ? text('priceUnknown') : usdOf(props.plan.mostUsd));
  return (
    <div class={styles.run}>
      <p class={styles.receipt} role="status">
        <span>
          {text('atMost')} <span class={styles.figure}>{most()}</span>
        </span>
        <span>{text('callsAtMost', { count: props.plan.calls })}</span>
        <span>{props.plan.canRun ? text('canRun') : text('cannotRun')}</span>
      </p>
      <div class="table-scroll" tabindex="0" role="region" aria-label={text('plan')}>
        <table aria-label={text('plan')}>
          <thead>
            <tr>
              <th scope="col">{text('step')}</th>
              <th scope="col">{text('tool')}</th>
              <th scope="col">{text('calls')}</th>
              <th scope="col">{text('price')}</th>
            </tr>
          </thead>
          <tbody>
            <For each={props.plan.steps}>
              {(step) => (
                <tr>
                  <td>{step.title}</td>
                  <td>{step.tool ?? text('noToolYet')}</td>
                  <td class={styles.number}>{countOf(step.calls)}</td>
                  <td class={styles.figure}>{step.mostUsd === null || step.mostUsd === undefined ? text('priceUnknown') : usdOf(step.mostUsd)}</td>
                </tr>
              )}
            </For>
          </tbody>
        </table>
      </div>
    </div>
  );
}

function RecipeRun(props: { run: ToolboxRecipeRun }) {
  const cache = useCache();
  cache.write(['toolbox', 'recipe-run', props.run.id], props.run);
  const run = query(() => ({
    key: ['toolbox', 'recipe-run', props.run.id],
    read: (signal) => getRecipeRun({ path: { id: props.run.id }, signal }),
    poll: (found) => (found?.state === 'working' ? whileWorking : false),
  }));
  const shown = () => run.data() ?? props.run;
  const notes = () => (Array.isArray(shown().notes) ? (shown().notes as unknown[]) : []);
  return (
    <section class={styles.run} aria-label={text('recipeRun')}>
      <p class={styles.receipt}>
        <Status status={stateColours[shown().state] ?? shown().state} label={nameOf('state', shown().state)} />
        <span class={styles.figure}>{usdOf(shown().costUsd)}</span>
        <span>{text('callsCount', { count: shown().calls })}</span>
        <span>{timeOf(shown().finishedAt ?? shown().startedAt)}</span>
      </p>
      <Show when={shown().error}>{(error) => <p class="notice error">{error()}</p>}</Show>
      <Show when={notes().length > 0}>
        <ul class={styles.tried} aria-label={text('notes')}>
          <For each={notes()}>{(note) => <li>{valueText(note)}</li>}</For>
        </ul>
      </Show>
      <Show when={shown().result !== null && shown().result !== undefined}>
        <ResultView value={shown().result} label={text('result')} />
      </Show>
    </section>
  );
}

function RunForm(props: { recipe: ToolboxRecipe }) {
  const fields = () => fieldsOf(props.recipe.input);
  const [local, setLocal] = createSignal<LocalProblem[]>([]);
  const plan = mutation({ run: (body: { input: Record<string, unknown>; sample: boolean }) => planRecipe({ path: { id: props.recipe.id }, body }) });
  const start = mutation({ run: (body: { input: Record<string, unknown>; sample: boolean }) => runRecipe({ path: { id: props.recipe.id }, body }) });
  const serverProblems = () => {
    const error = start.error() ?? plan.error();
    return error instanceof ApiError ? error.problems : [];
  };
  function submit(event: SubmitEvent & { currentTarget: HTMLFormElement }) {
    event.preventDefault();
    const form = new FormData(event.currentTarget);
    const { values, problems } = valuesOf(fields(), form);
    setLocal(problems);
    if (problems.length > 0) return;
    const body = { input: values, sample: form.get('sample') !== null };
    if ((event.submitter as HTMLButtonElement | null)?.value === 'plan') plan.start(body);
    else start.start(body);
  }
  return (
    <section class="panel" aria-labelledby="run-recipe-title">
      <h2 class={styles.heading} id="run-recipe-title">
        {text('runRecipe')}
      </h2>
      <form class={styles.form} novalidate onSubmit={submit}>
        <InputFields fields={fields()} together={togetherOf(props.recipe.input)} problems={problemsOf(local(), serverProblems())} disabled={start.working()} />
        <label class="check">
          <input type="checkbox" name="sample" />
          <span>{text('sample')}</span>
        </label>
        <div class={styles.buttons}>
          <button type="submit" class="primary" value="run" disabled={start.working()}>
            {text('run')}
          </button>
          <button type="submit" value="plan" disabled={plan.working()}>
            {text('planIt')}
          </button>
        </div>
      </form>
      <ErrorMessage error={start.error() ?? plan.error()} />
      <Show when={plan.answer()}>{(found) => <Plan plan={found()} />}</Show>
      <Show when={start.answer()} keyed>
        {(run) => <RecipeRun run={run} />}
      </Show>
    </section>
  );
}

/** One recipe: its steps over jobs, the plan with its price before the start, and its run. */
export default function Recipe() {
  const params = useParams<{ recipe: string }>();
  const id = () => idOf(params.recipe);
  const recipe = query(() => ({ key: ['toolbox', 'recipe', id()], read: (signal) => describeRecipe({ path: { id: id() }, signal }) }));
  return (
    <div class={styles.page}>
      <ErrorMessage error={recipe.error()} />
      <Show when={recipe.data()}>
        {(found) => (
          <>
            <section class="panel" aria-labelledby="recipe-title">
              <h2 class={styles.title} id="recipe-title">
                {found().title}
              </h2>
              <p class={styles.muted}>{found().about}</p>
              <ol class={styles.steps} aria-label={text('steps')}>
                <For each={stepsOf(found())}>
                  {(step) => (
                    <li>
                      <span>{step.title}</span>
                      <span class={styles.meta}>
                        {step.job ?? step.tool}
                        <Show when={step.each}> · {text('eachItem')}</Show>
                        <Show when={step.optional}> · {text('optionalStep')}</Show>
                      </span>
                    </li>
                  )}
                </For>
              </ol>
            </section>
            <ForEditors>
              <RunForm recipe={found()} />
            </ForEditors>
          </>
        )}
      </Show>
    </div>
  );
}

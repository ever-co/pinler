// SPDX-License-Identifier: Apache-2.0
import { ErrorMessage, Link } from '@ever-pinler/kit-ui';
import { listVisibilityStatements, type StatementView } from '@ever-pinler/runtime-api-client/api';
import { query } from '@ever-pinler/runtime-data';
import { For, Show } from 'solid-js';
import type { createFilters } from './filters.tsx';
import { text } from './texts/texts.ts';
import styles from './visibility.module.css';

const numbers = new Intl.NumberFormat('en');
const list = new Intl.ListFormat('en', { type: 'conjunction' });

type Filters = ReturnType<typeof createFilters>;

/** One statement: its latest wording, who makes it, and up to two other wordings. Each leads to its answer. */
function Statement(props: { statement: StatementView; titles: Map<string, string>; base: string }) {
  const engines = () => list.format(props.statement.routes.map((route) => props.titles.get(route) ?? route));
  const answers = () => text('statementAnswers', { count: props.statement.answers, number: numbers.format(props.statement.answers) });
  const line = () => text('statementMade', { answers: answers(), engines: engines() });
  return (
    <li>
      <p class={styles.muted}>
        <Show when={props.statement.tone}>{(tone) => <>{text(`toneIs.${tone()}`)} · </>}</Show>
        {line()}
      </p>
      <ul class={styles.wordings}>
        <For each={props.statement.examples}>
          {(example) => (
            <li>
              <Link class="text-link" href={`${props.base}/visibility/answers/${example.answerId}`}>
                {example.text}
              </Link>
            </li>
          )}
        </For>
      </ul>
    </li>
  );
}

/** What the engines say of the brand again and again. Nothing shows while no two answers say the same. */
export function Statements(props: { project: string; base: string; filters: Filters }) {
  const asked = () => props.filters.asked();
  const found = query(() => ({
    key: ['visibility', 'statements', props.project, asked()],
    read: (signal) => listVisibilityStatements({ path: { id: props.project }, query: asked(), signal }),
    keepPrevious: true,
  }));
  return (
    <>
      <ErrorMessage error={found.error()} />
      <Show when={found.data()?.statements.length ? found.data() : undefined}>
        {(view) => (
          <section class="panel" aria-labelledby="tone-statements">
            <h2 id="tone-statements" class={styles.heading}>{text('statementsTitle')}</h2>
            <p class={styles.hint}>
              {text('statementsNote', { read: numbers.format(view().read) })}
              <Show when={view().alone > 0}> {text('statementsAlone', { count: view().alone, alone: numbers.format(view().alone) })}</Show>
            </p>
            <ol class={styles.quotes}>
              <For each={view().statements}>{(statement) => <Statement statement={statement} titles={props.filters.titles()} base={props.base} />}</For>
            </ol>
          </section>
        )}
      </Show>
    </>
  );
}

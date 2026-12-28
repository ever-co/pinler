// SPDX-License-Identifier: Apache-2.0
import type { SectionProps } from '@ever-pinler/contract-feature';
import { ErrorMessage, Link, LoadingRows } from '@ever-pinler/kit-ui';
import {
  type EngineChoice,
  type EngineView,
  listVisibilityEngines,
  type OutcomesView,
  type ProjectionView,
  projectVisibilityCost,
  saveVisibilityEngines,
} from '@ever-pinler/runtime-api-client/api';
import { mutation, query, useCache } from '@ever-pinler/runtime-data';
import { createMemo, createSignal, For, Show } from 'solid-js';
import { Imports } from './imports.tsx';
import { Notices } from './notices.tsx';
import { money, price } from './parts.tsx';
import { RouteStatus } from './route-status.tsx';
import { text } from './texts/texts.ts';
import styles from './visibility.module.css';

const numbers = new Intl.NumberFormat('en');
const percent = new Intl.NumberFormat('en', { style: 'percent', maximumFractionDigits: 0 });
/** The most samples a day a person may choose here; the server may allow fewer. */
const mostSamples = 7;
const kinds = ['app', 'model', 'model_search'] as const;
const searchStates = ['shown', 'hidden', 'not_offered'] as const;

type Choice = { enabled: boolean; samplesPerDay: number };

const keyOf = (engine: Pick<EngineView, 'plugin' | 'route'>) => `${engine.plugin} ${engine.route}`;

function kindName(kind: string) {
  const known = kinds.find((one) => one === kind);
  return known ? text(`kind.${known}`) : kind;
}

function searchesName(searches: string) {
  const known = searchStates.find((one) => one === searches);
  return known ? text(`searches.${known}`) : searches;
}

function priceLine(engine: EngineView) {
  const fast = text('priceFast', { price: price(engine.fastMicros) });
  if (engine.slowMicros === null || engine.slowMicros === undefined) return fast;
  return `${fast}, ${text('priceSlow', { price: price(engine.slowMicros) })}`;
}

/** Where an engine asks from: the markets it reaches, and those it answers from its default place. */
function reachLine(engine: EngineView) {
  const own = engine.markets.filter((market) => !market.defaultPlace).map((market) => market.country);
  const away = engine.markets.filter((market) => market.defaultPlace).map((market) => market.country);
  const lines: string[] = [];
  if (own.length > 0) lines.push(text('asksFrom', { countries: own.join(', ') }));
  if (away.length > 0) lines.push(text('defaultPlace', { countries: away.join(', ') }));
  return lines.join(' ');
}

/** How a month of tracking adds up, for the choice on the screen. */
function Projection(props: { projection: ProjectionView | undefined; changed: boolean; engines: number }) {
  return (
    <section class={styles.asked} aria-label={text('monthlyCost')} aria-live="polite">
      <Show when={props.projection} fallback={<p class={styles.muted}>{text('workingOut')}</p>}>
        {(found) => (
          <>
            <p class={styles.figure}>{text('perMonth', { price: money(found().monthlyMicros) })}</p>
            <p class={styles.facts}>
              <span>
                {text('samplesLine', {
                  count: found().samplesPerMonth,
                  samples: numbers.format(found().samplesPerMonth),
                  prompts: numbers.format(found().prompts),
                  engines: numbers.format(props.engines),
                })}
              </span>
              <span>{text('runEveryPrompt', { price: price(found().runNowMicros) })}</span>
              <span>{found().judgeMicros > 0 ? text('judgeAdds', { price: price(found().judgeMicros) }) : text('namesOnly')}</span>
            </p>
          </>
        )}
      </Show>
      <Show when={props.changed}>
        <p class="notice">{text('notSaved')}</p>
      </Show>
    </section>
  );
}

/** How the answers of an engine ended in the last 30 days: how often it declined, then what that is counted from. A
 * refusal is no mention, and an answer that did not know the brand is counted apart from one that does not name it. */
function Outcomes(props: { outcomes: OutcomesView }) {
  const asked = () => props.outcomes.answered + props.outcomes.refused;
  const rate = () => props.outcomes.refusalRate;
  return (
    <Show when={rate() !== null && rate() !== undefined} fallback={<div class={styles.outcomes}>{text('noAnswersYet')}</div>}>
      <div class={styles.outcomes}>
        <span class={styles.outcomeRate}>{text('refusedRate', { rate: percent.format(rate() ?? 0) })}</span>
        <span>{text('refusedOf', { count: asked(), refused: numbers.format(props.outcomes.refused), answers: numbers.format(asked()) })}</span>
        <Show when={props.outcomes.knowsNothing > 0}>
          <span>{text('knewNothing', { count: props.outcomes.knowsNothing, answers: numbers.format(props.outcomes.knowsNothing) })}</span>
        </Show>
        <Show when={props.outcomes.empty > 0}>
          <span>{text('emptyAnswers', { count: props.outcomes.empty, answers: numbers.format(props.outcomes.empty) })}</span>
        </Show>
      </div>
    </Show>
  );
}

interface RowProps {
  engine: EngineView;
  choice: Choice;
  onChange: (choice: Choice) => void;
}

function EngineRow(props: RowProps) {
  const id = () => `engine-${props.engine.plugin}-${props.engine.route}`.replace(/[^\w-]/g, '-');
  return (
    <tr>
      <td>
        <div class={styles.engineCell}>
          <label class="check">
            <input
              type="checkbox"
              checked={props.choice.enabled}
              disabled={!props.engine.offered}
              onChange={(event) => props.onChange({ ...props.choice, enabled: event.currentTarget.checked })}
            />
            <span class={styles.engineTitle}>{props.engine.title}</span>
          </label>
          <span class={styles.variantMeta}>
            {kindName(props.engine.kind)} · {searchesName(props.engine.searches)}
          </span>
          <Show when={!props.engine.offered}>
            <span class={styles.variantMeta}>{text('notOffered')}</span>
          </Show>
        </div>
      </td>
      <td class={styles.price} data-label={text('pricePerAnswer')}>
        {priceLine(props.engine)}
      </td>
      <td data-label={text('samplesPerDay')}>
        <label class={styles.samples}>
          <span class={styles.offscreen}>{text('samplesOf', { engine: props.engine.title })}</span>
          <input
            id={id()}
            type="number"
            inputmode="numeric"
            min={1}
            max={mostSamples}
            value={props.choice.samplesPerDay}
            disabled={!props.engine.offered}
            onChange={(event) => {
              const samples = Math.round(Number(event.currentTarget.value));
              const bounded = Math.min(mostSamples, Math.max(1, Number.isFinite(samples) ? samples : 1));
              event.currentTarget.value = String(bounded);
              props.onChange({ ...props.choice, samplesPerDay: bounded });
            }}
          />
        </label>
      </td>
      <td class={styles.reach} data-label={text('markets')}>
        {reachLine(props.engine)}
      </td>
      <td data-label={text('lastDays')}>
        <Outcomes outcomes={props.engine.outcomes} />
      </td>
    </tr>
  );
}

/** The answer engines of a project: which ask its prompts, how often a day, and what that costs a month before saving. */
export default function Engines(props: SectionProps) {
  const id = () => props.project.id;
  const cache = useCache();
  const list = query(() => ({ key: ['visibility', 'engines', id()], read: (signal) => listVisibilityEngines({ path: { id: id() }, signal }) }));
  const [edits, setEdits] = createSignal<Record<string, Choice>>({});
  const engines = () => list.data()?.engines ?? [];
  const titles = createMemo(() => new Map(engines().map((engine) => [keyOf(engine), engine.title])));
  const saved = (engine: EngineView): Choice => ({ enabled: engine.enabled, samplesPerDay: engine.samplesPerDay });
  const choiceOf = (engine: EngineView) => edits()[keyOf(engine)] ?? saved(engine);
  const chosen = createMemo((): EngineChoice[] =>
    engines()
      .filter((engine) => engine.offered && choiceOf(engine).enabled)
      .map((engine) => ({ plugin: engine.plugin, route: engine.route, samplesPerDay: choiceOf(engine).samplesPerDay, enabled: true })),
  );
  const changed = createMemo(() =>
    engines().some((engine) => {
      const now = choiceOf(engine);
      const before = saved(engine);
      if (now.enabled !== before.enabled) return true;
      return now.enabled && now.samplesPerDay !== before.samplesPerDay;
    }),
  );
  const projection = query(() => ({
    key: ['visibility', 'projection', id(), JSON.stringify(chosen())],
    read: (signal) => projectVisibilityCost({ path: { id: id() }, body: { engines: chosen() }, signal }),
  }));
  const shown = () => (changed() ? projection.data() : list.data()?.projection);
  const save = mutation({
    run: () => saveVisibilityEngines({ path: { id: id() }, body: { engines: chosen() } }),
    onDone: (view) => {
      cache.write(['visibility', 'engines', id()], view);
      void cache.invalidate(['visibility', 'status', id()]);
      setEdits({});
    },
  });
  const change = (engine: EngineView, choice: Choice) => setEdits((now) => ({ ...now, [keyOf(engine)]: choice }));
  return (
    <div class={styles.page}>
      <Notices project={id()} base={props.base} open="engines" />
      <Projection projection={shown()} changed={changed()} engines={chosen().length} />
      <ErrorMessage error={list.error() ?? save.error() ?? (changed() ? projection.error() : undefined)} />
      <section class="panel" aria-labelledby="visibility-engines">
        <div class={styles.listHead}>
          <h2 id="visibility-engines" class={styles.heading}>
            {text('engineList')}
          </h2>
          <div class={styles.buttons}>
            <Show when={changed()}>
              <button type="button" class="quiet" disabled={save.working()} onClick={() => setEdits({})}>
                {text('undoChanges')}
              </button>
            </Show>
            <button type="button" class="primary" disabled={!changed() || save.working()} onClick={() => save.start()}>
              {save.working() ? text('saving') : text('saveEngines')}
            </button>
          </div>
        </div>
        <Show when={!list.loading()} fallback={<LoadingRows label={text('enginesLoading')} />}>
          <Show
            when={engines().length > 0}
            fallback={
              <p class={styles.muted}>
                {text('noEngines')}{' '}
                <Link class="text-link" href="/settings/plugins">
                  {text('connectEngine')}
                </Link>
              </p>
            }
          >
            <div class={styles.tableBox}>
              <table class={`${styles.engines} ${styles.stacks}`} aria-labelledby="visibility-engines">
                <thead>
                  <tr>
                    <th scope="col">{text('engine')}</th>
                    <th scope="col">{text('pricePerAnswer')}</th>
                    <th scope="col">{text('samplesPerDay')}</th>
                    <th scope="col">{text('markets')}</th>
                    <th scope="col">{text('lastDays')}</th>
                  </tr>
                </thead>
                <tbody>
                  <For each={engines()}>{(engine) => <EngineRow engine={engine} choice={choiceOf(engine)} onChange={(choice) => change(engine, choice)} />}</For>
                </tbody>
              </table>
            </div>
          </Show>
        </Show>
        <div class={styles.notes}>
          <p>{text('enginesNote')}</p>
          <p>{text('ceilingNote')}</p>
        </div>
      </section>
      <RouteStatus project={id()} titles={titles()} />
      <Imports project={id()} />
    </div>
  );
}

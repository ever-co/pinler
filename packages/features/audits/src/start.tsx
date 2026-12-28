// SPDX-License-Identifier: Apache-2.0
import type { SectionProps } from '@ever-pinler/contract-feature';
import { ErrorMessage, Link } from '@ever-pinler/kit-ui';
import { type CrawlInput, startCrawl } from '@ever-pinler/runtime-api-client/audits';
import { mutation, useCache } from '@ever-pinler/runtime-data';
import { useNavigate } from '@solidjs/router';
import type { JSX } from '@solidjs/web';
import { For } from 'solid-js';
import styles from './audits.module.css';
import { text } from './texts/texts.ts';

/** The limits of a crawl, as the server holds them. */
const limits = { mostPages: 10_000, deepest: 50, parallel: 8, shortestPause: 100, patterns: 20, longestPattern: 200 };

function linesOf(value: FormDataEntryValue | null) {
  return String(value ?? '')
    .split('\n')
    .map((line) => line.trim())
    .filter(Boolean);
}

function readPlan(form: HTMLFormElement): CrawlInput {
  const fields = new FormData(form);
  const number = (name: string) => Number(fields.get(name));
  const start = String(fields.get('start') ?? '').trim();
  return {
    start: start || undefined,
    mostPages: number('mostPages'),
    deepest: number('deepest'),
    parallel: number('parallel'),
    pauseMs: number('pauseMs'),
    include: linesOf(fields.get('include')),
    exclude: linesOf(fields.get('exclude')),
    readsSitemaps: fields.get('readsSitemaps') === 'on',
    withNamesBelow: fields.get('withNamesBelow') === 'on',
  };
}

/** A pattern list is valid with at most 20 lines of at most 200 characters, as the server takes it. */
function checkPatterns(event: Event & { currentTarget: HTMLTextAreaElement }) {
  const lines = linesOf(event.currentTarget.value);
  const tooMany = lines.length > limits.patterns;
  const tooLong = lines.some((line) => line.length > limits.longestPattern);
  event.currentTarget.setCustomValidity(tooMany || tooLong ? text('patternsHint') : '');
}

function Hint(props: { id: string; children: JSX.Element }) {
  return (
    <span id={props.id} class={styles.hint}>
      {props.children}
    </span>
  );
}

const numbers = [
  { name: 'mostPages', label: 'mostPages', hint: 'mostPagesHint', min: 1, max: limits.mostPages, value: 500 },
  { name: 'deepest', label: 'deepest', hint: 'deepestHint', min: 1, max: limits.deepest, value: 20 },
  { name: 'parallel', label: 'parallel', hint: 'parallelHint', min: 1, max: limits.parallel, value: 2 },
  { name: 'pauseMs', label: 'pauseMs', hint: 'pauseHint', min: limits.shortestPause, max: 60_000, value: 500 },
] as const;

/** What a crawl reads, with the limits the server keeps, and the start of it. */
export default function StartCrawl(props: SectionProps) {
  const navigate = useNavigate();
  const cache = useCache();
  const back = `${props.base}/audit-history`;
  const start = mutation({
    run: (plan: CrawlInput) => startCrawl({ path: { id: props.project.id }, body: plan }),
    onDone: async () => {
      await cache.invalidate(['audits']);
      navigate(back);
    },
  });
  return (
    <section class="panel form-panel">
      <h2>{text('plan')}</h2>
      <p class={styles.muted}>{text('planNote')}</p>
      <form
        class={styles.form}
        onSubmit={(event) => {
          event.preventDefault();
          start.start(readPlan(event.currentTarget));
        }}
      >
        <label>
          {text('start')}
          <input
            name="start"
            type="url"
            placeholder={text('startExample', { domain: props.project.domain })}
            autocapitalize="none"
            autocorrect="off"
            aria-describedby="start-hint"
          />
          <Hint id="start-hint">{text('startHint')}</Hint>
        </label>
        <div class="form-row">
          <For each={numbers}>
            {(field) => (
              <label>
                {text(field.label)}
                <input
                  name={field.name}
                  type="number"
                  inputmode="numeric"
                  required
                  min={field.min}
                  max={field.max}
                  value={field.value}
                  aria-describedby={`${field.name}-hint`}
                />
                <Hint id={`${field.name}-hint`}>{text(field.hint)}</Hint>
              </label>
            )}
          </For>
        </div>
        <div class="form-row">
          <label>
            {text('include')}
            <textarea name="include" rows={3} aria-describedby="patterns-hint" onInput={checkPatterns} />
          </label>
          <label>
            {text('exclude')}
            <textarea name="exclude" rows={3} aria-describedby="patterns-hint" onInput={checkPatterns} />
          </label>
        </div>
        <Hint id="patterns-hint">{text('patternsHint')}</Hint>
        <label class="check">
          <input name="readsSitemaps" type="checkbox" checked />
          {text('readsSitemaps')}
        </label>
        <label class="check">
          <input name="withNamesBelow" type="checkbox" />
          {text('withNamesBelow')}
        </label>
        <ErrorMessage error={start.error()} />
        <div class={styles.buttons}>
          <button type="submit" class="primary" disabled={start.working()}>
            {start.working() ? text('starting') : text('startCrawl')}
          </button>
          <Link class="button-link quiet" href={back}>
            {text('cancel')}
          </Link>
        </div>
      </form>
    </section>
  );
}

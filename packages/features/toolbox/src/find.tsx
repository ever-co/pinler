// SPDX-License-Identifier: Apache-2.0
import type { SectionProps } from '@ever-pinler/contract-feature';
import { ErrorMessage, Link, NativeSelect, Tabs } from '@ever-pinler/kit-ui';
import { findJobs, findTools, listRecipes, type ToolboxJob, type ToolboxRecipe, type ToolboxTool } from '@ever-pinler/runtime-api-client/api';
import { query } from '@ever-pinler/runtime-data';
import { useSearchParams } from '@solidjs/router';
import { For, Show } from 'solid-js';
import { addressOf } from './addresses.ts';
import { countOf, pricesOf } from './parts.tsx';
import { text } from './texts/texts.ts';
import styles from './toolbox.module.css';

type Search = { q?: string; area?: string; keyless?: string; most?: string };

const pageSize = 100;

function asked(search: Search) {
  const most = Number(search.most);
  return {
    q: search.q || undefined,
    area: search.area || undefined,
    keyless: search.keyless === 'yes' ? true : undefined,
    mostUsd: search.most && Number.isFinite(most) ? most : undefined,
    limit: pageSize,
  };
}

/** Whether every word of the search is in the title or the text of a recipe: recipes are few, so they are searched here. */
function fits(recipe: ToolboxRecipe, words: string | undefined) {
  const haystack = `${recipe.title} ${recipe.about}`.toLowerCase();
  const wanted = (words ?? '').toLowerCase().split(/\s+/).filter(Boolean);
  return wanted.every((word) => haystack.includes(word));
}

function Searching(props: { search: Search; areas: readonly string[]; onPick: (changes: Search) => void }) {
  const submit = (event: SubmitEvent & { currentTarget: HTMLFormElement }) => {
    event.preventDefault();
    const form = new FormData(event.currentTarget);
    const read = (name: string) => String(form.get(name) ?? '').trim() || undefined;
    props.onPick({ q: read('q'), most: read('most') });
  };
  const areas = () => [{ value: '', label: text('everyArea') }, ...props.areas.map((value) => ({ value, label: value }))];
  return (
    <form class={styles.filters} role="search" aria-label={text('searchTools')} onSubmit={submit}>
      <label class={styles.grow}>
        {text('words')}
        <input name="q" type="search" defaultValue={props.search.q ?? ''} placeholder={text('wordsHint')} />
      </label>
      <label>
        {text('area')}
        <NativeSelect value={props.search.area ?? ''} choices={areas()} onPick={(value) => props.onPick({ area: value })} />
      </label>
      <label>
        {text('mostUsd')}
        <input name="most" type="number" min="0" step="any" inputmode="decimal" defaultValue={props.search.most ?? ''} class={styles.narrow} />
      </label>
      <label class="check">
        <input type="checkbox" checked={props.search.keyless === 'yes'} onChange={(event) => props.onPick({ keyless: event.currentTarget.checked ? 'yes' : undefined })} />
        <span>{text('keylessOnly')}</span>
      </label>
      <button type="submit">{text('search')}</button>
    </form>
  );
}

function JobItem(props: { job: ToolboxJob; base: string }) {
  return (
    <li class={styles.item}>
      <div class={styles.itemHead}>
        <Link class="row-title" href={addressOf(props.base, 'jobs', props.job.id)}>
          {props.job.title}
        </Link>
        <span class={styles.meta}>{props.job.area}</span>
      </div>
      <p class={styles.muted}>{props.job.about}</p>
      <p class={styles.meta}>
        {text('toolsOfJob', { count: props.job.tools, keyless: countOf(props.job.keylessTools) })}
        <Show when={props.job.personal}> · {text('aboutPersons')}</Show>
      </p>
    </li>
  );
}

function ToolItem(props: { tool: ToolboxTool; base: string }) {
  return (
    <li class={styles.item}>
      <div class={styles.itemHead}>
        <Link class="row-title" href={addressOf(props.base, 'tools', props.tool.id)}>
          {props.tool.title}
        </Link>
        <span class={styles.meta}>{props.tool.service.title}</span>
      </div>
      <p class={styles.muted}>{props.tool.about}</p>
      <p class={styles.tag}>
        <span class={styles.figure}>{pricesOf(props.tool.prices)}</span>
        <span>{props.tool.needsKey ? text('needsKey') : text('noKey')}</span>
        <Show when={props.tool.personal}>
          <span>{text('aboutPersons')}</span>
        </Show>
      </p>
    </li>
  );
}

function RecipeItem(props: { recipe: ToolboxRecipe; base: string }) {
  const steps = () => (Array.isArray(props.recipe.steps) ? props.recipe.steps.length : 0);
  return (
    <li class={styles.item}>
      <div class={styles.itemHead}>
        <Link class="row-title" href={addressOf(props.base, 'recipes', props.recipe.id)}>
          {props.recipe.title}
        </Link>
        <span class={styles.meta}>{text('stepsCount', { count: steps() })}</span>
      </div>
      <p class={styles.muted}>{props.recipe.about}</p>
    </li>
  );
}

/** A list of one kind, or what to do when it is empty. */
function Listed<Item>(props: { items: readonly Item[] | undefined; empty: string; children: (item: Item) => ReturnType<typeof JobItem> }) {
  return (
    <Show when={props.items}>
      {(items) => (
        <Show when={items().length > 0} fallback={<p class={styles.muted}>{props.empty}</p>}>
          <ul class={styles.list}>
            <For each={items()}>{(item) => props.children(item)}</For>
          </ul>
        </Show>
      )}
    </Show>
  );
}

/** Find a job, a tool or a recipe by words, area, price and whether it needs a key of the workspace. */
export default function Find(props: SectionProps) {
  const [search, setSearch] = useSearchParams<Search>();
  const jobs = query(() => ({
    key: ['toolbox', 'jobs', asked(search)],
    read: (signal) => findJobs({ query: asked(search), signal }),
    keepPrevious: true,
  }));
  const tools = query(() => ({
    key: ['toolbox', 'tools', asked(search)],
    read: (signal) => findTools({ query: asked(search), signal }),
    keepPrevious: true,
  }));
  const recipes = query(() => ({ key: ['toolbox', 'recipes'], read: (signal) => listRecipes({ signal }) }));
  const everyJob = query(() => ({ key: ['toolbox', 'jobs', 'all'], read: (signal) => findJobs({ query: { limit: pageSize }, signal }) }));
  const areas = () => [...new Set((everyJob.data() ?? []).map((job) => job.area))].sort();
  const foundRecipes = () => recipes.data()?.filter((recipe) => fits(recipe, search.q));
  const counted = (key: 'jobs' | 'tools' | 'recipes', items: readonly unknown[] | undefined) =>
    items ? text(`${key}Found`, { count: countOf(items.length) }) : text(key);
  function choose(changes: Search) {
    setSearch(Object.fromEntries(Object.entries(changes).map(([name, value]) => [name, value || undefined])));
  }
  return (
    <div class={styles.page}>
      <p class={styles.lead}>{text('findLead')}</p>
      <Searching search={search} areas={areas()} onPick={choose} />
      <ErrorMessage error={jobs.error() ?? tools.error() ?? recipes.error()} />
      <Tabs
        label={text('found')}
        tabs={[
          {
            id: 'jobs',
            label: counted('jobs', jobs.data()),
            content: () => (
              <Listed items={jobs.data()} empty={text('noJobs')}>
                {(job) => <JobItem job={job} base={props.base} />}
              </Listed>
            ),
          },
          {
            id: 'tools',
            label: counted('tools', tools.data()),
            content: () => (
              <Listed items={tools.data()} empty={text('noTools')}>
                {(tool) => <ToolItem tool={tool} base={props.base} />}
              </Listed>
            ),
          },
          {
            id: 'recipes',
            label: counted('recipes', foundRecipes()),
            content: () => (
              <Listed items={foundRecipes()} empty={text('noRecipes')}>
                {(recipe) => <RecipeItem recipe={recipe} base={props.base} />}
              </Listed>
            ),
          },
        ]}
      />
    </div>
  );
}

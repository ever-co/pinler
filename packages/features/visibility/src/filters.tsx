// SPDX-License-Identifier: Apache-2.0
import { NativeSelect } from '@ever-pinler/kit-ui';
import { listVisibilityEngines, listPersonas, listVisibilityPrompts } from '@ever-pinler/runtime-api-client/api';
import { query } from '@ever-pinler/runtime-data';
import { useSearchParams } from '@solidjs/router';
import { Show } from 'solid-js';
import { text } from './texts/texts.ts';
import styles from './visibility.module.css';

const countryNames = new Intl.DisplayNames('en', { type: 'region' });

/** The periods a person can pick, in days up to today. A year is 52 weeks, so its chart has whole weeks. */
const periods = ['7', '30', '90', '364'] as const;
export type PeriodDays = (typeof periods)[number];
const usual: PeriodDays = '30';
const intents = ['learn', 'compare', 'choose', 'use'] as const;

type Kept = { days?: string; from?: string; to?: string; engine?: string; market?: string; tag?: string; intent?: string; branded?: string; prompt?: string; persona?: string };

/** The filters beside the period, as an address names them. */
const narrowing = ['engine', 'market', 'tag', 'intent', 'branded', 'prompt', 'persona'] as const;

const all = 'all';
const own = 'own';
const isDay = (value: string) => /^\d{4}-\d{2}-\d{2}$/.test(value) && !Number.isNaN(Date.parse(value));

/** The day so many days before tomorrow, in UTC: 1 is today. */
const startOf = (days: number) => new Date(Date.now() - (days - 1) * 86_400_000).toISOString().slice(0, 10);

/** The first and the last day of a period lie at most this many days apart. */
const farthest = 730;
const dayFrom = (day: string, days: number) => new Date(Date.parse(day) + days * 86_400_000).toISOString().slice(0, 10);

/**
 * The first or the last day of the period. While a year is typed, the field holds a day of the first centuries after each
 * digit, so only a day inside the limits counts. Leaving the field with another one brings back the day that is shown.
 */
function DayField(props: { label: string; value: string; min: string; max: string; onPick: (day: string) => void }) {
  const counts = (field: HTMLInputElement) => isDay(field.value) && field.validity.valid;
  return (
    <label>
      {props.label}
      <input
        type="date"
        value={props.value}
        min={props.min}
        max={props.max}
        onChange={(event) => counts(event.currentTarget) && props.onPick(event.currentTarget.value)}
        onBlur={(event) => {
          if (!counts(event.currentTarget)) event.currentTarget.value = props.value;
        }}
      />
    </label>
  );
}

/**
 * Which answers the figures of a page are made of, kept in its address: a copied address opens the same view, and every
 * page of the section that shows figures reads the same filters.
 */
export function createFilters(project: () => string) {
  const [search, setSearch] = useSearchParams<Kept>();
  const engines = query(() => ({ key: ['visibility', 'engines', project()], read: (signal) => listVisibilityEngines({ path: { id: project() }, signal }) }));
  const prompts = query(() => ({ key: ['visibility', 'prompts', project()], read: (signal) => listVisibilityPrompts({ path: { id: project() }, signal }) }));
  const personas = query(() => ({ key: ['visibility', 'personas', project()], read: (signal) => listPersonas({ path: { id: project() }, signal }) }));
  const days = (): PeriodDays => periods.find((one) => one === search.days) ?? usual;
  /** The two days of the address, when both read and stand in order. */
  const dates = () => (search.from && search.to && isDay(search.from) && isDay(search.to) && search.from <= search.to ? { from: search.from, to: search.to } : undefined);
  /** How many days the figures cover. */
  const covered = () => {
    const range = dates();
    return range ? Math.round((Date.parse(range.to) - Date.parse(range.from)) / 86_400_000) + 1 : Number(days());
  };
  const zoom = (from: string, to: string) => setSearch({ days: undefined, from, to }, { scroll: false });
  /** Shows some of the days of the period. The first and the last week of a chart may reach beyond it, and today. */
  const zoomInto = (first: string, last: string) => {
    const shown = dates() ?? { from: startOf(Number(days())), to: startOf(1) };
    zoom(first < shown.from ? shown.from : first, last > shown.to ? shown.to : last);
  };
  /** The last day a period from this one can have: today, or the farthest one. */
  const latest = (from: string) => {
    const [far, today] = [dayFrom(from, farthest), startOf(1)];
    return far < today ? far : today;
  };
  const titles = () => new Map((engines.data()?.engines ?? []).map((engine) => [engine.route, engine.title]));
  const asked = () => ({
    ...(dates() ?? { days: Number(days()) }),
    engines: search.engine || undefined,
    countries: search.market || undefined,
    tags: search.tag || undefined,
    intents: search.intent || undefined,
    prompts: search.prompt || undefined,
    personas: search.persona || undefined,
    branded: search.branded === 'yes' ? true : search.branded === 'no' ? false : undefined,
  });
  /** A list of choices that always holds the one in the address, also when nothing by that name is left. */
  function choices(whole: string, values: readonly { value: string; label: string }[], picked?: string) {
    const known = picked && !values.some((one) => one.value === picked) ? [...values, { value: picked, label: picked }] : values;
    return [{ value: all, label: whole }, ...known];
  }
  const saved = () => (engines.data()?.engines ?? []).filter((engine) => engine.saved).map((engine) => ({ value: engine.route, label: engine.title }));
  const markets = () => [...new Set((prompts.data()?.prompts ?? []).map((prompt) => prompt.country))].sort().map((country) => ({ value: country, label: countryNames.of(country) ?? country }));
  const tags = () => [...new Set((prompts.data()?.prompts ?? []).flatMap((prompt) => prompt.tags))].sort().map((tag) => ({ value: tag, label: tag }));
  /** The questions themselves; the other wordings and languages of one count with it. */
  const questions = () => (prompts.data()?.prompts ?? []).filter((prompt) => !prompt.parentId).map((prompt) => ({ value: prompt.id, label: prompt.text }));
  const buyers = () => (personas.data()?.personas ?? []).map((persona) => ({ value: persona.id, label: persona.name }));
  const narrowed = () => narrowing.some((name) => Boolean(search[name]));
  const pick = (name: keyof Kept) => (value: string) => setSearch({ [name]: value === all ? undefined : value }, { scroll: false });

  function Bar() {
    return (
      <form role="search" class={styles.filters} aria-label={text('filterFigures')} onSubmit={(event) => event.preventDefault()}>
        <label>
          {text('period')}
          <NativeSelect
            value={dates() ? own : days()}
            choices={[...periods.map((value) => ({ value, label: text(`period.${value}`) })), { value: own, label: text('period.own') }]}
            onPick={(value) => (value === own ? zoom(startOf(covered()), startOf(1)) : setSearch({ days: value === usual ? undefined : value, from: undefined, to: undefined }, { scroll: false }))}
          />
        </label>
        <Show when={dates()}>
          {(range) => (
            <>
              <DayField label={text('firstDay')} value={range().from} min={dayFrom(range().to, -farthest)} max={range().to} onPick={(day) => zoom(day, range().to)} />
              <DayField label={text('lastDay')} value={range().to} min={range().from} max={latest(range().from)} onPick={(day) => zoom(range().from, day)} />
            </>
          )}
        </Show>
        <label>
          {text('engine')}
          <NativeSelect value={search.engine || all} choices={choices(text('everyEngine'), saved(), search.engine)} onPick={pick('engine')} />
        </label>
        <label>
          {text('market')}
          <NativeSelect value={search.market || all} choices={choices(text('everyMarket'), markets(), search.market)} onPick={pick('market')} />
        </label>
        <label>
          {text('tag')}
          <NativeSelect value={search.tag || all} choices={choices(text('everyTag'), tags(), search.tag)} onPick={pick('tag')} />
        </label>
        <label>
          {text('intent')}
          <NativeSelect value={search.intent || all} choices={choices(text('everyIntent'), intents.map((value) => ({ value, label: text(`intent.${value}`) })), search.intent)} onPick={pick('intent')} />
        </label>
        <label>
          {text('brand')}
          <NativeSelect
            value={search.branded || all}
            choices={[
              { value: all, label: text('everyPrompt') },
              { value: 'yes', label: text('branded.yes') },
              { value: 'no', label: text('branded.no') },
            ]}
            onPick={pick('branded')}
          />
        </label>
        <label class={styles.promptFilter}>
          {text('prompt')}
          <NativeSelect value={search.prompt || all} choices={choices(text('allPrompts'), questions(), search.prompt)} onPick={pick('prompt')} />
        </label>
        <Show when={buyers().length > 0 || search.persona}>
          <label>
            {text('persona')}
            <NativeSelect value={search.persona || all} choices={choices(text('everyPersona'), buyers(), search.persona)} onPick={pick('persona')} />
          </label>
        </Show>
        <Show when={narrowed()}>
          <button type="button" class="quiet" onClick={() => setSearch({ engine: undefined, market: undefined, tag: undefined, intent: undefined, branded: undefined, prompt: undefined, persona: undefined }, { scroll: false })}>
            {text('clearFilters')}
          </button>
        </Show>
      </form>
    );
  }
  /** The period and every filter as an address writes them, so a link opens the figures it is shown beside. */
  const address = () => {
    const kept: Record<string, string> = { ...(dates() ?? { days: days() }) };
    for (const name of narrowing) {
      const value = search[name];
      if (value) kept[name] = value;
    }
    return kept;
  };
  return { asked, covered, zoomInto, address, titles, narrowed, Bar };
}

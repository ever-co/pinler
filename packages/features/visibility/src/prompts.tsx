// SPDX-License-Identifier: Apache-2.0
import type { SectionProps } from '@ever-pinler/contract-feature';
import { type BulkAction, type Column, DataTable } from '@ever-pinler/kit-table';
import { ErrorMessage, NativeSelect } from '@ever-pinler/kit-ui';
import {
  listMarkets,
  listPersonas,
  listVisibilityPrompts,
  type PersonaView,
  type PromptsView,
  type PromptView,
  updateVisibilityPrompt,
} from '@ever-pinler/runtime-api-client/api';
import { mutation, query, useCache } from '@ever-pinler/runtime-data';
import { useSearchParams } from '@solidjs/router';
import { createMemo, createSignal, Show } from 'solid-js';
import { type Choices, intents, languageName, marketName, PromptForm, stages } from './forms.tsx';
import { PasteForm } from './paste.tsx';
import { Notices } from './notices.tsx';
import { RunDialog } from './run.tsx';
import { SuggestForm } from './suggest.tsx';
import { text } from './texts/texts.ts';
import { VariantsForm, variantsByPrompt } from './variants.tsx';
import styles from './visibility.module.css';

const numbers = new Intl.NumberFormat('en');
const states = ['asked', 'waiting', 'off'] as const;
type State = (typeof states)[number];

type Filters = { search?: string; tag?: string; state?: string; brand?: string; intent?: string; stage?: string };

const brands = ['yes', 'no'] as const;

const brandOf = (prompt: PromptView) => (prompt.branded ? 'yes' : 'no');

/** Asked, waiting for room under the plan's number, or turned off by a person. */
function stateOf(prompt: PromptView): State {
  if (!prompt.enabled) return 'off';
  if (prompt.asked) return 'asked';
  return 'waiting';
}

/** Whether a prompt is listed: a search finds it by its own words or by those of a variant. */
function matches(prompt: PromptView, variants: readonly PromptView[], filters: Filters) {
  const search = filters.search?.toLowerCase();
  const words = [prompt, ...variants].map((one) => one.text.toLowerCase());
  if (search && !words.some((one) => one.includes(search))) return false;
  if (filters.tag && !prompt.tags.includes(filters.tag)) return false;
  if (filters.brand && brandOf(prompt) !== filters.brand) return false;
  if (filters.intent && prompt.intent !== filters.intent) return false;
  if (filters.stage && prompt.stage !== filters.stage) return false;
  return !filters.state || stateOf(prompt) === filters.state;
}

const sources = ['person', 'setup', 'suggested', 'translated', 'imported'] as const;

function intentName(intent: string | null | undefined) {
  const known = intents.find((one) => one === intent);
  if (known) return text(`intent.${known}`);
  return text('notLabelled');
}

function stageName(stage: string | null | undefined) {
  const known = stages.find((one) => one === stage);
  if (known) return text(`stage.${known}`);
  return text('notLabelled');
}

/** A label of a prompt: its name with a quiet note where a person set it, or a quiet line while the model has not labelled it. */
function Label(props: { name: string; setBy: string | null | undefined }) {
  return (
    <Show when={props.setBy} fallback={<span class={styles.byHand}>{props.name}</span>}>
      <span>
        {props.name}
        <Show when={props.setBy === 'person'}>
          <span class={styles.byHand}> · {text('byHand')}</span>
        </Show>
      </span>
    </Show>
  );
}

function sourceName(source: string) {
  const known = sources.find((one) => one === source);
  if (known) return text(`source.${known}`);
  return source;
}

function everyTag(prompts: readonly PromptView[]) {
  return [...new Set(prompts.flatMap((prompt) => prompt.tags))].sort((left, right) => left.localeCompare(right));
}

/** How many prompts the plan asks, and of how many. A thin bar shows the share of the plan's number in use. */
function Asked(props: { list: PromptsView }) {
  const waiting = () => props.list.prompts.filter((prompt) => stateOf(prompt) === 'waiting').length;
  const cap = () => numbers.format(props.list.cap);
  return (
    <div class={styles.asked}>
      <p class={styles.figure}>
        {text('askedOfAll', { count: props.list.prompts.length, asked: numbers.format(props.list.asked), number: numbers.format(props.list.prompts.length) })}
      </p>
      <meter class={styles.meter} min={0} max={props.list.cap} value={props.list.asked} aria-label={text('capMeter')} />
      <p class={styles.muted}>
        {text('capLine', { cap: cap() })} {text('split', { branded: numbers.format(props.list.split.branded), unbranded: numbers.format(props.list.split.unbranded) })}
      </p>
      <Show when={waiting() > 0}>
        <p class="notice">{text('waiting', { count: waiting(), number: numbers.format(waiting()), cap: cap() })}</p>
      </Show>
    </div>
  );
}

function variantClass(count: number) {
  if (count === 0) return `${styles.variantsButton} ${styles.none}`;
  return styles.variantsButton;
}

interface Opens {
  onEdit: (prompt: PromptView) => void;
  onVariants: (prompt: PromptView) => void;
  onRun: (prompt: PromptView) => void;
}

function columnsOf(personas: () => readonly PersonaView[], variants: () => Map<string, PromptView[]>, opens: Opens): Column<PromptView>[] {
  const personaName = (prompt: PromptView) => personas().find((persona) => persona.id === prompt.personaId)?.name ?? '';
  const variantCount = (prompt: PromptView) => variants().get(prompt.id)?.length ?? 0;
  const variantLine = (prompt: PromptView) => {
    const count = variantCount(prompt);
    if (count === 0) return text('addVariantShort');
    return text('variantCount', { count, number: numbers.format(count) });
  };
  /** Read after the visible words, so the button names its prompt. */
  const variantRest = (prompt: PromptView) => {
    if (variantCount(prompt) === 0) return text('addVariantTo', { prompt: prompt.text });
    return text('ofPrompt', { prompt: prompt.text });
  };
  return [
    {
      id: 'text',
      label: text('prompt'),
      value: (prompt) => prompt.text,
      always: true,
      cell: (prompt) => (
        <button
          type="button"
          class={`row-title ${styles.promptText}`}
          title={prompt.text}
          aria-label={text('edit', { prompt: prompt.text })}
          onClick={() => opens.onEdit(prompt)}
        >
          {prompt.text}
        </button>
      ),
    },
    {
      id: 'variants',
      label: text('variants'),
      value: variantCount,
      kind: 'number',
      cell: (prompt) => (
        <button type="button" class={variantClass(variantCount(prompt))} onClick={() => opens.onVariants(prompt)}>
          {variantLine(prompt)}
          <span class={styles.offscreen}> {variantRest(prompt)}</span>
        </button>
      ),
    },
    { id: 'tags', label: text('tags'), value: (prompt) => prompt.tags.join(', '), cell: (prompt) => <span class={styles.tags}>{prompt.tags.join(', ')}</span> },
    { id: 'persona', label: text('persona'), value: personaName, kind: 'choice' },
    {
      id: 'brand',
      label: text('brand'),
      value: (prompt) => text(`branded.${brandOf(prompt)}`),
      kind: 'choice',
      cell: (prompt) => (
        <span>
          {text(`branded.${brandOf(prompt)}`)}
          <Show when={prompt.brandedSetBy === 'person'}>
            <span class={styles.byHand}> · {text('byHand')}</span>
          </Show>
        </span>
      ),
    },
    {
      id: 'intent',
      label: text('intent'),
      value: (prompt) => intentName(prompt.intent),
      kind: 'choice',
      cell: (prompt) => <Label name={intentName(prompt.intent)} setBy={prompt.intentSetBy} />,
    },
    {
      id: 'stage',
      label: text('stage'),
      value: (prompt) => stageName(prompt.stage),
      kind: 'choice',
      hidden: true,
      cell: (prompt) => <Label name={stageName(prompt.stage)} setBy={prompt.stageSetBy} />,
    },
    {
      id: 'language',
      label: text('language'),
      value: (prompt) => languageName(prompt.language),
      kind: 'choice',
      hidden: true,
      cell: (prompt) => <Label name={languageName(prompt.language)} setBy={prompt.languageSetBy} />,
    },
    { id: 'market', label: text('market'), value: marketName, kind: 'choice' },
    { id: 'state', label: text('state'), value: (prompt) => text(`state.${stateOf(prompt)}`), kind: 'choice' },
    {
      id: 'run',
      label: text('runNow'),
      value: () => '',
      sortable: false,
      filterable: false,
      cell: (prompt) => (
        <Show when={prompt.enabled}>
          <button type="button" class={styles.variantsButton} aria-label={text('runPrompt', { prompt: prompt.text })} onClick={() => opens.onRun(prompt)}>
            {text('runNow')}
          </button>
        </Show>
      ),
    },
    { id: 'source', label: text('source'), value: (prompt) => sourceName(prompt.source), kind: 'choice', hidden: true },
    { id: 'added', label: text('added'), value: (prompt) => prompt.createdAt.slice(0, 10), hidden: true },
  ];
}

type Open =
  | { kind: 'add' }
  | { kind: 'edit'; prompt: PromptView }
  | { kind: 'paste' }
  | { kind: 'suggest' }
  | { kind: 'variants'; prompt: PromptView }
  | { kind: 'run'; prompt: PromptView };

/** The prompts of a project: which the plan asks, each changed or turned off, and many pasted at once with a report. */
export default function Prompts(props: SectionProps) {
  const id = () => props.project.id;
  const cache = useCache();
  const [search, setSearch] = useSearchParams<Filters>();
  const [open, setOpen] = createSignal<Open>();
  const list = query(() => ({ key: ['visibility', 'prompts', id()], read: (signal) => listVisibilityPrompts({ path: { id: id() }, signal }) }));
  const personas = query(() => ({ key: ['visibility', 'personas', id()], read: (signal) => listPersonas({ path: { id: id() }, signal }) }));
  const markets = query(() => ({ key: ['visibility', 'markets', id()], read: (signal) => listMarkets({ path: { id: id() }, signal }) }));
  const choices = (): Choices => ({ markets: markets.data()?.markets ?? [], personas: personas.data()?.personas ?? [] });
  const readAgain = () => cache.invalidate(['visibility', 'prompts', id()]);
  const turn = mutation({
    run: async (change: { prompts: readonly PromptView[]; on: boolean }) => {
      for (const prompt of change.prompts) await updateVisibilityPrompt({ path: { id: id(), promptId: prompt.id }, body: { enabled: change.on } });
    },
    onSettled: readAgain,
  });
  const all = () => list.data()?.prompts ?? [];
  const variants = createMemo(() => variantsByPrompt(all()));
  const tops = createMemo(() => all().filter((prompt) => !prompt.parentId));
  const rows = createMemo(() => tops().filter((prompt) => matches(prompt, variants().get(prompt.id) ?? [], search)));
  const tags = createMemo(() => everyTag(all()));
  const languages = () => [...new Set(choices().markets.map((market) => market.language))];
  const columns = columnsOf(
    () => choices().personas,
    variants,
    {
      onEdit: (prompt) => setOpen({ kind: 'edit', prompt }),
      onVariants: (prompt) => setOpen({ kind: 'variants', prompt }),
      onRun: (prompt) => setOpen({ kind: 'run', prompt }),
    },
  );
  const opened = () => {
    const now = open();
    if (now?.kind !== 'variants') return undefined;
    return all().find((prompt) => prompt.id === now.prompt.id) ?? now.prompt;
  };
  /** The prompts a changed prompt may join: none for a prompt that has variants of its own. */
  const groupsFor = (prompt: PromptView | undefined) => {
    if (!prompt || variants().has(prompt.id)) return undefined;
    return tops();
  };
  const bulk: BulkAction<PromptView>[] = [
    { id: 'on', label: text('turnOn'), run: (prompts) => turn.start({ prompts, on: true }) },
    { id: 'off', label: text('turnOff'), run: (prompts) => turn.start({ prompts, on: false }) },
  ];
  const close = () => setOpen(undefined);
  return (
    <div class={styles.page}>
      <Notices project={id()} base={props.base} open="prompts" />
      <div class={styles.top}>
        <Show when={list.data()}>{(found) => <Asked list={found()} />}</Show>
        <div class={styles.buttons}>
          <button type="button" class="primary" onClick={() => setOpen({ kind: 'add' })} disabled={!markets.data()}>
            {text('addPrompt')}
          </button>
          <button type="button" class="quiet" onClick={() => setOpen({ kind: 'paste' })} disabled={!markets.data()}>
            {text('pasteMany')}
          </button>
          <button type="button" class="quiet" onClick={() => setOpen({ kind: 'suggest' })} disabled={!markets.data()}>
            {text('suggest')}
          </button>
        </div>
      </div>
      <ErrorMessage error={list.error() ?? personas.error() ?? markets.error() ?? turn.error()} />
      <form class={styles.filters} role="search" aria-label={text('filters')} onSubmit={(event) => event.preventDefault()}>
        <label>
          {text('search')}
          <input name="search" type="search" value={search.search ?? ''} onInput={(event) => setSearch({ search: event.currentTarget.value || undefined })} />
        </label>
        <label>
          {text('tag')}
          <NativeSelect value={search.tag ?? ''} choices={[{ value: '', label: text('everyTag') }, ...tags().map((tag) => ({ value: tag, label: tag }))]} onPick={(tag) => setSearch({ tag: tag || undefined })} />
        </label>
        <label>
          {text('brand')}
          <NativeSelect
            value={search.brand ?? ''}
            choices={[{ value: '', label: text('everyPrompt') }, ...brands.map((brand) => ({ value: brand, label: text(`branded.${brand}`) }))]}
            onPick={(brand) => setSearch({ brand: brand || undefined })}
          />
        </label>
        <label>
          {text('intent')}
          <NativeSelect
            value={search.intent ?? ''}
            choices={[{ value: '', label: text('everyIntent') }, ...intents.map((intent) => ({ value: intent, label: text(`intent.${intent}`) }))]}
            onPick={(intent) => setSearch({ intent: intent || undefined })}
          />
        </label>
        <label>
          {text('stage')}
          <NativeSelect
            value={search.stage ?? ''}
            choices={[{ value: '', label: text('everyStage') }, ...stages.map((stage) => ({ value: stage, label: text(`stage.${stage}`) }))]}
            onPick={(stage) => setSearch({ stage: stage || undefined })}
          />
        </label>
        <label>
          {text('state')}
          <NativeSelect
            value={search.state ?? ''}
            choices={[{ value: '', label: text('everyState') }, ...states.map((state) => ({ value: state, label: text(`state.${state}`) }))]}
            onPick={(state) => setSearch({ state: state || undefined })}
          />
        </label>
      </form>
      <DataTable
        label={text('promptList')}
        fileName="prompts"
        rows={rows()}
        columns={columns}
        rowId={(prompt) => prompt.id}
        loading={list.loading()}
        empty={text('noPrompts')}
        selectable
        bulkActions={bulk}
      />
      <Show when={open()?.kind === 'add' || open()?.kind === 'edit'}>
        <PromptForm
          markets={choices().markets}
          personas={choices().personas}
          languages={languages()}
          groups={groupsFor(editedOf(open()))}
          projectId={id()}
          prompt={editedOf(open())}
          onSaved={readAgain}
          onClose={close}
        />
      </Show>
      <Show when={open()?.kind === 'suggest'}>
        <SuggestForm markets={choices().markets} personas={choices().personas} projectId={id()} onSaved={readAgain} onClose={close} />
      </Show>
      <Show when={opened()}>
        {(prompt) => (
          <VariantsForm
            projectId={id()}
            prompt={prompt()}
            variants={variants().get(prompt().id) ?? []}
            markets={choices().markets}
            onEdit={(variant) => setOpen({ kind: 'edit', prompt: variant })}
            onSaved={readAgain}
            onClose={close}
          />
        )}
      </Show>
      <Show when={runOf(open())}>{(prompt) => <RunDialog projectId={id()} prompt={prompt()} onClose={close} />}</Show>
      <Show when={open()?.kind === 'paste'}>
        <PasteForm markets={choices().markets} personas={choices().personas} projectId={id()} onSaved={(report) => cache.write(['visibility', 'prompts', id()], report.prompts)} onClose={close} />
      </Show>
    </div>
  );
}

function runOf(open: Open | undefined) {
  if (open?.kind === 'run') return open.prompt;
  return undefined;
}

function editedOf(open: Open | undefined) {
  if (open?.kind === 'edit') return open.prompt;
  return undefined;
}

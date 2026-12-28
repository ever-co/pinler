// SPDX-License-Identifier: Apache-2.0
import { Dialog, ErrorMessage, Field, NativeSelect } from '@ever-pinler/kit-ui';
import { addVisibilityPrompt, suggestVisibilityPrompts, type SuggestionsView } from '@ever-pinler/runtime-api-client/api';
import { mutation } from '@ever-pinler/runtime-data';
import { createSignal, For, Show } from 'solid-js';
import { type Choices, defaultCountry, marketName } from './forms.tsx';
import { text } from './texts/texts.ts';
import styles from './visibility.module.css';

const numbers = new Intl.NumberFormat('en');

export const sources = ['site', 'keywords', 'questions', 'competitors', 'personas'] as const;
type Source = (typeof sources)[number];

const withLines: readonly Source[] = ['keywords', 'questions'];

interface SuggestProps extends Choices {
  projectId: string;
  onSaved: () => unknown;
  onClose: () => void;
}

function sourceOf(value: string): Source {
  return sources.find((source) => source === value) ?? 'site';
}

/** Five prompts at a time from the writing model, from one source, read and chosen before any is added. */
export function SuggestForm(props: SuggestProps) {
  const [from, setFrom] = createSignal<Source>('site');
  const [country, setCountry] = createSignal(defaultCountry(props.markets));
  const [persona, setPersona] = createSignal('');
  const [answer, setAnswer] = createSignal<SuggestionsView>();
  const [chosen, setChosen] = createSignal<ReadonlySet<string>>(new Set());
  const [added, setAdded] = createSignal(0);
  const suggest = mutation({
    run: (form: HTMLFormElement) => {
      const lines = withLines.includes(from()) ? String(new FormData(form).get('lines') ?? '') : null;
      const personaId = from() === 'personas' && persona() ? persona() : null;
      return suggestVisibilityPrompts({ path: { id: props.projectId }, body: { from: from(), country: country(), personaId, lines } });
    },
    onDone: (found) => {
      setAnswer(found);
      setChosen(new Set(found.suggestions.map((one) => one.text)));
      setAdded(0);
    },
  });
  const add = mutation({
    run: async (texts: readonly string[]) => {
      for (const one of texts) {
        await addVisibilityPrompt({ path: { id: props.projectId }, body: { text: one, country: answer()?.country ?? country(), suggested: true } });
        setAdded((count) => count + 1);
        setAnswer((now) => now && { ...now, suggestions: now.suggestions.filter((suggestion) => suggestion.text !== one) });
      }
    },
    onSettled: () => props.onSaved(),
  });
  const toggle = (one: string, on: boolean) => {
    const next = new Set(chosen());
    if (on) next.add(one);
    if (!on) next.delete(one);
    setChosen(next);
  };
  const suggestLabel = () => {
    if (suggest.working()) return text('suggesting');
    return text(answer() ? 'suggestMore' : 'suggest');
  };
  const marketChoices = () => props.markets.map((market) => ({ value: market.country, label: marketName(market) }));
  const personaChoices = () => [{ value: '', label: text('everyPersona') }, ...props.personas.map((one) => ({ value: one.id, label: one.name }))];
  const picked = () => (answer()?.suggestions ?? []).map((one) => one.text).filter((one) => chosen().has(one));
  const listed = () => (answer()?.suggestions.length ?? 0) > 0;
  const done = () => (
    <button type="button" class="quiet" onClick={() => props.onClose()}>
      {text('done')}
    </button>
  );
  return (
    <Dialog title={text('suggestTitle')} description={text('suggestNote')} closeLabel={text('close')} open onOpenChange={(open) => !open && props.onClose()}>
      <form
        class={styles.form}
        onSubmit={(event) => {
          event.preventDefault();
          suggest.start(event.currentTarget);
        }}
      >
        <div class="form-row">
          <Field label={text('suggestFrom')}>
            {(control) => (
              <NativeSelect
                id={control.id}
                value={from()}
                choices={sources.map((source) => ({ value: source, label: text(`from.${source}`) }))}
                onPick={(value) => setFrom(sourceOf(value))}
              />
            )}
          </Field>
          <Field label={text('market')}>{(control) => <NativeSelect id={control.id} value={country()} choices={marketChoices()} onPick={setCountry} />}</Field>
        </div>
        <Show when={from() === 'personas'}>
          <Field label={text('persona')}>{(control) => <NativeSelect id={control.id} value={persona()} choices={personaChoices()} onPick={setPersona} />}</Field>
        </Show>
        <Show when={withLines.includes(from())}>
          <Field label={text(from() === 'questions' ? 'questionLines' : 'keywordLines')} help={text(from() === 'questions' ? 'questionLinesHelp' : 'keywordLinesHelp')}>
            {(control) => <textarea id={control.id} name="lines" rows={5} class={styles.lines} required aria-describedby={control.describedBy} />}
          </Field>
        </Show>
        <ErrorMessage error={suggest.error()} />
        <div class={styles.buttons}>
          <button type="submit" class={answer() ? 'quiet' : 'primary'} disabled={suggest.working()}>
            {suggestLabel()}
          </button>
          <Show when={!listed()}>{done()}</Show>
        </div>
      </form>
      <Show when={answer()}>
        {(found) => (
          <section class={styles.drafts} aria-label={text('suggestions')}>
            <Show when={added() > 0}>
              <p class={styles.muted} role="status">
                {text('addedCount', { number: numbers.format(added()) })}
              </p>
            </Show>
            <Show when={found().suggestions.length > 0}>
              <p class={styles.hint}>{text('suggestionsNote')}</p>
              <ul class={styles.variants}>
                <For each={found().suggestions}>
                  {(one) => (
                    <li>
                      <label class="check">
                        <input type="checkbox" checked={chosen().has(one.text)} onChange={(event) => toggle(one.text, event.currentTarget.checked)} />
                        {one.text}
                      </label>
                      <Show when={one.branded}>
                        <span class={styles.variantMeta}>{text('branded.yes')}</span>
                      </Show>
                    </li>
                  )}
                </For>
              </ul>
              <ErrorMessage error={add.error()} />
              <div class={styles.buttons}>
                <button type="button" class="primary" disabled={add.working() || picked().length === 0} onClick={() => add.start(picked())}>
                  {add.working() ? text('saving') : text('addChosen')}
                </button>
                {done()}
              </div>
            </Show>
          </section>
        )}
      </Show>
    </Dialog>
  );
}

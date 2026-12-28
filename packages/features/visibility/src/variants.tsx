// SPDX-License-Identifier: Apache-2.0
import { Dialog, ErrorMessage, Field } from '@ever-pinler/kit-ui';
import { addVisibilityVariant, type MarketView, type PromptView, translateVisibilityPrompt, type TranslationDraft } from '@ever-pinler/runtime-api-client/api';
import { mutation } from '@ever-pinler/runtime-data';
import { createSignal, For, Show } from 'solid-js';
import { languageName, longestPrompt } from './forms.tsx';
import { text } from './texts/texts.ts';
import styles from './visibility.module.css';

/** The variants of each prompt, by the id of the prompt they are grouped under. */
export function variantsByPrompt(prompts: readonly PromptView[]) {
  const groups = new Map<string, PromptView[]>();
  for (const prompt of prompts) {
    if (!prompt.parentId) continue;
    const group = groups.get(prompt.parentId) ?? [];
    group.push(prompt);
    groups.set(prompt.parentId, group);
  }
  return groups;
}

/** The languages of the project's markets other than the prompt's own, as the translation starts. */
function otherLanguages(prompt: PromptView, markets: readonly Pick<MarketView, 'language'>[]) {
  const languages = markets.map((market) => market.language).filter((language) => language !== prompt.language);
  return [...new Set(languages)].join(', ');
}

function languagesOf(written: string) {
  return [...new Set(written.split(',').map((language) => language.trim()).filter(Boolean))];
}

function stateName(prompt: PromptView) {
  if (!prompt.enabled) return text('state.off');
  return text(prompt.asked ? 'state.asked' : 'state.waiting');
}

interface VariantsProps {
  projectId: string;
  prompt: PromptView;
  variants: readonly PromptView[];
  markets: readonly Pick<MarketView, 'language'>[];
  onEdit: (variant: PromptView) => void;
  onSaved: () => unknown;
  onClose: () => void;
}

/** The variants of one prompt: other wordings and languages of the same question, added by hand or translated by the writing model and read before saving. */
export function VariantsForm(props: VariantsProps) {
  const [drafts, setDrafts] = createSignal<readonly TranslationDraft[]>([]);
  const path = () => ({ id: props.projectId, promptId: props.prompt.id });
  const add = mutation({
    run: (form: HTMLFormElement) => addVisibilityVariant({ path: path(), body: { text: String(new FormData(form).get('variant') ?? '') } }),
    onDone: async (_, form) => {
      form.reset();
      await props.onSaved();
    },
  });
  const translate = mutation({
    run: (form: HTMLFormElement) => translateVisibilityPrompt({ path: path(), body: { languages: languagesOf(String(new FormData(form).get('languages') ?? '')) } }),
    onDone: (answer) => setDrafts(answer.drafts),
  });
  const keep = mutation({
    run: (form: HTMLFormElement) => {
      const data = new FormData(form);
      const body = { text: String(data.get('text') ?? ''), language: String(data.get('language') ?? ''), translated: true };
      return addVisibilityVariant({ path: path(), body });
    },
    onDone: async (saved) => {
      setDrafts((all) => all.filter((draft) => draft.language !== saved.language));
      await props.onSaved();
    },
  });
  return (
    <Dialog title={text('variantsTitle')} closeLabel={text('close')} open onOpenChange={(open) => !open && props.onClose()}>
      <div class={styles.form}>
        <p class={styles.groupOf}>{props.prompt.text}</p>
        <p class={styles.hint}>{text('variantsNote')}</p>
        <Show when={props.variants.length > 0} fallback={<p class={styles.muted}>{text('noVariants')}</p>}>
          <ul class={styles.variants} aria-label={text('variantList')}>
            <For each={props.variants}>
              {(variant) => (
                <li>
                  <button type="button" class={`row-title ${styles.promptText}`} aria-label={text('edit', { prompt: variant.text })} onClick={() => props.onEdit(variant)}>
                    {variant.text}
                  </button>
                  <span class={styles.variantMeta}>
                    {languageName(variant.language)} · {variant.country} · {stateName(variant)}
                    <Show when={variant.source === 'translated'}> · {text('source.translated')}</Show>
                  </span>
                </li>
              )}
            </For>
          </ul>
        </Show>
        <form
          class={styles.form}
          onSubmit={(event) => {
            event.preventDefault();
            add.start(event.currentTarget);
          }}
        >
          <Field label={text('variantText')} help={text('variantHelp')}>
            {(control) => <textarea id={control.id} name="variant" rows={2} class={styles.question} required maxlength={longestPrompt} aria-describedby={control.describedBy} />}
          </Field>
          <ErrorMessage error={add.error()} />
          <div class={styles.buttons}>
            <button type="submit" class="quiet" disabled={add.working()}>
              {add.working() ? text('saving') : text('addVariant')}
            </button>
          </div>
        </form>
        <form
          class={styles.form}
          onSubmit={(event) => {
            event.preventDefault();
            translate.start(event.currentTarget);
          }}
        >
          <Field label={text('translateInto')} help={text('translateHelp')}>
            {(control) => <input id={control.id} name="languages" required autocomplete="off" aria-describedby={control.describedBy} defaultValue={otherLanguages(props.prompt, props.markets)} />}
          </Field>
          <ErrorMessage error={translate.error()} />
          <div class={styles.buttons}>
            <button type="submit" class="quiet" disabled={translate.working()}>
              {translate.working() ? text('translating') : text('translate')}
            </button>
          </div>
        </form>
        <Show when={drafts().length > 0}>
          <section class={styles.drafts} aria-label={text('drafts')}>
            <p class={styles.hint}>{text('draftsNote')}</p>
            <For each={drafts()}>
              {(draft) => (
                <form
                  class={styles.draft}
                  onSubmit={(event) => {
                    event.preventDefault();
                    keep.start(event.currentTarget);
                  }}
                >
                  <input type="hidden" name="language" value={draft.language} />
                  <Field label={languageName(draft.language)}>
                    {(control) => <textarea id={control.id} name="text" rows={2} class={styles.question} required maxlength={longestPrompt} defaultValue={draft.text} />}
                  </Field>
                  <div class={styles.buttons}>
                    <button type="submit" class="quiet" disabled={keep.working()}>
                      {text('keepDraft')}
                      <span class={styles.offscreen}> {text('keepDraftIn', { language: languageName(draft.language) })}</span>
                    </button>
                  </div>
                </form>
              )}
            </For>
            <ErrorMessage error={keep.error()} />
          </section>
        </Show>
        <div class={styles.buttons}>
          <button type="button" class="quiet" onClick={() => props.onClose()}>
            {text('done')}
          </button>
        </div>
      </div>
    </Dialog>
  );
}

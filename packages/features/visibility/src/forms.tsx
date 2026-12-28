// SPDX-License-Identifier: Apache-2.0
import { Dialog, ErrorMessage, Field, NativeSelect } from '@ever-pinler/kit-ui';
import {
  addVisibilityPrompt,
  type MarketView,
  type PersonaView,
  type PromptView,
  updateVisibilityPrompt,
} from '@ever-pinler/runtime-api-client/api';
import { mutation } from '@ever-pinler/runtime-data';
import { createSignal, Show } from 'solid-js';
import { text } from './texts/texts.ts';
import styles from './visibility.module.css';
import { VolumeSection } from './volume.tsx';

/** The longest prompt the server keeps. */
export const longestPrompt = 300;

/** What a prompt form chooses besides the text: where it is asked from, as whom, and its tags. */
export interface Choices {
  markets: readonly Pick<MarketView, 'country' | 'language' | 'isDefault'>[];
  personas: readonly PersonaView[];
}

/** The tags written in one field, separated by commas. */
export function tagsOf(written: string): string[] {
  const tags = written.split(',').map((tag) => tag.trim());
  return [...new Set(tags.filter(Boolean))];
}

const languageNames = new Intl.DisplayNames(['en'], { type: 'language' });

/** The name of a language with its code, such as `German (de)`; the code alone where no name is known. */
export function languageName(code: string) {
  const name = languageNames.of(code);
  if (!name || name === code) return code;
  return `${name} (${code})`;
}

export function marketName(market: Pick<MarketView, 'country' | 'language'>) {
  return `${market.country} · ${market.language}`;
}

export function defaultCountry(markets: Choices['markets']) {
  return markets.find((market) => market.isDefault)?.country ?? markets[0]?.country ?? '';
}

function marketChoices(markets: readonly Pick<MarketView, 'country' | 'language' | 'isDefault'>[]) {
  return markets.map((market) => {
    const name = marketName(market);
    const label = market.isDefault ? text('defaultMarket', { market: name }) : name;
    return { value: market.country, label };
  });
}

function personaChoices(personas: readonly PersonaView[]) {
  return [{ value: '', label: text('noPersona') }, ...personas.map((persona) => ({ value: persona.id, label: persona.name }))];
}

/** The market, persona and tags of a form; the paste form shares them with the form of one prompt. */
interface SharedProps extends Choices {
  country: string;
  persona: string;
  tags: string;
  /** A prompt keeps the market it was added in. */
  marketLocked?: boolean;
  onCountry: (value: string) => void;
  onPersona: (value: string) => void;
}

export function SharedFields(props: SharedProps) {
  return (
    <>
      <div class="form-row">
        <Show
          when={props.marketLocked}
          fallback={
            <Field label={text('market')} help={text('marketHelp')}>
              {(control) => (
                <NativeSelect id={control.id} describedBy={control.describedBy} value={props.country} choices={marketChoices(props.markets)} onPick={props.onCountry} />
              )}
            </Field>
          }
        >
          <Field label={text('market')} help={text('marketKept')}>
            {(control) => (
              <output id={control.id} class={styles.fixed} aria-describedby={control.describedBy}>
                {marketChoices(props.markets)[0]?.label}
              </output>
            )}
          </Field>
        </Show>
        <Field label={text('persona')} help={text('personaHelp')}>
          {(control) => <NativeSelect id={control.id} describedBy={control.describedBy} value={props.persona} choices={personaChoices(props.personas)} onPick={props.onPersona} />}
        </Field>
      </div>
      <Field label={text('tags')} help={text('tagsHelp')}>
        {(control) => <input id={control.id} name="tags" aria-describedby={control.describedBy} defaultValue={props.tags} autocomplete="off" />}
      </Field>
    </>
  );
}

const brandedChoiceNames = ['auto', 'yes', 'no'] as const;
type BrandedChoice = (typeof brandedChoiceNames)[number];

const brandedChoices = () => brandedChoiceNames.map((value) => ({ value, label: text(`namesBrand.${value}`) }));

function brandedChoiceOf(prompt: PromptView | undefined): BrandedChoice {
  if (prompt?.brandedSetBy !== 'person') return 'auto';
  return prompt.branded ? 'yes' : 'no';
}

/** Null has the server work it out from the brand's names again. */
function brandedOf(choice: BrandedChoice) {
  if (choice === 'auto') return null;
  return choice === 'yes';
}

export const intents = ['learn', 'compare', 'choose', 'use'] as const;
export const stages = ['awareness', 'consideration', 'decision', 'retention'] as const;

const intentChoices = () => [{ value: 'auto', label: text('byModel') }, ...intents.map((value) => ({ value, label: text(`intent.${value}`) }))];
const stageChoices = () => [{ value: 'auto', label: text('byModel') }, ...stages.map((value) => ({ value, label: text(`stage.${value}`) }))];

/** What the form shows for a label: the model's, or the one a person set. */
function labelChoiceOf(value: string | null | undefined, setBy: string | null | undefined) {
  if (setBy !== 'person' || !value) return 'auto';
  return value;
}

/**
 * What a save sends for a label: a value set by hand, null to have the model label it again after a person set it, and
 * nothing while it stays with the model, so a save for another reason sends nothing to the model.
 */
function labelOf(choice: string, setBy: string | null | undefined) {
  if (choice !== 'auto') return choice;
  if (setBy === 'person') return null;
  return undefined;
}

interface PromptFormProps extends Choices {
  projectId: string;
  /** The prompt to change; without one, a prompt is added. */
  prompt?: PromptView;
  /** The languages of the project's markets, offered beside the one found from the words. */
  languages?: readonly string[];
  /** The prompts a changed prompt may be grouped under; left out for a prompt that has variants of its own. */
  groups?: readonly PromptView[];
  onSaved: () => unknown;
  onClose: () => void;
}

function languageChoices(languages: readonly string[], prompt: PromptView | undefined) {
  const own = prompt ? [prompt.language] : [];
  const known = [...new Set([...languages, ...own])];
  const found = prompt?.languageSetBy === 'worked_out' ? text('languageFoundAs', { language: languageName(prompt.language) }) : text('languageFound');
  return [{ value: 'auto', label: found }, ...known.map((value) => ({ value, label: languageName(value) }))];
}

function groupChoices(groups: readonly PromptView[], prompt: PromptView) {
  const others = groups.filter((group) => group.id !== prompt.id);
  return [{ value: '', label: text('ownPrompt') }, ...others.map((group) => ({ value: group.id, label: group.text }))];
}

/** The group a save sends: nothing while it stays, else the prompt it goes under, or null to make it a prompt of its own. */
function parentOf(choice: string, prompt: PromptView | undefined) {
  if (choice === (prompt?.parentId ?? '')) return undefined;
  return choice || null;
}

function readText(form: HTMLFormElement, name: string) {
  return String(new FormData(form).get(name) ?? '');
}

/** One prompt, added or changed: its question, market, persona and tags. A changed prompt keeps its market. */
export function PromptForm(props: PromptFormProps) {
  const [country, setCountry] = createSignal(props.prompt?.country ?? defaultCountry(props.markets));
  const [persona, setPersona] = createSignal(props.prompt?.personaId ?? '');
  const [branded, setBranded] = createSignal(brandedChoiceOf(props.prompt));
  const [intent, setIntent] = createSignal(labelChoiceOf(props.prompt?.intent, props.prompt?.intentSetBy));
  const [stage, setStage] = createSignal(labelChoiceOf(props.prompt?.stage, props.prompt?.stageSetBy));
  const [language, setLanguage] = createSignal(labelChoiceOf(props.prompt?.language, props.prompt?.languageSetBy));
  const [group, setGroup] = createSignal(props.prompt?.parentId ?? '');
  const save = mutation({
    run: (form: HTMLFormElement) => {
      const question = readText(form, 'text');
      const tags = tagsOf(readText(form, 'tags'));
      const personaId = persona() || null;
      const id = props.projectId;
      const enabled = new FormData(form).get('enabled') === 'on';
      const labels = { intent: labelOf(intent(), props.prompt?.intentSetBy), stage: labelOf(stage(), props.prompt?.stageSetBy) };
      const kept = { language: labelOf(language(), props.prompt?.languageSetBy), parentId: parentOf(group(), props.prompt) };
      const change = { text: question, personaId, tags, enabled, branded: brandedOf(branded()), ...labels, ...kept };
      if (props.prompt) return updateVisibilityPrompt({ path: { id, promptId: props.prompt.id }, body: change });
      return addVisibilityPrompt({ path: { id }, body: { text: question, country: country(), personaId, tags } });
    },
    onDone: async () => {
      await props.onSaved();
      props.onClose();
    },
  });
  return (
    <Dialog title={props.prompt ? text('editTitle') : text('addTitle')} closeLabel={text('close')} open onOpenChange={(open) => !open && props.onClose()}>
      <form
        class={styles.form}
        onSubmit={(event) => {
          event.preventDefault();
          save.start(event.currentTarget);
        }}
      >
        <Field label={text('text')} help={text('textHelp')}>
          {(control) => (
            <textarea
              id={control.id}
              name="text"
              rows={3}
              class={styles.question}
              required
              maxlength={longestPrompt}
              aria-describedby={control.describedBy}
              defaultValue={props.prompt?.text ?? ''}
            />
          )}
        </Field>
        <SharedFields
          markets={props.prompt ? [props.prompt] : props.markets}
          marketLocked={props.prompt !== undefined}
          personas={props.personas}
          country={country()}
          persona={persona()}
          tags={props.prompt?.tags.join(', ') ?? ''}
          onCountry={setCountry}
          onPersona={setPersona}
        />
        <Show when={props.prompt}>
          <Field label={text('namesBrand')} help={text('namesBrandHelp')}>
            {(control) => (
              <NativeSelect id={control.id} describedBy={control.describedBy} value={branded()} choices={brandedChoices()} onPick={(value) => setBranded(value as BrandedChoice)} />
            )}
          </Field>
          <div class="form-row">
            <Field label={text('intent')} help={text('intentHelp')}>
              {(control) => <NativeSelect id={control.id} describedBy={control.describedBy} value={intent()} choices={intentChoices()} onPick={setIntent} />}
            </Field>
            <Field label={text('stage')} help={text('stageHelp')}>
              {(control) => <NativeSelect id={control.id} describedBy={control.describedBy} value={stage()} choices={stageChoices()} onPick={setStage} />}
            </Field>
          </div>
          <p class={styles.hint}>{text('labelsHelp')}</p>
          <div class="form-row">
            <Field label={text('language')} help={text('languageHelp')}>
              {(control) => (
                <NativeSelect id={control.id} describedBy={control.describedBy} value={language()} choices={languageChoices(props.languages ?? [], props.prompt)} onPick={setLanguage} />
              )}
            </Field>
            <Show when={props.groups && props.prompt}>
              {(prompt) => (
                <Field label={text('variantOf')} help={text('variantOfHelp')}>
                  {(control) => <NativeSelect id={control.id} describedBy={control.describedBy} value={group()} choices={groupChoices(props.groups ?? [], prompt())} onPick={setGroup} />}
                </Field>
              )}
            </Show>
          </div>
          <label class="check">
            <input name="enabled" type="checkbox" defaultChecked={props.prompt?.enabled} aria-describedby="enabled-help" />
            {text('askIt')}
          </label>
          <p id="enabled-help" class={styles.hint}>
            {text('askItHelp')}
          </p>
        </Show>
        <Show when={props.prompt}>{(prompt) => <VolumeSection projectId={props.projectId} promptId={prompt().id} />}</Show>
        <ErrorMessage error={save.error()} />
        <div class={styles.buttons}>
          <button type="submit" class="primary" disabled={save.working()}>
            {save.working() ? text('saving') : text('save')}
          </button>
          <button type="button" class="quiet" onClick={() => props.onClose()}>
            {text('cancel')}
          </button>
        </div>
      </form>
    </Dialog>
  );
}

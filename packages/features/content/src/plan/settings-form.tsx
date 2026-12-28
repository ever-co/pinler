// SPDX-License-Identifier: Apache-2.0
import { ErrorMessage, Field, focusFirstProblem, NativeSelect } from '@ever-pinler/kit-ui';
import {
  type ContentPeriod,
  type ContentSettings,
  type ContentSettingsInput,
  saveContentSettings,
} from '@ever-pinler/runtime-api-client/api';
import { mutation, useCache } from '@ever-pinler/runtime-data';
import { createSignal, Show, untrack } from 'solid-js';
import styles from '../content.module.css';
import { focusWhenShown } from '../focus.ts';
import { valuesOf } from '../forms.ts';
import { keys } from '../keys.ts';
import { contentPeriods, listFrom, listProblem } from '../lib/settings.ts';
import { usePlanRefresh } from '../refresh.ts';
import { text } from '../texts/texts.ts';

/** The settings that are lists, each typed in one field with commas between its entries. */
const lists = ['cover', 'avoid', 'excludedCompetitors', 'followedDomains'] as const;
type List = (typeof lists)[number];
type Problems = Partial<Record<List, string>>;

const isPeriod = (value: string): value is ContentPeriod => contentPeriods.some((period) => period === value);
const periodChoices = () => contentPeriods.map((value) => ({ value, label: text(`period.${value}`) }));

interface ListFieldProps {
  name: List;
  label: string;
  note: string;
  placeholder?: string;
  saved: readonly string[];
  problem: string | undefined;
}

function ListField(props: ListFieldProps) {
  return (
    <Field label={props.label} note={props.note} problem={props.problem}>
      {(control) => (
        <input
          id={control.id}
          name={props.name}
          defaultValue={props.saved.join(', ')}
          placeholder={props.placeholder}
          aria-describedby={control.describedBy}
          aria-invalid={control.invalid}
        />
      )}
    </Field>
  );
}

function Check(props: { name: string; label: string; checked: boolean }) {
  return (
    <label class="check">
      <input name={props.name} type="checkbox" defaultChecked={props.checked} />
      {props.label}
    </label>
  );
}

interface FormProps {
  project: string;
  settings: ContentSettings;
  /** Nothing was ever saved: the form cannot be left, and the page opens with it. */
  neverSaved: boolean;
  onClose: () => void;
}

export function SettingsForm(props: FormProps) {
  const cache = useCache();
  const refresh = usePlanRefresh(() => props.project);
  // What the form opened with. Settings read again later change nothing a person typed.
  const opened = untrack(() => props.settings);
  const [period, setPeriod] = createSignal<ContentPeriod>(opened.pacePeriod);
  const [problems, setProblems] = createSignal<Problems>({});
  const save = mutation({
    run: (body: ContentSettingsInput) => saveContentSettings({ path: { id: props.project }, body }),
    onDone: (saved) => {
      cache.write(keys.settings(props.project), saved);
      props.onClose();
      void refresh();
    },
  });
  function submit(event: SubmitEvent & { currentTarget: HTMLFormElement }) {
    event.preventDefault();
    const form = event.currentTarget;
    const value = valuesOf(form);
    const typed = Object.fromEntries(lists.map((name) => [name, listFrom(value(name))])) as Record<List, string[]>;
    const found = Object.fromEntries(lists.map((name) => [name, listProblem(typed[name])])) as Problems;
    setProblems(found);
    if (Object.values(found).some(Boolean)) {
      requestAnimationFrame(() => focusFirstProblem(form));
      return;
    }
    save.start({
      ...typed,
      audience: value('audience'),
      language: value('language') || null,
      paceCount: Number(value('paceCount')),
      pacePeriod: period(),
      autopilot: value('autopilot') === 'on',
      nofollowExternalLinks: value('nofollowExternalLinks') === 'on',
    });
  }
  const focusFirst = focusWhenShown(() => !props.neverSaved);
  return (
    <form class={styles.form} onSubmit={submit}>
      <Field label={text('audienceField')}>
        {(control) => (
          <textarea
            id={control.id}
            ref={focusFirst}
            name="audience"
            class={styles.prose}
            rows={2}
            maxlength={2000}
            placeholder={text('audienceExample')}
            defaultValue={opened.audience}
          />
        )}
      </Field>
      <div class="form-row">
        <ListField
          name="cover"
          label={text('coverField')}
          note={text('commaSeparated')}
          placeholder={text('coverExample')}
          saved={opened.cover}
          problem={problems().cover}
        />
        <ListField
          name="avoid"
          label={text('avoidField')}
          note={text('commaSeparated')}
          placeholder={text('avoidExample')}
          saved={opened.avoid}
          problem={problems().avoid}
        />
      </div>
      <div class="form-row">
        <ListField
          name="excludedCompetitors"
          label={text('excludedField')}
          note={text('excludedNote')}
          saved={opened.excludedCompetitors}
          problem={problems().excludedCompetitors}
        />
        <Field label={text('languageField')} note={text('languageNote')}>
          {(control) => (
            <input
              id={control.id}
              name="language"
              maxlength={6}
              pattern="[a-z]{2,3}(-[A-Z]{2})?"
              placeholder={text('languageExample')}
              defaultValue={opened.language ?? ''}
              aria-describedby={control.describedBy}
            />
          )}
        </Field>
      </div>
      <div class="form-row">
        <Field label={text('paceField')} note={text('paceNote')}>
          {(control) => (
            <input
              id={control.id}
              name="paceCount"
              type="number"
              min={0}
              max={100}
              required
              defaultValue={opened.paceCount}
              aria-describedby={control.describedBy}
            />
          )}
        </Field>
        <Field label={text('periodField')}>
          {(control) => (
            <NativeSelect
              id={control.id}
              value={period()}
              choices={periodChoices()}
              onPick={(picked) => {
                if (isPeriod(picked)) setPeriod(picked);
              }}
            />
          )}
        </Field>
      </div>
      <div class={styles.choices}>
        <Check name="autopilot" label={text('autopilotField')} checked={opened.autopilot} />
        <Check name="nofollowExternalLinks" label={text('nofollowField')} checked={opened.nofollowExternalLinks} />
      </div>
      <ListField
        name="followedDomains"
        label={text('followedField')}
        note={text('followedNote')}
        placeholder={text('followedExample')}
        saved={opened.followedDomains}
        problem={problems().followedDomains}
      />
      <ErrorMessage error={save.error()} />
      <div class={styles.actions}>
        <button type="submit" class="primary" disabled={save.working()}>
          {save.working() ? text('saving') : text('saveSettings')}
        </button>
        <Show when={!props.neverSaved}>
          <button type="button" class="quiet" onClick={() => props.onClose()}>
            {text('cancel')}
          </button>
        </Show>
      </div>
    </form>
  );
}

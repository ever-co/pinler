// SPDX-License-Identifier: Apache-2.0
// Addresses a person already has, as prospects. The refused lines stay in the box to be corrected.
import { ErrorMessage, Field } from '@ever-pinler/kit-ui';
import { importProspects, type ProspectImport } from '@ever-pinler/runtime-api-client/api';
import { mutation, useCache } from '@ever-pinler/runtime-data';
import { createSignal, For, Show } from 'solid-js';
import { keys } from './keys.ts';
import { linesOf } from './lines.ts';
import styles from './mentions.module.css';
import { ListField, Problem } from './parts.tsx';
import { importLine, importProblem, prospectLimits } from './prospects.ts';
import { text } from './texts/texts.ts';

function ImportResult(props: { result: ProspectImport }) {
  return (
    <div class="notice" role="status">
      <p>{importLine(props.result)}</p>
      <Show when={props.result.refused.length > 0}>
        <ul class={styles.refused}>
          <For each={props.result.refused}>{({ line, reason }) => <li>{text('refusedLine', { line, reason })}</li>}</For>
        </ul>
      </Show>
    </div>
  );
}

export function ImportForm(props: { project: string }) {
  const cache = useCache();
  const [typed, setTyped] = createSignal('');
  const [note, setNote] = createSignal('');
  const [problem, setProblem] = createSignal<string>();
  const addresses = () => linesOf(typed());
  const send = mutation({
    run: () => {
      const origin = note().trim();
      const from = origin ? { note: origin } : {};
      return importProspects({ path: { id: props.project }, body: { addresses: addresses(), ...from } });
    },
    onDone: (result) => {
      setTyped(result.refused.map((item) => item.line).join('\n'));
      return cache.invalidate(keys.prospects(props.project));
    },
  });
  function submit(event: SubmitEvent) {
    event.preventDefault();
    const found = importProblem(addresses());
    setProblem(found);
    if (!found) send.start();
  }
  return (
    <form class={`${styles.form} ${styles.narrow}`} onSubmit={submit}>
      <ListField
        label={text('addresses')}
        rows={5}
        value={typed()}
        placeholder={text('addressesExample')}
        count={{ typed: addresses().length, limit: prospectLimits.imports }}
        onValue={setTyped}
      />
      <Field label={text('origin')} help={text('bareSite')}>
        {(control) => (
          <input
            id={control.id}
            value={note()}
            maxlength={prospectLimits.note}
            placeholder={text('originExample')}
            aria-describedby={control.describedBy}
            onInput={(event) => setNote(event.currentTarget.value)}
          />
        )}
      </Field>
      <Problem words={problem()} />
      <Show when={send.answer()}>{(result) => <ImportResult result={result()} />}</Show>
      <ErrorMessage error={send.error()} />
      <div class={styles.actions}>
        <button type="submit" disabled={send.working()}>
          {send.working() ? text('importing') : text('import')}
        </button>
      </div>
    </form>
  );
}

// SPDX-License-Identifier: Apache-2.0
import { Dialog, ErrorMessage, Field, LoadingRows } from '@ever-pinler/kit-ui';
import { ApiError } from '@ever-pinler/runtime-api-client';
import { listPersonas, type PersonaView, savePersona } from '@ever-pinler/runtime-api-client/api';
import { mutation, query, useCache } from '@ever-pinler/runtime-data';
import { createSignal, For, Show } from 'solid-js';
import { WideTable } from './parts.tsx';
import { text } from './texts/texts.ts';
import styles from './visibility.module.css';

const traits = ['role', 'need', 'budget', 'place'] as const;

function PersonaForm(props: { project: string; persona?: PersonaView; onDone: () => void; onClose: () => void }) {
  const save = mutation({
    run: (form: HTMLFormElement) => {
      const written = new FormData(form);
      const of = (field: string) => String(written.get(field) ?? '').trim() || null;
      return savePersona({ path: { id: props.project }, body: { id: props.persona?.id ?? null, name: of('name') ?? '', role: of('role'), need: of('need'), budget: of('budget'), place: of('place') } });
    },
    onDone: () => props.onDone(),
  });
  const taken = () => {
    const error = save.error();
    return error instanceof ApiError && error.status === 409 ? error.message : undefined;
  };
  return (
    <form
      class={styles.form}
      onSubmit={(event) => {
        event.preventDefault();
        save.start(event.currentTarget);
      }}
    >
      <Field label={text('personaName')} help={text('personaNameHelp')} problem={taken()}>
        {(control) => <input id={control.id} name="name" type="text" required maxlength="160" autocomplete="off" defaultValue={props.persona?.name ?? ''} aria-describedby={control.describedBy} aria-invalid={control.invalid} />}
      </Field>
      <For each={traits}>
        {(trait) => (
          <Field label={text(`trait.${trait}`)} help={text(`traitHelp.${trait}`)}>
            {(control) => <input id={control.id} name={trait} type="text" maxlength="300" autocomplete="off" defaultValue={props.persona?.[trait] ?? ''} aria-describedby={control.describedBy} />}
          </Field>
        )}
      </For>
      <ErrorMessage error={taken() ? null : save.error()} />
      <div class={styles.buttons}>
        <button type="submit" class="primary" disabled={save.working()}>
          {save.working() ? text('saving') : text(props.persona ? 'savePersona' : 'addPersona')}
        </button>
        <button type="button" class="quiet" onClick={() => props.onClose()}>
          {text('cancel')}
        </button>
      </div>
    </form>
  );
}

/** The buyers a prompt can be asked as. */
export function Personas(props: { project: string }) {
  const cache = useCache();
  const [open, setOpen] = createSignal<{ persona?: PersonaView }>();
  const list = query(() => ({ key: ['visibility', 'personas', props.project], read: (signal) => listPersonas({ path: { id: props.project }, signal }) }));
  const close = () => setOpen(undefined);
  const done = () => {
    close();
    void cache.invalidate(['visibility', 'personas', props.project]);
  };
  return (
    <section class="panel" aria-labelledby="visibility-personas">
      <h2 id="visibility-personas" class={styles.heading}>{text('personas')}</h2>
      <p class={styles.hint}>{text('personasNote')}</p>
      <ErrorMessage error={list.error()} />
      <Show when={list.data()} fallback={<Show when={!list.error()}><LoadingRows label={text('personasLoading')} rows={2} /></Show>}>
        {(found) => (
          <div class={styles.tracking}>
            <Show when={found().personas.length > 0} fallback={<p class={styles.muted}>{text('noPersonas')}</p>}>
              <WideTable label={text('personaList')}>
                <table class={styles.slots}>
                  <thead>
                    <tr>
                      <th scope="col">{text('personaName')}</th>
                      <For each={traits}>{(trait) => <th scope="col">{text(`trait.${trait}`)}</th>}</For>
                      <th scope="col">
                        <span class={styles.offscreen}>{text('column.actions')}</span>
                      </th>
                    </tr>
                  </thead>
                  <tbody>
                    <For each={found().personas}>
                      {(persona) => (
                        <tr>
                          <th scope="row">{persona.name}</th>
                          <For each={traits}>{(trait) => <td>{persona[trait] ?? '—'}</td>}</For>
                          <td class={styles.amount}>
                            <button type="button" class="quiet" aria-label={text('editCompany', { name: persona.name })} onClick={() => setOpen({ persona })}>
                              {text('change')}
                            </button>
                          </td>
                        </tr>
                      )}
                    </For>
                  </tbody>
                </table>
              </WideTable>
            </Show>
            <button type="button" class="quiet" onClick={() => setOpen({})}>
              {text('addPersona')}
            </button>
          </div>
        )}
      </Show>
      <Show when={open()}>
        {(now) => (
          <Dialog title={now().persona ? text('editCompany', { name: now().persona?.name ?? '' }) : text('addPersona')} description={text('personaFormNote')} closeLabel={text('close')} open onOpenChange={(isOpen) => !isOpen && close()}>
            <PersonaForm project={props.project} persona={now().persona} onDone={done} onClose={close} />
          </Dialog>
        )}
      </Show>
    </section>
  );
}

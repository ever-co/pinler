// SPDX-License-Identifier: Apache-2.0
import { ErrorMessage, Field } from '@ever-pinler/kit-ui';
import { ApiError } from '@ever-pinler/runtime-api-client';
import { type CitedDomainView, type SourceKindView, setVisibilitySourceKind } from '@ever-pinler/runtime-api-client/api';
import { mutation, useCache } from '@ever-pinler/runtime-data';
import { For } from 'solid-js';
import { kindLabel, kindWritten } from './kinds.ts';
import { WideTable } from './parts.tsx';
import { text } from './texts/texts.ts';
import styles from './visibility.module.css';

const numbers = new Intl.NumberFormat('en');
const exactPercent = new Intl.NumberFormat('en', { style: 'percent', maximumFractionDigits: 1 });
const signed = new Intl.NumberFormat('en', { signDisplay: 'exceptZero' });

/** How much of what the answers cite is of each kind of site. */
export function SourceKinds(props: { kinds: readonly SourceKindView[] }) {
  return (
    <section class="panel" aria-labelledby="visibility-kinds">
      <h2 id="visibility-kinds" class={styles.heading}>{text('kindsTitle')}</h2>
      <p class={styles.hint}>{text('kindsNote')}</p>
      <WideTable label={text('kindList')}>
        <table class={styles.slots}>
          <thead>
            <tr>
              <th scope="col">{text('column.kind')}</th>
              <th scope="col" class={styles.amount}>{text('column.domains')}</th>
              <th scope="col" class={styles.amount}>{text('column.citations')}</th>
              <th scope="col" class={styles.amount}>{text('column.share')}</th>
              <th scope="col" class={styles.amount}>{text('column.change')}</th>
            </tr>
          </thead>
          <tbody>
            <For each={props.kinds} keyed={(row) => row.kind}>
              {(row) => (
                <tr data-own={row().kind === 'own' ? 'true' : undefined}>
                  <th scope="row">{kindLabel(row().kind)}</th>
                  <td class={styles.amount}>{numbers.format(row().domains)}</td>
                  <td class={styles.amount}>{numbers.format(row().citations)}</td>
                  <td class={styles.amount}>{exactPercent.format(row().share)}</td>
                  <td class={styles.amount}>{signed.format(row().citations - row().before)}</td>
                </tr>
              )}
            </For>
          </tbody>
        </table>
      </WideTable>
    </section>
  );
}

/** The kind of one domain in the workspace's own words. An empty field goes back to the kind read from its name. */
export function KindField(props: { project: string; row: CitedDomainView }) {
  const cache = useCache();
  const save = mutation({
    run: (form: HTMLFormElement) => {
      const kind = kindWritten(String(new FormData(form).get('kind') ?? ''));
      return setVisibilitySourceKind({ path: { id: props.project, domain: props.row.domain }, body: { kind } });
    },
    onDone: () => cache.invalidate(['visibility', 'sources', props.project]),
  });
  const wrong = () => {
    const error = save.error();
    return error instanceof ApiError && error.code === 'invalid_kind' ? error.message : undefined;
  };
  return (
    <form
      class={styles.kindForm}
      onSubmit={(event) => {
        event.preventDefault();
        save.start(event.currentTarget);
      }}
    >
      <Field label={text('kindOf', { domain: props.row.domain })} help={text('kindHelp')} problem={wrong()}>
        {(control) => <input id={control.id} name="kind" type="text" maxlength="40" defaultValue={props.row.kindSet ? kindLabel(props.row.kind) : ''} placeholder={props.row.kindSet ? undefined : kindLabel(props.row.kind)} aria-describedby={control.describedBy} aria-invalid={control.invalid} />}
      </Field>
      <ErrorMessage error={wrong() ? null : save.error()} />
      <button type="submit" class="quiet" disabled={save.working()}>
        {text('saveKind')}
      </button>
    </form>
  );
}

// SPDX-License-Identifier: Apache-2.0
import { Dialog, ErrorMessage, Field, LoadingRows, NativeSelect } from '@ever-pinler/kit-ui';
import { type CompanyView, type FoundCompanyView, listVisibilityCompanies, mergeVisibilityCompanies, removeVisibilityCompany, saveVisibilityCompany } from '@ever-pinler/runtime-api-client/api';
import { mutation, query, useCache } from '@ever-pinler/runtime-data';
import { createSignal, For, Match, Show, Switch } from 'solid-js';
import { type CompanyWritten, companyWritten, DomainFields, NameFields, otherProblem } from './company-fields.tsx';
import { FoundCompanies } from './found-companies.tsx';
import { WideTable } from './parts.tsx';
import { text } from './texts/texts.ts';
import styles from './visibility.module.css';

const numbers = new Intl.NumberFormat('en');

/** The dialog that is open: a new competitor, one found in the answers, or one competitor and what happens to it. */
type Open = { kind: 'add' } | { kind: 'track'; found: FoundCompanyView } | { kind: 'edit' | 'merge' | 'remove'; company: CompanyView };

interface FormProps {
  project: string;
  onDone: () => void;
  onClose: () => void;
}

function CancelButton(props: { onClose: () => void }) {
  return (
    <button type="button" class="quiet" onClick={() => props.onClose()}>
      {text('cancel')}
    </button>
  );
}

/** What the answers say of a company nobody tracks, for a person to check before it is saved. */
const foundWritten = (found: FoundCompanyView): CompanyWritten => ({ name: found.name, otherNames: [], description: null, domains: [{ domain: found.site, kind: 'site' }] });

function SaveForm(props: FormProps & { company?: CompanyView; found?: FoundCompanyView }) {
  const shown = () => props.company ?? (props.found && foundWritten(props.found));
  const save = mutation({
    run: (form: HTMLFormElement) => saveVisibilityCompany({ path: { id: props.project }, body: { id: props.company?.id ?? null, ...companyWritten(new FormData(form)) } }),
    onDone: () => props.onDone(),
  });
  return (
    <form
      class={styles.form}
      onSubmit={(event) => {
        event.preventDefault();
        save.start(event.currentTarget);
      }}
    >
      <NameFields company={shown()} error={save.error()} />
      <DomainFields company={shown()} error={save.error()} />
      <ErrorMessage error={otherProblem(save.error())} />
      <div class={styles.buttons}>
        <button type="submit" class="primary" disabled={save.working()}>
          {save.working() ? text('saving') : text(props.company ? 'saveCompany' : props.found ? 'trackNow' : 'addCompetitor')}
        </button>
        <CancelButton onClose={props.onClose} />
      </div>
    </form>
  );
}

/** Asks into which company one is merged. Nothing is picked in advance: there is no way back. */
function MergeForm(props: FormProps & { company: CompanyView; into: readonly { id: string; label: string }[] }) {
  const [into, setInto] = createSignal('');
  const picked = () => props.into.find((one) => one.id === into());
  const choices = () => [{ value: '', label: text('pickCompany') }, ...props.into.map((one) => ({ value: one.id, label: one.label }))];
  const merge = mutation({
    run: () => mergeVisibilityCompanies({ path: { id: props.project }, body: { into: into(), merged: [props.company.id] } }),
    onDone: () => props.onDone(),
  });
  return (
    <form
      class={styles.form}
      onSubmit={(event) => {
        event.preventDefault();
        merge.start();
      }}
    >
      <Field label={text('mergeInto')} help={text('mergeHelp', { name: props.company.name })}>
        {(control) => <NativeSelect id={control.id} describedBy={control.describedBy} value={into()} choices={choices()} onPick={setInto} />}
      </Field>
      <Show when={picked()}>{(one) => <p>{text('mergeQuestion', { name: props.company.name, into: one().label })}</p>}</Show>
      <ErrorMessage error={merge.error()} />
      <div class={styles.buttons}>
        <button type="submit" class="primary" disabled={merge.working() || !picked()}>
          {text('mergeNow')}
        </button>
        <CancelButton onClose={props.onClose} />
      </div>
    </form>
  );
}

function RemoveForm(props: FormProps & { company: CompanyView }) {
  const remove = mutation({
    run: () => removeVisibilityCompany({ path: { id: props.project, companyId: props.company.id } }),
    onDone: () => props.onDone(),
  });
  return (
    <form
      class={styles.form}
      onSubmit={(event) => {
        event.preventDefault();
        remove.start();
      }}
    >
      <ErrorMessage error={remove.error()} />
      <div class={styles.buttons}>
        <button type="submit" class="primary" disabled={remove.working()}>
          {text('stopTrackingNow')}
        </button>
        <CancelButton onClose={props.onClose} />
      </div>
    </form>
  );
}

function CompetitorRow(props: { company: CompanyView; onOpen: (open: Open) => void }) {
  const names = () => props.company.otherNames.join(', ');
  return (
    <tr>
      <th scope="row">
        {props.company.name}
        <Show when={names()}>
          <span class={styles.routeDetail}>{names()}</span>
        </Show>
      </th>
      <td class={styles.searches}>{props.company.domains.map((one) => one.domain).join(', ') || text('noDomains')}</td>
      <td>
        <div class={styles.rowButtons}>
          <button type="button" class="quiet" aria-label={text('editCompany', { name: props.company.name })} onClick={() => props.onOpen({ kind: 'edit', company: props.company })}>
            {text('change')}
          </button>
          <button type="button" class="quiet" aria-label={text('mergeCompany', { name: props.company.name })} onClick={() => props.onOpen({ kind: 'merge', company: props.company })}>
            {text('merge')}
          </button>
          <button type="button" class="quiet" aria-label={text('stopTrackingOf', { name: props.company.name })} onClick={() => props.onOpen({ kind: 'remove', company: props.company })}>
            {text('stopTracking')}
          </button>
        </div>
      </td>
    </tr>
  );
}

/** The companies the brand is compared with: their names and domains, and what a person does with each. */
export function Competitors(props: { project: string; brand: CompanyView }) {
  const cache = useCache();
  const [open, setOpen] = createSignal<Open>();
  const list = query(() => ({
    key: ['visibility', 'companies', props.project],
    read: (signal) => listVisibilityCompanies({ path: { id: props.project }, signal }),
  }));
  const close = () => setOpen(undefined);
  const done = () => {
    close();
    // Every figure counts by company.
    void cache.invalidate(['visibility']);
  };
  const opened = () => {
    const now = open();
    return now && 'company' in now ? now.company : undefined;
  };
  const found = () => {
    const now = open();
    return now?.kind === 'track' ? now.found : undefined;
  };
  const title = () => {
    const name = opened()?.name ?? found()?.name ?? '';
    switch (open()?.kind) {
      case 'track':
        return text('trackCompany', { name });
      case 'edit':
        return text('editCompany', { name });
      case 'merge':
        return text('mergeCompany', { name });
      case 'remove':
        return text('stopTrackingOf', { name });
      default:
        return text('addCompetitor');
    }
  };
  const note = () => {
    switch (open()?.kind) {
      case 'remove':
        return text('stopTrackingNote');
      case 'track':
        return text('trackNote');
      case 'merge':
        return text('mergeNote');
      default:
        return text('readAgainNote');
    }
  };
  /** The companies one can go into, the brand last. */
  const others = () => {
    const rest = (list.data() ?? []).filter((one) => one.id !== opened()?.id);
    return [...rest.map((one) => ({ id: one.id, label: one.name })), { id: props.brand.id, label: text('brandOption', { name: props.brand.name }) }];
  };
  return (
    <section class="panel" aria-labelledby="visibility-competitors">
      <h2 id="visibility-competitors" class={styles.heading}>{text('competitors')}</h2>
      <p class={styles.hint}>{text('competitorsNote')}</p>
      <ErrorMessage error={list.error()} />
      <Show when={list.data()} fallback={<Show when={!list.error()}><LoadingRows label={text('competitorsLoading')} rows={3} /></Show>}>
        {(companies) => (
          <div class={styles.tracking}>
            <Show when={companies().length > 0} fallback={<p class={styles.muted}>{text('noCompetitors')}</p>}>
              <WideTable label={text('competitorList')}>
                <table class={styles.slots}>
                  <thead>
                    <tr>
                      <th scope="col">{text('column.company')}</th>
                      <th scope="col" class={styles.searches}>{text('column.domains')}</th>
                      <th scope="col">
                        <span class={styles.offscreen}>{text('column.actions')}</span>
                      </th>
                    </tr>
                  </thead>
                  <tbody>
                    <For each={companies()}>{(company) => <CompetitorRow company={company} onOpen={setOpen} />}</For>
                  </tbody>
                </table>
              </WideTable>
              <p class={styles.muted}>{text('competitorCount', { count: companies().length, number: numbers.format(companies().length) })}</p>
            </Show>
            <button type="button" class="quiet" onClick={() => setOpen({ kind: 'add' })}>
              {text('addCompetitor')}
            </button>
            <FoundCompanies project={props.project} onTrack={(company) => setOpen({ kind: 'track', found: company })} />
          </div>
        )}
      </Show>
      <Show when={open()}>
        {(now) => (
          <Dialog title={title()} description={note()} closeLabel={text('close')} open onOpenChange={(isOpen) => !isOpen && close()}>
            <Switch fallback={<SaveForm project={props.project} company={opened()} found={found()} onDone={done} onClose={close} />}>
              <Match when={now().kind === 'merge' && opened()}>{(company) => <MergeForm project={props.project} company={company()} into={others()} onDone={done} onClose={close} />}</Match>
              <Match when={now().kind === 'remove' && opened()}>{(company) => <RemoveForm project={props.project} company={company()} onDone={done} onClose={close} />}</Match>
            </Switch>
          </Dialog>
        )}
      </Show>
    </section>
  );
}

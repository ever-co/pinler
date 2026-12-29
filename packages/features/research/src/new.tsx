// SPDX-License-Identifier: Apache-2.0
import { type SectionProps, sharedKeys } from '@ever-pinler/contract-feature';
import { Empty, ErrorMessage, Field, Link, LoadingRows, NativeSelect } from '@ever-pinler/kit-ui';
import {
  type ConnectionsProvider,
  createSchedule,
  estimateCost,
  getRun,
  listProviders,
  saveWatch,
  startRun,
  type WatchKind,
} from '@ever-pinler/runtime-api-client/api';
import { mutation, query, useCache } from '@ever-pinler/runtime-data';
import { useNavigate, useSearchParams } from '@solidjs/router';
import { createEffect, createSignal, For, Show } from 'solid-js';
import { OperationFields } from './fields.tsx';
import { researchForm } from './form.ts';
import { chosenHour, HourFields } from './hour.tsx';
import { intervalChoices, usualInterval } from './intervals.ts';
import { watchId } from './keys.ts';
import { isSnapshot, watchKindOf } from './labels.ts';
import { operationName } from './names.ts';
import { type Check, PriceNote, readPrice } from './price.tsx';
import { requestKeys } from './request-keys.ts';
import styles from './research.module.css';
import { text } from './texts/texts.ts';

const providersKey = [sharedKeys.providers] as const;
/** How long the form rests before its price is read again. */
const restBeforePrice = 400;
const kinds: readonly WatchKind[] = ['keyword', 'prompt', 'page', 'domain', 'custom'];
type Outcome = 'once' | 'repeat' | 'watch';

function SupplierRow(props: { provider: ConnectionsProvider; chosen: boolean; base: string; onPick: () => void }) {
  const id = () => `supplier-${props.provider.id}`;
  const operations = () => props.provider.capabilities.map(operationName).join(' · ');
  return (
    <li class={styles.supplier} data-off={props.provider.configured ? undefined : ''}>
      <input
        type="radio"
        name="supplier"
        id={id()}
        value={props.provider.id}
        checked={props.chosen}
        disabled={!props.provider.configured}
        onChange={() => props.onPick()}
      />
      <label for={id()}>
        {props.provider.name}
        <small>
          {operations()}
          <Show when={!props.provider.configured}> {text('setupRequired')}</Show>
        </small>
      </label>
      <Show when={!props.provider.configured}>
        <Link class="text-link" href={`${props.base}/providers#provider-${props.provider.id}`}>
          {text('setUp', { name: props.provider.name })}
        </Link>
      </Show>
    </li>
  );
}

/** Choose a supplier and its operation, fill in its form, see the price of one run, then run, repeat or save it. */
export default function NewResearch(props: SectionProps) {
  const navigate = useNavigate();
  const cache = useCache();
  const [search] = useSearchParams<{ run?: string }>();
  const project = () => props.project.id;
  const providers = query(() => ({ key: providersKey, read: (signal) => listProviders({ signal }) }));
  const again = query(() => ({
    key: [sharedKeys.run, project(), search.run],
    read: (signal) => getRun({ path: { id: project(), runId: search.run ?? '' }, signal }),
    when: search.run !== undefined,
  }));
  const form = researchForm(
    () => providers.data() ?? [],
    () => again.data(),
  );
  const { ready, supplier, capability, request } = form;
  const [outcome, setOutcome] = createSignal<Outcome>('once');
  const [interval, setInterval] = createSignal(usualInterval);
  const hour = chosenHour(interval);
  const [watchName, setWatchName] = createSignal('');
  const [watchKind, setWatchKind] = createSignal<WatchKind>();
  const [notice, setNotice] = createSignal<string>();
  const snapshot = () => isSnapshot(supplier(), capability(), form.values());
  const chosen = (): Outcome => (outcome() === 'repeat' && snapshot() ? 'once' : outcome());

  // The price follows the form once it rests, so typing does not ask the server at every key.
  const [priced, setPriced] = createSignal<Check>();
  let rest: ReturnType<typeof setTimeout> | undefined;
  function priceLater() {
    clearTimeout(rest);
    rest = setTimeout(() => setPriced(request()), restBeforePrice);
  }
  const price = readPrice(project, priced);
  /** Whether the price is about the form as it stands now. */
  const isOfForm = () => request() !== undefined && JSON.stringify(request()) === JSON.stringify(priced());
  const shownPrice = () => (isOfForm() ? price.found() : undefined);
  const isPriceRead = () => isOfForm() && price.isRead();
  // What spends money waits until its price stands there, or until the page has said that it could not be read.
  const canSubmit = () => request() !== undefined && !submit.working() && (chosen() === 'watch' || isPriceRead());

  function choose(next: () => void) {
    next();
    setNotice(undefined);
    priceLater();
  }
  function pickSupplier(id: string) {
    choose(() => form.pickSupplier(id));
  }
  function pickOperation(operation: string) {
    choose(() => form.pickOperation(operation));
  }
  function type(name: string, value: string) {
    choose(() => form.type(name, value));
  }
  // The form is priced once it opens, and a run asked again once its own values are there.
  const openedWith = () => `${ready().length > 0}:${again.data()?.id ?? ''}`;
  createEffect(openedWith, () => priceLater());

  const estimate = mutation({
    run: () => estimateCost({ path: { id: project() }, body: request() ?? { providerId: '', capability: '', input: {} } }),
    onDone: () => setNotice(text('estimateSaved')),
  });
  const keys = requestKeys();
  const submit = mutation({
    run: async () => {
      const asked = request();
      if (!asked) throw new Error(text('notAnObject'));
      if (chosen() === 'watch') {
        const kind = watchKind() ?? watchKindOf(asked.capability);
        const item = await saveWatch({ path: { id: project() }, body: { ...asked, name: watchName(), kind } });
        return { list: sharedKeys.watchlist, page: `watchlist#${watchId(item.id)}` };
      }
      if (chosen() === 'repeat') {
        const body = { ...asked, intervalMinutes: Number(interval()), ...hour.asked() };
        const repeated = [project(), body];
        await createSchedule({ path: { id: project() }, body, requestKey: keys.of(repeated) });
        keys.confirm(repeated);
        return { list: sharedKeys.schedules, page: 'schedules' };
      }
      const paid = [project(), asked];
      const run = await startRun({ path: { id: project() }, body: asked, requestKey: keys.of(paid) });
      keys.confirm(paid);
      return { list: undefined, page: `runs/${run.id}` };
    },
    onDone: async (done) => {
      await cache.invalidate(done.list ? [done.list, project()] : ['research', 'runs', project()]);
      navigate(`${props.base}/${done.page}`);
    },
  });
  const buttonText = () => {
    if (submit.working()) return text('submitting');
    if (chosen() === 'watch') return text('watch');
    if (chosen() === 'repeat') return text('schedule');
    return text('start');
  };

  return (
    <div class={styles.page}>
      <div class={styles.top}>
        <h2 class={styles.title}>{text('setup')}</h2>
        <Link class="text-link" href={`${props.base}/runs`}>
          {text('viewHistory')}
        </Link>
      </div>
      <ErrorMessage error={providers.error() ?? again.error()} />
      <Show when={!providers.loading()} fallback={<LoadingRows label={text('loadingProviders')} rows={3} />}>
        <Show
          when={ready().length > 0}
          fallback={
            <Show when={providers.succeeded()}>
              <Empty title={text('noProviders')} icon="search">
                <p>{text('noProvidersHint')}</p>
                <Link class="button-link" href={`${props.base}/providers`}>
                  {text('openProviders')}
                </Link>
              </Empty>
            </Show>
          }
        >
          <form
            class={styles.layout}
            onSubmit={(event) => {
              event.preventDefault();
              if (!canSubmit()) return;
              setNotice(undefined);
              submit.start();
            }}
          >
            <div class={styles.form}>
              <fieldset class={styles.group}>
                <legend>{text('supplier')}</legend>
                <ul class={styles.suppliers}>
                  <For each={form.suppliers()}>
                    {(provider) => (
                      <SupplierRow
                        provider={provider}
                        chosen={provider.id === supplier()?.id}
                        base={props.base}
                        onPick={() => pickSupplier(provider.id)}
                      />
                    )}
                  </For>
                </ul>
                <Show when={(supplier()?.capabilities.length ?? 0) > 1}>
                  <Field label={text('operation')}>
                    {(control) => (
                      <NativeSelect
                        id={control.id}
                        value={capability()}
                        choices={(supplier()?.capabilities ?? []).map((operation) => ({ value: operation, label: operationName(operation) }))}
                        onPick={pickOperation}
                      />
                    )}
                  </Field>
                </Show>
              </fieldset>

              <fieldset class={styles.group}>
                <legend>{operationName(capability())}</legend>
                <Show when={supplier()?.operations[capability()]?.description}>
                  {(description) => <p class={styles.muted}>{description()}</p>}
                </Show>
                <OperationFields form={form} onType={type} />
              </fieldset>

              <fieldset class={styles.group}>
                <legend>{text('saveOrRepeat')}</legend>
                <div class={styles.choices} role="radiogroup" aria-label={text('saveOrRepeat')}>
                  <label class="check">
                    <input type="radio" name="outcome" checked={chosen() === 'once'} onChange={() => choose(() => setOutcome('once'))} />
                    {text('runOnce')}
                  </label>
                  <label class="check">
                    <input
                      type="radio"
                      name="outcome"
                      checked={chosen() === 'repeat'}
                      disabled={snapshot()}
                      aria-describedby={snapshot() ? 'snapshot-note' : undefined}
                      onChange={() => choose(() => setOutcome('repeat'))}
                    />
                    {text('repeat')}
                  </label>
                  <Show when={snapshot()}>
                    <p id="snapshot-note" class={styles.muted}>
                      {text('snapshot')}
                    </p>
                  </Show>
                  <Show when={chosen() === 'repeat'}>
                    <div class={styles.under}>
                      <Field label={text('every')}>
                        {(control) => (
                          <NativeSelect
                            id={control.id}
                            value={interval()}
                            choices={intervalChoices()}
                            onPick={setInterval}
                          />
                        )}
                      </Field>
                      <HourFields hour={hour} project={project()} />
                    </div>
                  </Show>
                  <label class="check">
                    <input type="radio" name="outcome" checked={chosen() === 'watch'} onChange={() => choose(() => setOutcome('watch'))} />
                    {text('saveWatch')}
                  </label>
                  <Show when={chosen() === 'watch'}>
                    <div class={styles.under}>
                      <Field label={text('watchName')}>
                        {(control) => (
                          <input
                            id={control.id}
                            required
                            maxlength={120}
                            aria-describedby={control.describedBy}
                            value={watchName()}
                            onInput={(event) => setWatchName(event.currentTarget.value)}
                          />
                        )}
                      </Field>
                      <Field label={text('watchKind')}>
                        {(control) => (
                          <NativeSelect
                            id={control.id}
                            value={watchKind() ?? watchKindOf(capability())}
                            choices={kinds.map((kind) => ({ value: kind, label: text(`kind.${kind}`) }))}
                            onPick={(kind) => setWatchKind(kinds.find((known) => known === kind))}
                          />
                        )}
                      </Field>
                    </div>
                  </Show>
                </div>
              </fieldset>
            </div>

            <aside class={`panel ${styles.price}`} aria-labelledby="price-title">
              <h2 id="price-title">{text('price')}</h2>
              <p class={styles.muted}>
                {supplier()?.name} · {operationName(capability())}
              </p>
              <div role="status" class={styles.figures}>
                <Show when={request()} fallback={<p class={styles.muted}>{text('fillToPrice')}</p>}>
                  <PriceNote price={shownPrice()} isRead={isPriceRead()} />
                </Show>
              </div>
              <ErrorMessage error={price.error()} />
              <Show when={shownPrice()}>
                <button type="button" class="text-button" disabled={estimate.working()} onClick={() => estimate.start()}>
                  {text('saveEstimate')}
                </button>
              </Show>
              <div class={styles.submit}>
                <ErrorMessage error={submit.error() ?? estimate.error()} />
                <Show when={notice()}>
                  <p role="status" class="notice">
                    {notice()}
                  </p>
                </Show>
                <button type="submit" class="primary" disabled={!canSubmit()}>
                  {buttonText()}
                </button>
              </div>
            </aside>
          </form>
        </Show>
      </Show>
    </div>
  );
}

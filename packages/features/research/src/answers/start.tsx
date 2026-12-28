// SPDX-License-Identifier: Apache-2.0
import { type OwnAnswerProps, sharedKeys } from '@ever-pinler/contract-feature';
import { useFrame } from '@ever-pinler/contract-feature/view';
import { ErrorMessage, Field, Link, NativeSelect } from '@ever-pinler/kit-ui';
import { type ConnectionsProvider, listProviders, type Run, startRun } from '@ever-pinler/runtime-api-client/api';
import { mutation, query, useCache } from '@ever-pinler/runtime-data';
import { createSignal, Show } from 'solid-js';
import { OperationFields } from '../fields.tsx';
import { type Pair, pairsOf } from '../findings.ts';
import { researchForm } from '../form.ts';
import { fieldsOf } from '../labels.ts';
import { operationName } from '../names.ts';
import { Pairs } from '../pairs.tsx';
import { type Check, PriceNote, readPrice } from '../price.tsx';
import { requestKeys } from '../request-keys.ts';
import styles from '../research.module.css';
import { text } from '../texts/texts.ts';
import { Read } from './read.tsx';

/** The input of a run under the names its form gives the fields. */
function inputPairs(check: Check, provider: ConnectionsProvider | undefined): Pair[] {
  const labels = new Map((fieldsOf(provider, check.capability) ?? []).map(({ name, label }) => [name, label]));
  const named = Object.entries(check.input).map(([name, value]): [string, unknown] => [labels.get(name) ?? name, value]);
  return labels.size > 0 ? named.flatMap(([label, value]) => pairsOf({ [label]: value }).map((pair) => ({ ...pair, label }))) : pairsOf(check.input);
}

interface ReviewProps {
  check: Check;
  provider: ConnectionsProvider | undefined;
  project: string;
  working: boolean;
  error: unknown;
  onConfirm: () => void;
  onEdit: () => void;
}

/** What the run would do and what it costs. Only the button here starts it. */
function Review(props: ReviewProps) {
  const price = readPrice(
    () => props.project,
    () => props.check,
  );
  return (
    <section class={styles.question} aria-label={text('runEstimate')}>
      <h4
        class={styles.answerTitle}
        tabindex="-1"
        ref={(element) => {
          requestAnimationFrame(() => element.focus());
        }}
      >
        {props.provider?.name ?? props.check.providerId} · {operationName(props.check.capability)}
      </h4>
      <div role="status" class={styles.figures}>
        <PriceNote price={price.found()} isRead={price.isRead()} />
      </div>
      <Show when={Object.keys(props.check.input).length > 0}>
        <details>
          <summary>{text('reviewInputs')}</summary>
          <Pairs pairs={inputPairs(props.check, props.provider)} />
        </details>
      </Show>
      <div class={styles.buttons}>
        <button type="button" class="primary" disabled={props.working || !price.isRead()} onClick={() => props.onConfirm()}>
          {props.working ? text('submitting') : text('confirmResearchRun')}
        </button>
        <button type="button" class="text-button" disabled={props.working} onClick={() => props.onEdit()}>
          {text('editInputs')}
        </button>
      </div>
      <ErrorMessage error={props.error ?? price.error()} />
    </section>
  );
}

/** A form for one run of any supplier, small enough for a conversation: fill it in, see the price, then agree. */
function ResearchForOneRun(props: OwnAnswerProps & { providers: readonly ConnectionsProvider[] }) {
  const cache = useCache();
  const form = researchForm(() => props.providers);
  const [reviewed, setReviewed] = createSignal<Check>();
  let element: HTMLFormElement | undefined;
  const keys = requestKeys();
  const named = (check: Check) => [props.project.id, check];
  const run = mutation<Check, Run>({
    // The key stays with the request until the server took it, so a second click after a lost answer finds the first run.
    run: (check) => startRun({ path: { id: props.project.id }, body: check, requestKey: keys.of(named(check)) }),
    onDone: async (_started, check) => {
      keys.confirm(named(check));
      await cache.invalidate(['research', 'runs', props.project.id]);
    },
  });
  const suppliers = () =>
    form.suppliers().map(({ id, name, configured }) => ({
      value: id,
      label: configured ? name : `${name} ${text('setupRequired')}`,
      disabled: !configured,
    }));
  function edit() {
    run.reset();
    setReviewed(undefined);
    requestAnimationFrame(() => element?.focus());
  }
  return (
    <Show
      when={!run.answer()}
      fallback={
        <>
          <p role="status">{text('runSubmitted')}</p>
          <Link
            class="text-link"
            ref={(link: HTMLAnchorElement) => {
              requestAnimationFrame(() => link.focus());
            }}
            href={`${props.base}/runs/${run.answer()?.id}`}
            onClick={() => props.onFollow()}
          >
            {text('openResearchEvidence')}
          </Link>
        </>
      }
    >
      <Show
        when={reviewed()}
        fallback={
          <form
            class={styles.question}
            tabindex="-1"
            ref={(created) => {
              element = created;
            }}
            aria-label={text('newResearchForm')}
            onSubmit={(event) => {
              event.preventDefault();
              setReviewed(form.request());
            }}
          >
            <Field label={text('supplier')}>
              {(control) => (
                <NativeSelect id={control.id} value={form.supplier()?.id ?? ''} choices={suppliers()} onPick={form.pickSupplier} />
              )}
            </Field>
            <Field label={text('operation')}>
              {(control) => (
                <NativeSelect
                  id={control.id}
                  value={form.capability()}
                  choices={(form.supplier()?.capabilities ?? []).map((operation) => ({ value: operation, label: operationName(operation) }))}
                  onPick={form.pickOperation}
                />
              )}
            </Field>
            <OperationFields form={form} onType={form.type} />
            <div class={styles.buttons}>
              <button type="submit" disabled={form.request() === undefined}>
                {text('estimateRun')}
              </button>
            </div>
          </form>
        }
      >
        {(check) => (
          <Review
            check={check()}
            provider={form.supplier()}
            project={props.project.id}
            working={run.working()}
            error={run.error()}
            onConfirm={() => run.start(check())}
            onEdit={edit}
          />
        )}
      </Show>
    </Show>
  );
}

/** One run of research from the conversation. It also says where to start when no model takes what was typed there. */
export default function StartAnswer(props: OwnAnswerProps) {
  const frame = useFrame();
  const providers = query(() => ({ key: [sharedKeys.providers], read: (signal) => listProviders({ signal }) }));
  const canRun = () => providers.data()?.some((provider) => provider.kind === 'research' && provider.configured) ?? false;
  return (
    <>
      <Show when={props.request !== undefined} fallback={<p>{text('chooseForEstimate')}</p>}>
        <p>{text('whereToStart')}</p>
        <Show when={frame.viewer().visitor}>
          <p>{text('needsAccount')}</p>
        </Show>
      </Show>
      <Read from={providers}>
        {(found) => (
          <Show
            when={canRun()}
            fallback={
              <>
                <p>{text('noProviders')}</p>
                <Link class="text-link" href={`${props.base}/providers`} onClick={() => props.onFollow()}>
                  {text('openProviders')}
                </Link>
              </>
            }
          >
            <ResearchForOneRun {...props} providers={found()} />
          </Show>
        )}
      </Read>
    </>
  );
}

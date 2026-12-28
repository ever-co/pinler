// SPDX-License-Identifier: Apache-2.0
// Asks every saved question on one answer route at a fixed interval. The one button first says what that schedules and
// costs, and only then schedules it.
import { sharedKeys } from '@ever-pinler/contract-feature';
import { Empty, ErrorMessage, Field, LoadingRows, NativeSelect, ProjectLink } from '@ever-pinler/kit-ui';
import { ApiError } from '@ever-pinler/runtime-api-client';
import { type BuyerQuestionTracking, type ConnectionsProvider, trackBuyerQuestions } from '@ever-pinler/runtime-api-client/api';
import { mutation, type Query, useCache } from '@ever-pinler/runtime-data';
import { createSignal, Show } from 'solid-js';
import { keys } from './keys.ts';
import styles from './mentions.module.css';
import { Notice } from './parts.tsx';
import { RouteFields } from './route-fields.tsx';
import { text } from './texts/texts.ts';
import {
  canConfirm,
  confirmLabel,
  costLine,
  intervalName,
  intervalOf,
  isApplied,
  liveAnswerRoutes,
  optionsOf,
  previewLine,
  routeFields,
  type RouteValues,
  trackedLine,
  trackingIntervals,
  type TrackingInterval,
  usualInterval,
} from './tracking.ts';

const refusedAsChanged = 409;

/** What the last answer says: what would be scheduled, with the cost while that can be confirmed, or what was. */
function Outcome(props: { result: BuyerQuestionTracking }) {
  return (
    <div class={`notice ${styles.outcome}`} role="status">
      <Show when={!isApplied(props.result)} fallback={<p>{trackedLine(props.result)}</p>}>
        <p>{previewLine(props.result)}</p>
        <Show when={canConfirm(props.result)}>
          <p class="muted">{costLine(props.result.estimate)}</p>
        </Show>
      </Show>
    </div>
  );
}

interface FormProps {
  project: string;
  routes: readonly ConnectionsProvider[];
  first: ConnectionsProvider;
  revision: number;
  /** The questions changed since a preview that was then confirmed. */
  changed: boolean;
  isMain: boolean;
  onChanged: (changed: boolean) => void;
}

/** Made anew for each revision of the questions, so a preview never outlives the list it counted. */
function TrackingForm(props: FormProps) {
  const cache = useCache();
  const [picked, setPicked] = createSignal<string>();
  const [interval, setInterval] = createSignal<TrackingInterval>(usualInterval);
  const [values, setValues] = createSignal<RouteValues>({});
  const route = () => props.routes.find((one) => one.id === picked()) ?? props.first;
  const fields = () => routeFields(route());
  const send = mutation({
    run: (confirm: boolean) =>
      trackBuyerQuestions({
        path: { id: props.project },
        body: {
          providerId: route().id,
          options: optionsOf(fields(), values()),
          intervalMinutes: interval(),
          confirm,
          revision: props.revision,
        },
      }),
    onStart: () => props.onChanged(false),
    onDone: (result) => {
      if (!isApplied(result)) return;
      void cache.invalidate(keys.questions(props.project));
      void cache.invalidate([sharedKeys.schedules, props.project]);
      void cache.invalidate([sharedKeys.watchlist, props.project]);
    },
    onFailed: (failure) => {
      if (!(failure instanceof ApiError) || failure.status !== refusedAsChanged) return;
      props.onChanged(true);
      void cache.invalidate(keys.questions(props.project));
    },
  });
  const waiting = () => {
    const result = send.answer();
    return result && canConfirm(result) ? result : undefined;
  };
  const buttonLabel = () => {
    if (send.working()) return send.input() ? text('scheduling') : text('checking');
    const result = waiting();
    return result ? confirmLabel(result) : text('previewRuns');
  };
  /** Any change of the form starts over: what a preview said holds only for what it was asked. */
  function choose(change: () => void) {
    change();
    send.reset();
    props.onChanged(false);
  }
  function pickRoute(id: string) {
    choose(() => {
      setPicked(id);
      setValues({});
    });
  }
  function submit(event: SubmitEvent) {
    event.preventDefault();
    send.start(waiting() !== undefined);
  }
  return (
    <form class={styles.form} onSubmit={submit}>
      <div class="form-row">
        <Field label={text('route')}>
          {(control) => (
            <NativeSelect
              id={control.id}
              value={route().id}
              choices={props.routes.map((one) => ({ value: one.id, label: one.name }))}
              onPick={pickRoute}
            />
          )}
        </Field>
        <Field label={text('ask')}>
          {(control) => (
            <NativeSelect
              id={control.id}
              value={String(interval())}
              choices={trackingIntervals.map((minutes) => ({ value: String(minutes), label: intervalName(minutes) }))}
              onPick={(value) => choose(() => setInterval(intervalOf(value)))}
            />
          )}
        </Field>
      </div>
      <RouteFields
        description={route().operations.answers?.description ?? ''}
        fields={fields()}
        values={values()}
        onValue={(name, value) => choose(() => setValues({ ...values(), [name]: value }))}
      />
      <p class={styles.help}>{text('costNote')}</p>
      <Show when={send.answer()}>{(result) => <Outcome result={result()} />}</Show>
      <Notice words={props.changed ? text('changedSincePreview') : undefined} />
      <ErrorMessage error={props.changed ? undefined : send.error()} />
      <div class={styles.actions}>
        <button type="submit" class={props.isMain ? 'primary' : undefined} disabled={send.working()}>
          {buttonLabel()}
        </button>
      </div>
    </form>
  );
}

interface TrackingProps {
  project: string;
  base: string;
  revision: number;
  providers: Query<ConnectionsProvider[]>;
  /** Whether its button is the one the page leads to. While the questions are edited, saving them comes first. */
  isMain: boolean;
}

export function Tracking(props: TrackingProps) {
  const [changed, setChanged] = createSignal(false);
  const routes = () => liveAnswerRoutes(props.providers.data() ?? []);
  return (
    <section class="panel" aria-labelledby="track-questions-title">
      <div class="panel-title">
        <h2 id="track-questions-title">{text('trackTitle')}</h2>
      </div>
      <ErrorMessage error={props.providers.error()} />
      <Show when={props.providers.loading()}>
        <LoadingRows label={text('loadingRoutes')} rows={2} />
      </Show>
      <Show when={props.providers.data() && routes().length === 0}>
        <Empty title={text('noRoutes')} icon="plug">
          <p>{text('noRoutesNote')}</p>
          <ProjectLink base={props.base} route="providers">
            {text('manageProviders')}
          </ProjectLink>
        </Empty>
      </Show>
      <Show when={routes()[0]}>
        {(first) => (
          <Show when={props.revision} keyed>
            {(revision) => (
              <TrackingForm
                project={props.project}
                routes={routes()}
                first={first()}
                revision={revision}
                changed={changed()}
                isMain={props.isMain}
                onChanged={setChanged}
              />
            )}
          </Show>
        )}
      </Show>
    </section>
  );
}

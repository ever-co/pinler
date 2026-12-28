// SPDX-License-Identifier: Apache-2.0
// An open pitch: whom it goes to, its text, what the checks say, its approval, and then sending it by hand.
import { ErrorMessage, Field, NativeSelect } from '@ever-pinler/kit-ui';
import { ApiError } from '@ever-pinler/runtime-api-client';
import { approvePitch, type Pitch, type PitchDetail, skipPitch, updatePitch } from '@ever-pinler/runtime-api-client/api';
import { mutation } from '@ever-pinler/runtime-data';
import { displayTime } from '@ever-pinler/runtime-strings';
import { createSignal, Show, untrack } from 'solid-js';
import { Contacts } from './contacts.tsx';
import { focusWhenShown } from './focus.ts';
import { Handoff } from './handoff.tsx';
import { dayOf } from './lines.ts';
import styles from './mentions.module.css';
import { Notice } from './parts.tsx';
import { type Changed, Checks, Footer, type Landing, Letter, pitchPath, usePitches } from './pitch-parts.tsx';
import {
  approveHint,
  authorOf,
  blockingChecks,
  fieldsOf,
  hasChanges,
  isBeingWritten,
  type PitchChanges,
  type PitchFields,
  pitchChanges,
  pitchKindLabel,
  pitchKindOf,
  pitchKinds,
  pitchLimits,
} from './pitches.ts';
import own from './pitches.module.css';
import { SkipForm } from './skip-form.tsx';
import { text } from './texts/texts.ts';
import { WriteForMe } from './write-for-me.tsx';

const refusedAsChanged = 409;

type ChangeField = (change: Partial<PitchFields>) => void;

function Recipient(props: { fields: PitchFields; onChange: ChangeField }) {
  return (
    <div class={own.thirds}>
      <Field label={text('kindOfRequest')}>
        {(control) => (
          <NativeSelect
            id={control.id}
            value={props.fields.kind}
            choices={pitchKinds.map((kind) => ({ value: kind, label: pitchKindLabel(kind) }))}
            onPick={(value) => props.onChange({ kind: pitchKindOf(value) })}
          />
        )}
      </Field>
      <Field label={text('sendTo')}>
        {(control) => (
          <input
            id={control.id}
            type="email"
            value={props.fields.recipient}
            placeholder={text('addressExample')}
            onInput={(event) => props.onChange({ recipient: event.currentTarget.value })}
          />
        )}
      </Field>
      <Field label={text('greetingName')}>
        {(control) => (
          <input
            id={control.id}
            value={props.fields.recipientName}
            maxlength={pitchLimits.recipientName}
            placeholder={text('greetingNameExample')}
            onInput={(event) => props.onChange({ recipientName: event.currentTarget.value })}
          />
        )}
      </Field>
    </div>
  );
}

function Words(props: { fields: PitchFields; onChange: ChangeField }) {
  return (
    <>
      <Field label={text('yourPage')}>
        {(control) => (
          <input
            id={control.id}
            type="url"
            required
            value={props.fields.targetUrl}
            onInput={(event) => props.onChange({ targetUrl: event.currentTarget.value })}
          />
        )}
      </Field>
      <Field label={text('subject')} note={text('countOf', { count: props.fields.subject.length, limit: pitchLimits.subject })}>
        {(control) => (
          <input
            id={control.id}
            value={props.fields.subject}
            maxlength={pitchLimits.subject}
            placeholder={text('subjectExample')}
            aria-describedby={control.describedBy}
            onInput={(event) => props.onChange({ subject: event.currentTarget.value })}
          />
        )}
      </Field>
      <Field label={text('message')} note={text('countOf', { count: props.fields.body.length, limit: pitchLimits.body })}>
        {(control) => (
          <textarea
            id={control.id}
            class={styles.prose}
            rows={10}
            value={props.fields.body}
            maxlength={pitchLimits.body}
            placeholder={text('messageExample')}
            aria-describedby={control.describedBy}
            onInput={(event) => props.onChange({ body: event.currentTarget.value })}
          />
        )}
      </Field>
    </>
  );
}

function PageText(props: { pageText: string | null }) {
  return (
    <Show when={props.pageText !== null} fallback={<p class={own.quiet}>{text('pageUnread')}</p>}>
      <details class={own.page}>
        <summary>{text('pageAsRead')}</summary>
        <pre>{props.pageText}</pre>
      </details>
    </Show>
  );
}

function Version(props: { pitch: Pitch }) {
  const line = () =>
    text('version', { revision: props.pitch.revision, author: authorOf(props.pitch.origin), time: displayTime(props.pitch.updatedAt) });
  return (
    <Show when={props.pitch.subject || props.pitch.body}>
      <p class={styles.small}>{line()}</p>
    </Show>
  );
}

interface ApprovalProps {
  hint: string | undefined;
  blocked: boolean;
  working: boolean;
  busy: boolean;
  skipping: boolean;
  focusSkip: boolean;
  error: unknown;
  onApprove: () => void;
  onSkip: () => void;
}

function Approval(props: ApprovalProps) {
  return (
    <div class={own.section}>
      <div class={styles.actions}>
        <button type="button" class="primary" disabled={props.blocked || props.busy} onClick={() => props.onApprove()}>
          {props.working ? text('approving') : text('approvePitch')}
        </button>
        <Show when={!props.skipping}>
          <button
            type="button"
            class="text-button"
            ref={focusWhenShown(() => props.focusSkip)}
            disabled={props.busy}
            onClick={() => props.onSkip()}
          >
            {text('skip')}
          </button>
        </Show>
      </div>
      <Show when={props.hint}>{(hint) => <p class={own.quiet}>{hint()}</p>}</Show>
      <ErrorMessage error={props.error} />
    </div>
  );
}

interface PitchDraftProps {
  project: string;
  base: string;
  pitch: PitchDetail;
  /** Someone changed the pitch while it was open here, so the edits of this person were not saved. */
  stale: boolean;
  /** Where the focus goes: a change draws the editor again, and the button that made it is gone. */
  landing: Landing | undefined;
  onSaved: () => void;
  onStale: () => void;
  onReload: () => void;
  onChanged: Changed;
}

/** The fields hold one version of the pitch. Another version is another text to read, so its editor starts again. */
export function PitchDraft(props: PitchDraftProps) {
  const pitches = usePitches(() => props.project);
  const [fields, setFields] = createSignal<PitchFields>(untrack(() => fieldsOf(props.pitch)));
  const [skipping, setSkipping] = createSignal(false);
  const [cancelled, setCancelled] = createSignal(false);
  const path = () => pitchPath(props.project, props.pitch.id);
  const changes = () => pitchChanges(props.pitch, fields());
  const unsaved = () => hasChanges(changes());
  function changed(saved: Pitch, landing?: Landing) {
    pitches.keep(saved);
    return props.onChanged(saved, landing);
  }
  const save = mutation({
    run: ({ change }: { change: PitchChanges; landing: Landing }) =>
      updatePitch({ path: path(), body: { revision: props.pitch.revision, ...change } }),
    onDone: (saved, { landing }) => {
      props.onSaved();
      return changed(saved, landing);
    },
    onFailed: (failure) => {
      if (failure instanceof ApiError && failure.status === refusedAsChanged) props.onStale();
    },
  });
  const approve = mutation({
    run: () => approvePitch({ path: path(), body: { contentHash: props.pitch.contentHash } }),
    onDone: (approved) => changed(approved, 'sending'),
    onFailed: () => props.onReload(),
  });
  const skip = mutation({
    run: (reason: string) => skipPitch({ path: path(), body: { reason } }),
    onDone: (skipped) => changed(skipped),
  });
  const isWriting = () => isBeingWritten(props.pitch.writing);
  const busy = () => save.working() || approve.working() || skip.working() || isWriting();
  function submit(event: SubmitEvent) {
    event.preventDefault();
    if (unsaved()) save.start({ change: changes(), landing: 'checks' });
  }
  function openSkip() {
    setCancelled(false);
    setSkipping(true);
  }
  function cancelSkip() {
    setCancelled(true);
    setSkipping(false);
  }
  const change: ChangeField = (part) => setFields((current) => ({ ...current, ...part }));
  return (
    <div class={own.editor}>
      <Contacts
        project={props.project}
        prospect={props.pitch.prospectId}
        recipient={props.pitch.recipient}
        disabled={busy()}
        focus={props.landing === 'contacts'}
        onUse={(recipient) => save.start({ change: { ...changes(), recipient }, landing: 'contacts' })}
      />
      <form class={own.section} onSubmit={submit}>
        <div>
          <h3>{text('thePitch')}</h3>
          <Version pitch={props.pitch} />
          <Show when={props.pitch.siteWrittenAt}>{(at) => <p>{text('wroteToSite', { day: dayOf(at()) })}</p>}</Show>
        </div>
        <fieldset class={own.fields} disabled={isWriting()}>
          <Recipient fields={fields()} onChange={change} />
          <Words fields={fields()} onChange={change} />
        </fieldset>
        <Footer footer={props.pitch.footer} />
        <p class={own.quiet}>{text('writingNote')}</p>
        <Notice words={props.stale ? text('pitchChanged') : undefined} />
        <ErrorMessage error={props.stale ? undefined : save.error()} />
        <div class={styles.actions}>
          <button type="submit" class="quiet" disabled={!unsaved() || busy()}>
            {save.working() ? text('saving') : text('savePitch')}
          </button>
          <Show when={props.pitch.approved && unsaved()}>
            <span class={styles.small}>{text('dropsApproval')}</span>
          </Show>
        </div>
      </form>
      <div class={own.section}>
        <h3 ref={focusWhenShown(() => props.landing === 'checks')} tabindex={-1}>
          {text('checks')}
        </h3>
        <Checks checks={props.pitch.checks} />
        <Show when={unsaved()}>
          <p class={own.quiet}>{text('saveToCheck')}</p>
        </Show>
      </div>
      <Show
        when={props.pitch.approved}
        fallback={
          <>
            <WriteForMe project={props.project} base={props.base} pitch={props.pitch} disabled={busy() || unsaved()} />
            <Approval
              hint={approveHint(props.pitch, unsaved())}
              blocked={unsaved() || blockingChecks(props.pitch.checks).length > 0}
              working={approve.working()}
              busy={busy()}
              skipping={skipping()}
              focusSkip={cancelled()}
              error={approve.error()}
              onApprove={() => approve.start()}
              onSkip={openSkip}
            />
          </>
        }
      >
        <Handoff
          project={props.project}
          pitch={props.pitch}
          skipping={skipping()}
          focusSkip={cancelled()}
          focus={props.landing === 'sending'}
          onSkip={openSkip}
          onChanged={changed}
        />
      </Show>
      <Show when={skipping()}>
        <div class={own.section}>
          <SkipForm
            example={text('whySkipPitchExample')}
            label={text('skipPitch')}
            working={skip.working()}
            onSkip={(reason) => skip.start(reason)}
            onCancel={cancelSkip}
          />
          <ErrorMessage error={skip.error()} />
        </div>
      </Show>
      <PageText pageText={props.pitch.pageText} />
    </div>
  );
}

/** A pitch that is still open, for somebody who may only read it: whom it is for, its words and what the checks found. */
export function PitchToRead(props: { project: string; pitch: PitchDetail }) {
  return (
    <div class={own.editor}>
      <Contacts
        project={props.project}
        prospect={props.pitch.prospectId}
        recipient={props.pitch.recipient}
        disabled={true}
        focus={false}
        onUse={() => {}}
      />
      <div class={own.section}>
        <div>
          <h3>{text('thePitch')}</h3>
          <Version pitch={props.pitch} />
        </div>
        <Letter to={props.pitch.recipient ?? text('noAddressToSend')} subject={props.pitch.subject} body={props.pitch.body} />
        <Footer footer={props.pitch.footer} />
      </div>
      <div class={own.section}>
        <h3>{text('checks')}</h3>
        <Checks checks={props.pitch.checks} />
      </div>
      <PageText pageText={props.pitch.pageText} />
    </div>
  );
}

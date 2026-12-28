// SPDX-License-Identifier: Apache-2.0
// One press release opened in the list: its fields, the checks an editor would make, the approval of its exact text and
// the text itself to copy or download.
import { ForEditors } from '@ever-pinler/contract-feature/view';
import { CopyButton, downloadFile, ErrorMessage } from '@ever-pinler/kit-ui';
import { ApiError } from '@ever-pinler/runtime-api-client';
import {
  approvePressRelease,
  archivePressRelease,
  exportPressRelease,
  getPressRelease,
  type PressQuote,
  type PressRelease,
  type PressReleaseCheck,
  restorePressRelease,
  updatePressRelease,
} from '@ever-pinler/runtime-api-client/api';
import { mutation, query, useCache } from '@ever-pinler/runtime-data';
import { createSignal, For, Show, untrack } from 'solid-js';
import { keyOf } from './parts.tsx';
import { ReleaseDistribution } from './press-distribution.tsx';
import {
  bodyWords,
  changedQuote,
  emptyQuote,
  fieldsOf,
  formatOf,
  kindOf,
  type PressChanges,
  type PressFields,
  type PressFormat,
  pressApproveHint,
  pressChanges,
  pressFile,
  pressFormatLabel,
  pressFormats,
  pressKindLabel,
  pressKinds,
  pressLimits,
} from './press-labels.ts';
import styles from './press.module.css';
import submissions from './submissions.module.css';
import { text } from './texts/texts.ts';

type OnChanged = (release: PressRelease) => unknown;

/** Everything the press page read for a project. */
export const pressKey = (project: string) => keyOf(project, 'press');

const releasePath = (project: string, release: string) => ({ id: project, releaseId: release });

function Checks(props: { checks: readonly PressReleaseCheck[] }) {
  return (
    <Show when={props.checks.length > 0} fallback={<p class="muted">{text('allChecksPass')}</p>}>
      <ul class={submissions.reasons}>
        <For each={props.checks}>
          {(check) => (
            <Show when={check.severity === 'blocking'} fallback={<li>{text('worthALook', { message: check.message })}</li>}>
              <li class={styles.blocking}>{text('toFixCheck', { message: check.message })}</li>
            </Show>
          )}
        </For>
      </ul>
    </Show>
  );
}

function ReleaseText(props: { project: string; release: PressRelease }) {
  const [format, setFormat] = createSignal<PressFormat>('text');
  const exported = query(() => ({
    key: [...pressKey(props.project), 'export', props.release.id, props.release.contentHash, format()],
    read: (signal) =>
      exportPressRelease({ path: releasePath(props.project, props.release.id), query: { format: format() }, signal }),
    keepPrevious: true,
  }));
  function download(content: string) {
    const file = pressFile(props.release, format());
    downloadFile(file.name, content, file.mediaType);
  }
  // Copy and download wait for the text of the chosen format, so they never hand out the one before.
  const current = () => (exported.previous() ? undefined : exported.data());
  return (
    <div class={styles.section}>
      <h4>{text('asItReads')}</h4>
      <p class="muted">{props.release.approved ? text('approvedNote') : text('draftNote')}</p>
      <div class={styles.inline}>
        <label class={styles.format}>
          {text('format')}
          <select value={format()} onChange={(event) => setFormat(formatOf(event.currentTarget.value))}>
            <For each={pressFormats}>{(value) => <option value={value}>{pressFormatLabel(value)}</option>}</For>
          </select>
        </label>
        <Show when={current()} keyed>
          {(found) => (
            <div class={styles.copy}>
              <CopyButton label={text('copy')} text={found.content} />
              <button type="button" class="text-button" onClick={() => download(found.content)}>
                {text('download')}
              </button>
            </div>
          )}
        </Show>
      </div>
      <ErrorMessage error={exported.error()} />
      <Show when={exported.loading()}>
        <p role="status">{text('readingRelease')}</p>
      </Show>
      <Show when={exported.data()}>{(found) => <pre class={styles.text}>{found().content}</pre>}</Show>
    </div>
  );
}

function Quotes(props: { quotes: readonly PressQuote[]; onChange: (quotes: PressQuote[]) => void }) {
  function edit(index: number, change: Partial<PressQuote>) {
    props.onChange(props.quotes.map((quote, at) => (at === index ? changedQuote(quote, change) : quote)));
  }
  return (
    <div class={styles.quotes}>
      <h5>{text('quotes')}</h5>
      <For each={props.quotes} keyed={false}>
        {(quote, index) => (
          <fieldset class={styles.quote}>
            <legend>{text('quoteNumber', { number: index + 1 })}</legend>
            <label class={styles.field}>
              {text('theirWords')}
              <textarea
                class={styles.prose}
                rows={3}
                value={quote().text}
                maxlength={pressLimits.quoteText}
                onInput={(event) => edit(index, { text: event.currentTarget.value })}
              />
            </label>
            <div class="form-row">
              <label>
                {text('speaker')}
                <input
                  value={quote().speaker}
                  maxlength={pressLimits.speaker}
                  placeholder={text('speakerExample')}
                  onInput={(event) => edit(index, { speaker: event.currentTarget.value })}
                />
              </label>
              <label>
                {text('role')}
                <input
                  value={quote().role}
                  maxlength={pressLimits.role}
                  placeholder={text('roleExample')}
                  onInput={(event) => edit(index, { role: event.currentTarget.value })}
                />
              </label>
            </div>
            <label class="check">
              <input type="checkbox" checked={quote().confirmed} onChange={(event) => edit(index, { confirmed: event.currentTarget.checked })} />
              {text('speakerAgreed')}
            </label>
            <div>
              <button type="button" class="text-button" onClick={() => props.onChange(props.quotes.filter((_, at) => at !== index))}>
                {text('removeQuote', { number: index + 1 })}
              </button>
            </div>
          </fieldset>
        )}
      </For>
      <Show when={props.quotes.length < pressLimits.quotes}>
        <div>
          <button type="button" onClick={() => props.onChange([...props.quotes, emptyQuote])}>
            {text('addQuote')}
          </button>
        </div>
      </Show>
    </div>
  );
}

/** A label whose words carry a note at the end of the line, such as a count. */
function Labelled(props: { words: string; note: string }) {
  return (
    <span class={styles.label}>
      {props.words}
      <span class={styles.count}>{props.note}</span>
    </span>
  );
}

function Optional(props: { words: string; note: string }) {
  return (
    <span>
      {props.words} <span class="optional">{props.note}</span>
    </span>
  );
}

interface DraftProps {
  project: string;
  release: PressRelease;
  stale: boolean;
  onStale: () => void;
  onChanged: OnChanged;
}

function ReleaseFields(props: { fields: PressFields; onChange: (changed: Partial<PressFields>) => void }) {
  const fields = () => props.fields;
  return (
    <>
      <div class="form-row">
        <label>
          {text('whatYouAnnounce')}
          <select value={fields().kind} onChange={(event) => props.onChange({ kind: kindOf(event.currentTarget.value) })}>
            <For each={pressKinds}>{(kind) => <option value={kind}>{pressKindLabel(kind)}</option>}</For>
          </select>
        </label>
        <label>
          {text('city')}
          <input
            value={fields().city}
            maxlength={pressLimits.city}
            placeholder={text('cityExample')}
            onInput={(event) => props.onChange({ city: event.currentTarget.value })}
          />
        </label>
        <label>
          {text('releaseDate')}
          <input type="date" value={fields().releaseDate} onInput={(event) => props.onChange({ releaseDate: event.currentTarget.value })} />
        </label>
      </div>
      <label class={styles.field}>
        <Labelled words={text('headline')} note={text('charactersOf', { count: fields().headline.length, limit: pressLimits.headline })} />
        <input
          value={fields().headline}
          maxlength={pressLimits.headline}
          placeholder={text('headlineExample')}
          onInput={(event) => props.onChange({ headline: event.currentTarget.value })}
        />
      </label>
      <label class={styles.field}>
        <Optional words={text('subheading')} note={text('optionalNote')} />
        <input
          value={fields().subheading}
          maxlength={pressLimits.subheading}
          onInput={(event) => props.onChange({ subheading: event.currentTarget.value })}
        />
      </label>
      <label class={styles.field}>
        <Labelled words={text('bodyText')} note={bodyWords(fields().body)} />
        <textarea
          class={styles.prose}
          rows={12}
          value={fields().body}
          maxlength={pressLimits.body}
          placeholder={text('bodyExample')}
          onInput={(event) => props.onChange({ body: event.currentTarget.value })}
        />
      </label>
      <Quotes quotes={fields().quotes} onChange={(quotes) => props.onChange({ quotes })} />
      <label class={styles.field}>
        {text('about')}
        <textarea
          class={styles.prose}
          rows={4}
          value={fields().about}
          maxlength={pressLimits.about}
          onInput={(event) => props.onChange({ about: event.currentTarget.value })}
        />
      </label>
      <div class="form-row">
        <label>
          {text('pressContact')}
          <input
            value={fields().contactName}
            maxlength={pressLimits.contactName}
            placeholder={text('contactExample')}
            onInput={(event) => props.onChange({ contactName: event.currentTarget.value })}
          />
        </label>
        <label>
          {text('contactEmail')}
          <input
            type="email"
            value={fields().contactEmail}
            placeholder={text('contactEmailExample')}
            onInput={(event) => props.onChange({ contactEmail: event.currentTarget.value })}
          />
        </label>
      </div>
      <label class={styles.field}>
        <Optional words={text('evidence')} note={text('evidenceNote')} />
        <textarea
          rows={2}
          value={fields().evidence}
          placeholder={text('evidenceExample')}
          onInput={(event) => props.onChange({ evidence: event.currentTarget.value })}
        />
      </label>
    </>
  );
}

function ReleaseDraft(props: DraftProps) {
  // The fields start from the revision this draft was made for; a new revision makes a new draft.
  const [fields, setFields] = createSignal<PressFields>(untrack(() => fieldsOf(props.release)));
  const path = () => releasePath(props.project, props.release.id);
  const changes = () => pressChanges(props.release, fields());
  const unsaved = () => Object.keys(changes()).length > 0;
  const save = mutation({
    run: (change: PressChanges) => updatePressRelease({ path: path(), body: { revision: props.release.revision, ...change } }),
    onDone: (saved) => props.onChanged(saved),
    onFailed: (failure) => {
      if (failure instanceof ApiError && failure.status === 409) props.onStale();
    },
  });
  const approve = mutation({
    run: () => approvePressRelease({ path: path(), body: { contentHash: props.release.contentHash } }),
    onDone: (approved) => props.onChanged(approved),
  });
  const archive = mutation({ run: () => archivePressRelease({ path: path() }), onDone: (archived) => props.onChanged(archived) });
  const busy = () => save.working() || approve.working() || archive.working();
  const blocked = () => props.release.checks.some((check) => check.severity === 'blocking');
  const hint = () => pressApproveHint(props.release, unsaved());
  return (
    <>
      <ForEditors>
        <form
          class={styles.section}
          onSubmit={(event) => {
            event.preventDefault();
            if (unsaved()) save.start(changes());
          }}
        >
          <h4>{text('theAnnouncement')}</h4>
          <ReleaseFields fields={fields()} onChange={(changed) => setFields({ ...fields(), ...changed })} />
          <Show when={props.stale} fallback={<ErrorMessage error={save.error()} />}>
            <p class="notice" role="status">
              {text('staleRelease')}
            </p>
          </Show>
          <div class={submissions.actions}>
            <button type="submit" class="quiet" disabled={!unsaved() || busy()}>
              {save.working() ? text('saving') : text('saveRelease')}
            </button>
            <Show when={props.release.approved && unsaved()}>
              <span class="muted">{text('dropsApproval')}</span>
            </Show>
          </div>
        </form>
      </ForEditors>
      <div class={styles.section}>
        <h4>{text('checks')}</h4>
        <Checks checks={props.release.checks} />
        <Show when={unsaved()}>
          <p class="muted">{text('saveToCheck')}</p>
        </Show>
      </div>
      <ReleaseText project={props.project} release={props.release} />
      <Show when={props.release.approved}>
        <ReleaseDistribution project={props.project} releaseId={props.release.id} />
      </Show>
      <ForEditors>
        <div class={styles.section}>
          <div class={submissions.actions}>
            <Show when={!props.release.approved}>
              <button type="button" class="primary" disabled={unsaved() || blocked() || busy()} onClick={() => approve.start()}>
                {approve.working() ? text('approving') : text('approveRelease')}
              </button>
            </Show>
            <button type="button" class="text-button" disabled={busy() || unsaved()} onClick={() => archive.start()}>
              {text('archive')}
            </button>
          </div>
          <Show when={!props.release.approved && hint()}>{(line) => <p class="muted">{line()}</p>}</Show>
          <ErrorMessage error={approve.error() ?? archive.error()} />
        </div>
      </ForEditors>
    </>
  );
}

function ArchivedRelease(props: { project: string; release: PressRelease; onChanged: OnChanged }) {
  const restore = mutation({
    run: () => restorePressRelease({ path: releasePath(props.project, props.release.id) }),
    onDone: (restored) => props.onChanged(restored),
  });
  return (
    <div class={styles.editor}>
      <p class="muted">{text('archivedNote')}</p>
      <ForEditors>
        <div class={submissions.actions}>
          <button type="button" class="quiet" disabled={restore.working()} onClick={() => restore.start()}>
            {text('restore')}
          </button>
        </div>
      </ForEditors>
      <ErrorMessage error={restore.error()} />
      <ReleaseText project={props.project} release={props.release} />
    </div>
  );
}

/** The release behind a row of the list, read on its own so it is the newest revision. */
export function ReleaseEditor(props: { project: string; releaseId: string; onChanged: OnChanged }) {
  const cache = useCache();
  const [stale, setStale] = createSignal(false);
  const key = () => [...pressKey(props.project), 'release', props.releaseId];
  const detail = query(() => ({
    key: key(),
    read: (signal) => getPressRelease({ path: releasePath(props.project, props.releaseId), signal }),
  }));
  function changed(saved: PressRelease) {
    cache.write(key(), saved);
    setStale(false);
    return props.onChanged(saved);
  }
  // Someone saved meanwhile: the newest version replaces the fields, and a notice asks to edit again.
  function readNewest() {
    setStale(true);
    detail.readAgain();
  }
  return (
    <>
      <Show when={detail.loading()}>
        <p role="status">{text('loadingRelease')}</p>
      </Show>
      <Show when={detail.data()} fallback={<ErrorMessage error={detail.error()} />}>
        {(release) => (
          <Show
            when={release().state !== 'archived'}
            fallback={<ArchivedRelease project={props.project} release={release()} onChanged={changed} />}
          >
            <div class={styles.editor}>
              <Show when={`revision ${release().revision}`} keyed>
                {(_revision) => (
                  <ReleaseDraft project={props.project} release={release()} stale={stale()} onStale={readNewest} onChanged={changed} />
                )}
              </Show>
            </div>
          </Show>
        )}
      </Show>
    </>
  );
}

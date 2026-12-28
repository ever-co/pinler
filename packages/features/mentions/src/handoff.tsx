// SPDX-License-Identifier: Apache-2.0
// The approved text on its way out. Pinler sends nothing: the person sends it and says how.
import { CopyButton, ErrorMessage, Field, LoadingRows, NativeSelect } from '@ever-pinler/kit-ui';
import { getPitchHandoff, type Pitch, type PitchHandoff, type PitchSendRoute, recordPitchSent } from '@ever-pinler/runtime-api-client/api';
import { mutation, query } from '@ever-pinler/runtime-data';
import { displayTime } from '@ever-pinler/runtime-strings';
import { createSignal, Show } from 'solid-js';
import { focusWhenShown } from './focus.ts';
import { keys } from './keys.ts';
import styles from './mentions.module.css';
import { type Changed, Letter, pitchPath } from './pitch-parts.tsx';
import { copyText, handoffLine, pitchLimits, sendRouteLabel, sendRouteOf, sendRoutes, sentInput } from './pitches.ts';
import own from './pitches.module.css';
import { text } from './texts/texts.ts';

/** The text that was approved, or that went out. */
export const readHandoff = (project: () => string, pitch: () => Pitch) =>
  query(() => ({
    key: keys.handoff(project(), pitch().id, pitch().contentHash),
    read: (signal) => getPitchHandoff({ path: pitchPath(project(), pitch().id), signal }),
  }));

export function HandoffLetter(props: { handoff: PitchHandoff }) {
  return <Letter to={props.handoff.to ?? text('noAddressToSend')} subject={props.handoff.subject} body={props.handoff.text} />;
}

/** Only an address for a mail app opens one; anything else is left out. */
const mailAddress = ({ mailto }: PitchHandoff) => (mailto?.startsWith('mailto:') ? mailto : undefined);

interface HandoffProps {
  project: string;
  pitch: Pitch;
  skipping: boolean;
  /** The person asked to skip and changed their mind, so the button that asked gets the focus back. */
  focusSkip: boolean;
  /** The pitch was just approved, and the button that approved it is gone. */
  focus: boolean;
  onSkip: () => void;
  onChanged: Changed;
}

interface SentFormProps {
  project: string;
  handoff: PitchHandoff;
  route: PitchSendRoute;
  onRoute: (route: PitchSendRoute) => void;
  onChanged: Changed;
}

function SentForm(props: SentFormProps) {
  const [note, setNote] = createSignal('');
  const sent = mutation({
    run: () => recordPitchSent({ path: pitchPath(props.project, props.handoff.pitchId), body: sentInput(props.handoff, props.route, note()) }),
    onDone: (pitch) => props.onChanged(pitch),
  });
  function submit(event: SubmitEvent) {
    event.preventDefault();
    sent.start();
  }
  return (
    <>
      <form class={styles.inline} onSubmit={submit}>
        <Field label={text('howSent')}>
          {(control) => (
            <NativeSelect
              id={control.id}
              value={props.route}
              choices={sendRoutes.map((route) => ({ value: route, label: sendRouteLabel(route) }))}
              onPick={(value) => props.onRoute(sendRouteOf(value))}
            />
          )}
        </Field>
        <Field label={text('note')}>
          {(control) => (
            <input
              id={control.id}
              value={note()}
              maxlength={pitchLimits.note}
              placeholder={text('noteExample')}
              onInput={(event) => setNote(event.currentTarget.value)}
            />
          )}
        </Field>
        <button type="submit" disabled={sent.working()}>
          {sent.working() ? text('saving') : text('markSent')}
        </button>
      </form>
      <ErrorMessage error={sent.error()} />
    </>
  );
}

function HandoffText(props: HandoffProps & { handoff: PitchHandoff }) {
  const [picked, setPicked] = createSignal<PitchSendRoute>();
  const mailto = () => mailAddress(props.handoff);
  const route = () => picked() ?? (mailto() ? 'mail-app' : 'copy');
  return (
    <>
      <HandoffLetter handoff={props.handoff} />
      <Show when={handoffLine(props.handoff)}>{(line) => <p class={own.quiet}>{line()}</p>}</Show>
      <div class={styles.actions}>
        <Show when={mailto()}>
          {(address) => (
            <a class="button-link primary" href={address()} onClick={() => setPicked('mail-app')}>
              {text('openInMail')}
            </a>
          )}
        </Show>
        <CopyButton label={text('copyPitch')} text={copyText(props.handoff)} />
      </div>
      <SentForm project={props.project} handoff={props.handoff} route={route()} onRoute={setPicked} onChanged={props.onChanged} />
      <Show when={!props.skipping}>
        <div class={styles.actions}>
          <button type="button" class="text-button" ref={focusWhenShown(() => props.focusSkip)} onClick={() => props.onSkip()}>
            {text('skipInstead')}
          </button>
        </div>
      </Show>
    </>
  );
}

export function Handoff(props: HandoffProps) {
  const handoff = readHandoff(
    () => props.project,
    () => props.pitch,
  );
  return (
    <div class={own.section}>
      <h3 ref={focusWhenShown(() => props.focus)} tabindex={-1}>
        {text('sendYourself')}
      </h3>
      <p class={own.quiet}>{text('approvedNote', { time: displayTime(props.pitch.approvedAt) })}</p>
      <ErrorMessage error={handoff.error()} />
      <Show when={handoff.loading()}>
        <LoadingRows label={text('loadingApproved')} rows={3} />
      </Show>
      <Show when={handoff.data()}>{(read) => <HandoffText {...props} handoff={read()} />}</Show>
    </div>
  );
}

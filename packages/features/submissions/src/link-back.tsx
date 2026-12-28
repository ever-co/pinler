// SPDX-License-Identifier: Apache-2.0
/** The badge or link back the destination of an entry wants on the product's own site: what the last reading of the
 * page showed, and a form to read it again. */
import { ForEditors } from '@ever-pinler/contract-feature/view';
import { ErrorMessage } from '@ever-pinler/kit-ui';
import { checkSubmissionLinkBack, type DestinationSummary, type SubmissionDetail } from '@ever-pinler/runtime-api-client/api';
import { mutation } from '@ever-pinler/runtime-data';
import { createSignal, Show } from 'solid-js';
import { displayDate } from './labels.ts';
import { latestLinkBack, linkBackSaid, unreadNow, wantsLinkBack } from './link-back-labels.ts';
import { OutLink, readProfile, Sentence } from './parts.tsx';
import styles from './submissions.module.css';
import { readDestination } from './terms.tsx';
import { text } from './texts/texts.ts';

interface LinkBackProps {
  project: string;
  item: SubmissionDetail;
  destination: Pick<DestinationSummary, 'id' | 'name'>;
  onChanged: () => Promise<void>;
}

/** The entries that ended, so nothing has to stay on the page for them. */
const ended: readonly SubmissionDetail['state'][] = ['declined', 'skipped', 'withdrawn'];

export function LinkBack(props: LinkBackProps) {
  const found = readDestination(() => props.destination.id);
  const profile = readProfile(() => props.project);
  const wanted = () => wantsLinkBack(found.data()?.terms, props.item.plan);
  const isShown = () => wanted() && !ended.includes(props.item.state);
  const latest = () => latestLinkBack(props.item.events);
  const check = mutation({
    run: (url: string) =>
      checkSubmissionLinkBack({ path: { id: props.project, submissionId: props.item.id }, body: url ? { url } : {} }),
    onDone: () => props.onChanged(),
  });
  // What the person typed stays while the profile or the entry is read again.
  const [typed, setTyped] = createSignal<string>();
  const page = () => typed() ?? latest()?.url ?? profile.data()?.websiteUrl ?? '';
  return (
    <Show when={isShown()}>
      <div>
        <h4>{text('linkBackTitle', { destination: props.destination.name })}</h4>
        <div class={styles.followed}>
          <Show when={latest()} fallback={<p class={styles.muted}>{text('linkBackNote')}</p>}>
            {(reading) => (
              <p role="status">
                <Sentence
                  words={(link) =>
                    linkBackSaid(reading().state, { page: link, destination: props.destination.name, day: displayDate(reading().since) })
                  }
                >
                  <OutLink href={reading().url}>{reading().url}</OutLink>
                </Sentence>
              </p>
            )}
          </Show>
          <Show when={unreadNow(check.answer(), latest())}>
            {(url) => (
              <p role="status">
                <Sentence words={(link) => text('linkBackUnreadNow', { page: link })}>
                  <OutLink href={url()}>{url()}</OutLink>
                </Sentence>
              </p>
            )}
          </Show>
          <ForEditors>
            <form
              class={styles.record}
              onSubmit={(event) => {
                event.preventDefault();
                check.start(page().trim());
              }}
            >
              <label>
                {text('linkBackPage')}
                <input
                  type="url"
                  pattern="https://.*"
                  maxlength={2000}
                  value={page()}
                  onInput={(event) => setTyped(event.currentTarget.value)}
                  placeholder={text('addressExample')}
                />
              </label>
              <button type="submit" disabled={check.working()}>
                {check.working() ? text('linkBackChecking') : text('linkBackCheck')}
              </button>
            </form>
          </ForEditors>
          <ErrorMessage error={check.error()} />
        </div>
      </div>
    </Show>
  );
}

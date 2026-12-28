// SPDX-License-Identifier: Apache-2.0
/** The offer of a connected writing model to write the summary of an entry. What it writes lands in the field of the
 * rewrite form; nothing is saved until the person uses it. */
import { sharedKeys } from '@ever-pinler/contract-feature';
import { useFrame } from '@ever-pinler/contract-feature/view';
import { ErrorMessage, Link } from '@ever-pinler/kit-ui';
import {
  type ConnectionsProvider,
  listProviders,
  type SubmissionDetail,
  suggestSubmissionSummary,
} from '@ever-pinler/runtime-api-client/api';
import { mutation, query } from '@ever-pinler/runtime-data';
import { createSignal, For, Show } from 'solid-js';
import { writtenSummaryNote } from './labels.ts';
import { Sentence } from './parts.tsx';
import styles from './submissions.module.css';
import { text } from './texts/texts.ts';

const providersPage = '/providers';

/** The writing models with everything they need, in the order of the providers page. */
export const writersOf = (providers: readonly ConnectionsProvider[] | undefined) =>
  providers?.filter((provider) => provider.kind === 'writing' && provider.configured) ?? [];

interface WriteSummaryProps {
  project: string;
  item: Pick<SubmissionDetail, 'id'>;
  onWritten: (entry: string) => void;
}

export function WriteSummary(props: WriteSummaryProps) {
  const frame = useFrame();
  const providers = query(() => ({ key: [sharedKeys.providers], read: (signal) => listProviders({ signal }) }));
  const writers = () => writersOf(providers.data());
  const [choice, setChoice] = createSignal('');
  const chosen = () => writers().find(({ id }) => id === choice()) ?? writers()[0];
  const write = mutation({
    run: (writer: ConnectionsProvider) =>
      suggestSubmissionSummary({ path: { id: props.project, submissionId: props.item.id }, body: { writerId: writer.id } }),
    onDone: ({ entry }) => props.onWritten(entry),
  });
  const note = () => {
    const suggestion = write.answer();
    const writer = write.input();
    return suggestion && writer ? writtenSummaryNote(writer.name, suggestion) : undefined;
  };
  const hasProvidersPage = () => frame.features().routes.some(({ entry }) => entry.path === providersPage);
  const asksToConnect = () => providers.succeeded() && !chosen() && hasProvidersPage();
  return (
    <div class={styles.writer}>
      <ErrorMessage error={write.error()} />
      <Show when={note()}>
        {(said) => (
          <p role="status" class={styles.muted}>
            {said()}
          </p>
        )}
      </Show>
      <Show when={chosen()}>
        {(writer) => (
          <div class={styles.actions}>
            <Show when={writers().length > 1}>
              <select aria-label={text('writingModel')} value={writer().id} onChange={(event) => setChoice(event.currentTarget.value)}>
                <For each={writers()}>{(one) => <option value={one.id}>{one.name}</option>}</For>
              </select>
            </Show>
            <button type="button" class="text-button" disabled={write.working()} onClick={() => write.start(writer())}>
              {write.working() ? text('writing') : text('writeWith', { writer: writer().name })}
            </button>
          </div>
        )}
      </Show>
      <Show when={asksToConnect()}>
        <p class={styles.muted}>
          <Sentence words={(link) => text('connectWriter', { link })}>
            <Link class="text-link" href={providersPage}>
              {text('connectWriterLink')}
            </Link>
          </Sentence>
        </p>
      </Show>
    </div>
  );
}

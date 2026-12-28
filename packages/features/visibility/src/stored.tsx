// SPDX-License-Identifier: Apache-2.0
import { allows, type SectionProps } from '@ever-pinler/contract-feature';
import { useFrame } from '@ever-pinler/contract-feature/view';
import { Dialog, downloadFile, ErrorMessage, Field, LoadingRows } from '@ever-pinler/kit-ui';
import { ApiError } from '@ever-pinler/runtime-api-client';
import { deleteVisibility, exportVisibilityAnswers, getVisibilityStatus, listVisibilityImports, type StatusView } from '@ever-pinler/runtime-api-client/api';
import { mutation, query, useCache } from '@ever-pinler/runtime-data';
import { createSignal, Show } from 'solid-js';
import { text } from './texts/texts.ts';
import styles from './visibility.module.css';

const numbers = new Intl.NumberFormat('en');
const lists = new Intl.ListFormat('en');
/** The answers a page of the export holds. */
const pageSize = 500;

/** "340 answers and 12 prompts". */
function counted(held: { answers: number; prompts: number }) {
  return text('heldCount', {
    answers: text('heldAnswers', { count: held.answers, number: numbers.format(held.answers) }),
    prompts: text('heldPrompts', { count: held.prompts, number: numbers.format(held.prompts) }),
  });
}

/** The export: read page by page and saved as one file, one answer a line. What the file holds is compared with the
 * answers that were counted, because a deletion or a new answer may come between two pages. */
function exportOf(of: { project: SectionProps['project']; answers: () => number }) {
  const [read, setRead] = createSignal(0);
  const [differs, setDiffers] = createSignal<string>();
  const save = mutation({
    run: async () => {
      setRead(0);
      setDiffers(undefined);
      const counted = of.answers();
      const lines: string[] = [];
      let cursor: string | undefined;
      do {
        const page = await exportVisibilityAnswers({ path: { id: of.project.id }, query: { cursor, limit: pageSize } });
        lines.push(...page.lines);
        setRead(lines.length);
        cursor = page.next ?? undefined;
      } while (cursor);
      return { lines, counted };
    },
    onDone: ({ lines, counted }) => {
      const day = new Date().toISOString().slice(0, 10);
      downloadFile(`answers-${of.project.domain}-${day}.jsonl`, `${lines.join('\n')}\n`, 'application/x-ndjson');
      if (lines.length !== counted) setDiffers(text('exportDiffers', { read: numbers.format(lines.length), answers: numbers.format(counted) }));
    },
  });
  const progress = () => text('exporting', { read: numbers.format(read()), answers: numbers.format(of.answers()) });
  return { save, progress, differs, answers: of.answers };
}

type AnswersFile = ReturnType<typeof exportOf>;

function ExportAnswers(props: { file: AnswersFile }) {
  return (
    <>
      <button type="button" class="quiet" disabled={props.file.save.working() || props.file.answers() === 0} onClick={() => props.file.save.start()}>
        {props.file.save.working() ? props.file.progress() : text('exportAnswers')}
      </button>
      <ErrorMessage error={props.file.save.error()} />
      <Show when={props.file.differs()}>{(words) => <p role="status">{words()}</p>}</Show>
    </>
  );
}

/** The sources whose answers the deletion takes too, by name. */
function ImportsThatGo(props: { project: string }) {
  const imports = query(() => ({
    key: ['visibility', 'imports', props.project],
    read: (signal) => listVisibilityImports({ path: { id: props.project }, signal }),
  }));
  const named = () => {
    const found = imports.data();
    const titleOf = (plugin: string) => found?.sources.find((source) => source.plugin === plugin)?.title ?? plugin;
    return (found?.imports ?? []).map((row) => text('importNamed', { project: row.sourceProject, source: titleOf(row.plugin) }));
  };
  return (
    <>
      <ErrorMessage error={imports.error()} />
      <Show when={named().length > 0}>
        <p>{text('deleteImports', { sources: lists.format(named()) })}</p>
      </Show>
    </>
  );
}

/** The deletion of all that is stored. It cannot be undone, so the person writes the domain of the project first. */
function DeleteStored(props: { project: SectionProps['project']; held: StatusView['held']; file: AnswersFile; onStarted: () => void }) {
  const [isAsking, setIsAsking] = createSignal(false);
  const remove = mutation({
    run: (form: HTMLFormElement) => {
      const confirm = String(new FormData(form).get('confirm') ?? '');
      return deleteVisibility({ path: { id: props.project.id }, query: { confirm } });
    },
    onDone: () => {
      setIsAsking(false);
      props.onStarted();
    },
  });
  const notConfirmed = () => {
    const error = remove.error();
    return error instanceof ApiError && error.code === 'not_confirmed' ? error.message : undefined;
  };
  function ask() {
    remove.reset();
    setIsAsking(true);
  }
  return (
    <>
      <button type="button" class="quiet" onClick={ask}>
        {text('deleteStored')}
      </button>
      <Dialog title={text('deleteTitle')} description={text('deleteNote', { held: counted(props.held) })} closeLabel={text('close')} open={isAsking()} onOpenChange={setIsAsking}>
        <form
          class={styles.form}
          onSubmit={(event) => {
            event.preventDefault();
            remove.start(event.currentTarget);
          }}
        >
          <ImportsThatGo project={props.project.id} />
          <p class={styles.muted}>{text('deleteStays')}</p>
          <div class={styles.exportFirst}>
            <ExportAnswers file={props.file} />
          </div>
          <Field label={text('deleteConfirm', { domain: props.project.domain })} problem={notConfirmed()}>
            {(control) => <input id={control.id} name="confirm" type="text" required autocomplete="off" spellcheck={false} aria-describedby={control.describedBy} aria-invalid={control.invalid} />}
          </Field>
          <ErrorMessage error={notConfirmed() ? null : remove.error()} />
          <div class={styles.buttons}>
            <button type="submit" class="primary" disabled={remove.working() || props.file.save.working()}>
              {remove.working() ? text('deleting') : text('deleteNow')}
            </button>
            <button type="button" onClick={() => setIsAsking(false)}>
              {text('keepStored')}
            </button>
          </div>
        </form>
      </Dialog>
    </>
  );
}

/** What the project keeps: how much, the file a person takes it out as, and its deletion, which runs for a while. */
export function Stored(props: { project: SectionProps['project'] }) {
  const cache = useCache();
  const status = query(() => ({
    key: ['visibility', 'status', props.project.id],
    read: (signal) => getVisibilityStatus({ path: { id: props.project.id }, signal }),
    poll: (data) => (data?.deletion ? 3000 : false),
  }));
  const frame = useFrame();
  const isOwner = () => allows({ role: 'owner' }, frame.viewer());
  const file = exportOf({ project: props.project, answers: () => status.data()?.held.answers ?? 0 });
  const isEmpty = (held: StatusView['held']) => held.answers === 0 && held.prompts === 0;
  return (
    <section class="panel" aria-labelledby="visibility-stored">
      <h2 id="visibility-stored" class={styles.heading}>
        {text('stored')}
      </h2>
      <ErrorMessage error={status.error()} />
      <Show when={status.data()} fallback={<LoadingRows label={text('storedLoading')} rows={2} />}>
        {(found) => (
          <div class={styles.tracking}>
            <Show
              when={found().deletion}
              fallback={
                <Show when={!isEmpty(found().held)} fallback={<p class={styles.muted}>{text('nothingStored')}</p>}>
                  <p>{text('storedLine', { held: counted(found().held) })}</p>
                  <p class={styles.hint}>{text('exportNote')}</p>
                  <div class={styles.buttons}>
                    <ExportAnswers file={file} />
                    <Show when={isOwner()}>
                      <DeleteStored project={props.project} held={found().held} file={file} onStarted={() => cache.invalidate(['visibility'])} />
                    </Show>
                  </div>
                  <Show when={!isOwner()}>
                    <p class={styles.muted}>{text('ownersDelete')}</p>
                  </Show>
                </Show>
              }
            >
              {(running) => <p role="status">{text('deletionRuns', { held: counted(running()) })}</p>}
            </Show>
          </div>
        )}
      </Show>
    </section>
  );
}

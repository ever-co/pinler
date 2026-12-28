// SPDX-License-Identifier: Apache-2.0
import { Dialog, ErrorMessage, Field } from '@ever-pinler/kit-ui';
import { type PasteReport, pasteVisibilityPrompts, type SkippedLine } from '@ever-pinler/runtime-api-client/api';
import { mutation } from '@ever-pinler/runtime-data';
import { createSignal, For, Show } from 'solid-js';
import { type Choices, defaultCountry, SharedFields, tagsOf } from './forms.tsx';
import { text } from './texts/texts.ts';
import styles from './visibility.module.css';

const numbers = new Intl.NumberFormat('en');

/** The most lines one paste takes, as the server holds it. */
const mostLines = 1000;

interface PasteProps extends Choices {
  projectId: string;
  onSaved: (report: PasteReport) => unknown;
  onClose: () => void;
}

/** Each line left out, by its number, with the server's sentence for why. */
function Skipped(props: { lines: readonly SkippedLine[] }) {
  return (
    <ol class={styles.skipped} aria-label={text('skippedList')}>
      <For each={props.lines}>
        {(line) => (
          <li>
            <span class={styles.lineNumber}>{text('line', { line: line.line })}</span>
            <span class={line.text ? styles.lineText : styles.lineEmpty}>{line.text || text('emptyLine')}</span>
            <span class={styles.lineWhy}>{line.sentence}</span>
          </li>
        )}
      </For>
    </ol>
  );
}

function Report(props: { report: PasteReport; onMore: () => void; onDone: () => void }) {
  const skipped = () => props.report.skipped.length;
  return (
    <section class={styles.report} aria-label={text('report')}>
      <p class={styles.reportCounts} role="status">
        <span>{text('savedCount', { number: numbers.format(props.report.saved) })}</span>
        <span>{text('skippedCount', { count: skipped(), number: numbers.format(skipped()) })}</span>
      </p>
      <Show when={skipped() > 0} fallback={<p class={styles.muted}>{text('nothingSkipped')}</p>}>
        <Skipped lines={props.report.skipped} />
      </Show>
      <div class={styles.buttons}>
        <button type="button" class="primary" onClick={() => props.onDone()}>
          {text('done')}
        </button>
        <button type="button" class="quiet" onClick={() => props.onMore()}>
          {text('pasteMore')}
        </button>
      </div>
    </section>
  );
}

/** Many prompts at once, one a line, then the report of what was saved and each line left out. */
export function PasteForm(props: PasteProps) {
  const [country, setCountry] = createSignal(defaultCountry(props.markets));
  const [persona, setPersona] = createSignal('');
  const paste = mutation({
    run: (form: HTMLFormElement) => {
      const fields = new FormData(form);
      const lines = String(fields.get('lines') ?? '');
      const tags = tagsOf(String(fields.get('tags') ?? ''));
      const body = { lines, country: country(), personaId: persona() || null, tags };
      return pasteVisibilityPrompts({ path: { id: props.projectId }, body });
    },
    onDone: (report) => props.onSaved(report),
  });
  function checkLines(event: Event & { currentTarget: HTMLTextAreaElement }) {
    const count = event.currentTarget.value.split('\n').length;
    event.currentTarget.setCustomValidity(count > mostLines ? text('linesHelp') : '');
  }
  return (
    <Dialog title={text('pasteTitle')} description={text('pasteNote')} closeLabel={text('close')} open onOpenChange={(open) => !open && props.onClose()}>
      <Show
        when={paste.answer()}
        fallback={
          <form
            class={styles.form}
            onSubmit={(event) => {
              event.preventDefault();
              paste.start(event.currentTarget);
            }}
          >
            <Field label={text('lines')} help={text('linesHelp')}>
              {(control) => (
                <textarea
                  id={control.id}
                  name="lines"
                  rows={12}
                  required
                  class={styles.lines}
                  aria-describedby={control.describedBy}
                  onInput={checkLines}
                />
              )}
            </Field>
            <SharedFields
              markets={props.markets}
              personas={props.personas}
              country={country()}
              persona={persona()}
              tags=""
              onCountry={setCountry}
              onPersona={setPersona}
            />
            <ErrorMessage error={paste.error()} />
            <div class={styles.buttons}>
              <button type="submit" class="primary" disabled={paste.working()}>
                {paste.working() ? text('saving') : text('savePasted')}
              </button>
              <button type="button" class="quiet" onClick={() => props.onClose()}>
                {text('cancel')}
              </button>
            </div>
          </form>
        }
      >
        {(report) => <Report report={report()} onMore={() => paste.reset()} onDone={() => props.onClose()} />}
      </Show>
    </Dialog>
  );
}

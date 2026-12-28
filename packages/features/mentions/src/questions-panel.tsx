// SPDX-License-Identifier: Apache-2.0
// The buyer questions of a project: the saved list with the routes that ask each question, and the form that changes it.
import { sharedKeys } from '@ever-pinler/contract-feature';
import { ForEditors } from '@ever-pinler/contract-feature/view';
import { ErrorMessage, LoadingRows, ProjectLink } from '@ever-pinler/kit-ui';
import { ApiError } from '@ever-pinler/runtime-api-client';
import { type BuyerQuestions, type ConnectionsProvider, saveBuyerQuestions } from '@ever-pinler/runtime-api-client/api';
import { mutation, type Query, useCache } from '@ever-pinler/runtime-data';
import { createSignal, For, Show, untrack } from 'solid-js';
import { focusWhenShown } from './focus.ts';
import { keys } from './keys.ts';
import { linesOf } from './lines.ts';
import styles from './mentions.module.css';
import { ListField, Notice, Problem } from './parts.tsx';
import { competitorsLine, listProblem, mentionLimits, pausedLine, removalLine, scheduledRemovals, withAdded } from './questions.ts';
import { Suggestions } from './suggestions.tsx';
import { text } from './texts/texts.ts';
import { routeLine } from './tracking.ts';

const refusedAsChanged = 409;

const NoQuestions = () => (
  <ForEditors first>
    <p class="muted">{text('noQuestions')}</p>
  </ForEditors>
);

function SavedQuestions(props: { saved: BuyerQuestions; providers: readonly ConnectionsProvider[] }) {
  const nameOf = (id: string) => props.providers.find((provider) => provider.id === id)?.name ?? id;
  return (
    <div class={styles.saved}>
      <Show when={props.saved.questions.length > 0} fallback={<NoQuestions />}>
        <ol class={styles.questions}>
          <For each={props.saved.questions}>
            {(item) => (
              <li>
                <span>{item.question}</span>
                <For
                  each={item.routes}
                  fallback={
                    <Show when={!props.saved.routesProblem}>
                      <span class={styles.small}>{text('notAsked')}</span>
                    </Show>
                  }
                >
                  {(route) => <span class={styles.small}>{routeLine(route, nameOf(route.providerId))}</span>}
                </For>
              </li>
            )}
          </For>
        </ol>
      </Show>
      <p class="muted">{competitorsLine(props.saved.competitors)}</p>
      <Notice words={props.saved.routesProblem} />
    </div>
  );
}

interface FormProps {
  project: string;
  saved: BuyerQuestions;
  /** Nothing was ever saved: the form cannot be left, and the page opens with it. */
  neverSaved: boolean;
  onEditing: (editing: boolean) => void;
  onPaused: (paused: number) => void;
}

function QuestionsForm(props: FormProps) {
  const cache = useCache();
  // What the form opened with. A list read again later changes nothing a person typed.
  const opened = untrack(() => props.saved);
  const [questionText, setQuestionText] = createSignal(opened.questions.map((item) => item.question).join('\n'));
  const [competitorText, setCompetitorText] = createSignal(opened.competitors.join('\n'));
  const [problem, setProblem] = createSignal<string>();
  // The revision the server refused as changed elsewhere. Once the list is read again, the typed text stays and the
  // next save goes against the revision just read.
  const [refused, setRefused] = createSignal<number>();
  const reread = () => refused() !== undefined && props.saved.revision !== refused();
  const questions = () => linesOf(questionText());
  const competitors = () => linesOf(competitorText());
  const removals = () => scheduledRemovals(props.saved, questions());
  const save = mutation({
    run: (revision: number) =>
      saveBuyerQuestions({ path: { id: props.project }, body: { revision, questions: questions(), competitors: competitors() } }),
    onDone: ({ paused, ...saved }) => {
      cache.write(keys.questions(props.project), saved);
      void cache.invalidate(keys.citedPages(props.project));
      if (paused > 0) void cache.invalidate([sharedKeys.schedules, props.project]);
      props.onPaused(paused);
      props.onEditing(false);
    },
    onFailed: (failure, revision) => {
      if (!(failure instanceof ApiError) || failure.status !== refusedAsChanged) return;
      setRefused(revision);
      // A first save that somebody else made meanwhile: the form stays open although a list is saved now.
      props.onEditing(true);
      void cache.invalidate(keys.questions(props.project));
    },
  });
  const failure = () => {
    const error = save.error();
    const isStale = error instanceof ApiError && error.status === refusedAsChanged;
    return isStale && reread() ? undefined : error;
  };
  function submit(event: SubmitEvent) {
    event.preventDefault();
    const found = listProblem(questions(), competitors());
    setProblem(found);
    if (!found) save.start(reread() ? props.saved.revision : opened.revision);
  }
  const focusFirst = focusWhenShown(() => !props.neverSaved);
  return (
    <form class={styles.form} onSubmit={submit}>
      <div class={styles.fields}>
        <ListField
          label={text('questionsField')}
          rows={8}
          value={questionText()}
          placeholder={text('questionsExample')}
          count={{ typed: questions().length, limit: mentionLimits.questions }}
          prose
          ref={focusFirst}
          onValue={setQuestionText}
        />
        <ListField
          label={text('competitorsField')}
          rows={8}
          value={competitorText()}
          placeholder={text('competitorsExample')}
          count={{ typed: competitors().length, limit: mentionLimits.competitors }}
          onValue={setCompetitorText}
        />
      </div>
      <p class={styles.help}>{text('leaveNameOut')}</p>
      <Suggestions project={props.project} questions={questions()} onAdd={(picked) => setQuestionText(withAdded(questions(), picked))} />
      <Notice words={removals() > 0 ? removalLine(removals()) : undefined} />
      <Problem words={problem()} />
      <Notice words={reread() ? text('questionsChanged') : undefined} />
      <ErrorMessage error={failure()} />
      <div class={styles.actions}>
        <button type="submit" class="primary" disabled={save.working()}>
          {save.working() ? text('saving') : text('saveQuestions')}
        </button>
        <Show when={!props.neverSaved}>
          <button type="button" class="quiet" onClick={() => props.onEditing(false)}>
            {text('cancel')}
          </button>
        </Show>
      </div>
    </form>
  );
}

function EditButton(props: { focused: boolean; onEdit: () => void }) {
  return (
    <button type="button" class="text-button" ref={focusWhenShown(() => props.focused)} onClick={() => props.onEdit()}>
      {text('editQuestions')}
    </button>
  );
}

interface QuestionsProps {
  project: string;
  base: string;
  questions: Query<BuyerQuestions>;
  providers: readonly ConnectionsProvider[];
  open: boolean;
  neverSaved: boolean;
  onEditing: (editing: boolean) => void;
}

export function Questions(props: QuestionsProps) {
  const [paused, setPaused] = createSignal(0);
  // The button takes the focus back when a form closes, and not when the page opens.
  const [wasOpen, setWasOpen] = createSignal(false);
  function change(editing: boolean) {
    setWasOpen(true);
    props.onEditing(editing);
  }
  function edit() {
    setPaused(0);
    change(true);
  }
  return (
    <section class="panel" aria-labelledby="buyer-questions-title">
      <div class="panel-title">
        <h2 id="buyer-questions-title">{text('questionsTitle')}</h2>
        <Show when={props.questions.data() && !props.open}>
          <ForEditors>
            <EditButton focused={wasOpen()} onEdit={edit} />
          </ForEditors>
        </Show>
      </div>
      <p class={styles.intro}>{text('questionsIntro')}</p>
      <ErrorMessage error={props.questions.error()} />
      <Show when={props.questions.loading()}>
        <LoadingRows label={text('loadingQuestions')} rows={3} />
      </Show>
      <Show when={!props.open && paused() > 0}>
        <p class="notice" role="status">
          {pausedLine(paused())}{' '}
          <ProjectLink base={props.base} route="schedules">
            {text('resume')}
          </ProjectLink>
        </p>
      </Show>
      <Show when={props.questions.data()}>
        {(saved) => (
          <Show when={props.open} fallback={<SavedQuestions saved={saved()} providers={props.providers} />}>
            <QuestionsForm project={props.project} saved={saved()} neverSaved={props.neverSaved} onEditing={change} onPaused={setPaused} />
          </Show>
        )}
      </Show>
    </section>
  );
}

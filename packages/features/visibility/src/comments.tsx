// SPDX-License-Identifier: Apache-2.0
import { Dialog, ErrorMessage, Field, Link, LoadingRows, NativeSelect } from '@ever-pinler/kit-ui';
import { addVisibilityComment, type CommentPersonView, type CommentSubject, type CommentView, changeVisibilityComment, listVisibilityComments, removeVisibilityComment } from '@ever-pinler/runtime-api-client/api';
import { mutation, query, useCache } from '@ever-pinler/runtime-data';
import { createSignal, For, Show } from 'solid-js';
import { text } from './texts/texts.ts';
import styles from './visibility.module.css';

const time = new Intl.DateTimeFormat('en', { dateStyle: 'medium', timeStyle: 'short' });
const day = new Intl.DateTimeFormat('en', { dateStyle: 'medium', timeZone: 'UTC' });
const nobody = '';
/** How many comments show at first, and how many more each time. The server gives at most 100 at once. */
const step = 5;
const most = 100;

type Subject = { kind: CommentSubject; id: string };

/** Who acts on a comment, until when, and whether it is done. */
function Task(props: { comment: CommentView }) {
  const name = () => props.comment.assignee?.name ?? text('formerMember');
  const due = () => (props.comment.dueOn ? day.format(new Date(`${props.comment.dueOn}T00:00:00Z`)) : undefined);
  const line = () => {
    if (props.comment.doneAt) return text('commentDone', { name: name(), date: day.format(new Date(props.comment.doneAt)) });
    const by = due();
    return by ? text('commentAskedBy', { name: name(), date: by }) : text('commentAsked', { name: name() });
  };
  return (
    <Show when={props.comment.assignee || props.comment.doneAt}>
      <p class={styles.hint}>{line()}</p>
    </Show>
  );
}

function RemoveComment(props: { project: string; comment: CommentView; onDone: () => void; onClose: () => void }) {
  const remove = mutation({ run: () => removeVisibilityComment({ path: { id: props.project, commentId: props.comment.id } }), onDone: () => props.onDone() });
  return (
    <Dialog title={text('removeComment')} description={text('removeCommentNote')} closeLabel={text('close')} open onOpenChange={(isOpen) => !isOpen && props.onClose()}>
      <form
        class={styles.form}
        onSubmit={(event) => {
          event.preventDefault();
          remove.start();
        }}
      >
        <ErrorMessage error={remove.error()} />
        <div class={styles.buttons}>
          <button type="submit" class="primary" disabled={remove.working()}>
            {remove.working() ? text('saving') : text('removeComment')}
          </button>
          <button type="button" class="quiet" onClick={() => props.onClose()}>
            {text('cancel')}
          </button>
        </div>
      </form>
    </Dialog>
  );
}

/** One comment. Without `about` it stands under what it is about. */
function Comment(props: { project: string; comment: CommentView; about?: string; onChanged: () => void }) {
  const [removing, setRemoving] = createSignal(false);
  const comment = () => props.comment;
  const author = () => {
    if (comment().byKey) return text('keyAuthor');
    return comment().author ? (comment().author?.name ?? text('formerMember')) : text('noAuthor');
  };
  const turn = mutation({
    run: () =>
      changeVisibilityComment({
        path: { id: props.project, commentId: comment().id },
        body: { body: comment().body, assigneeId: comment().assignee?.id ?? null, dueOn: comment().dueOn ?? null, done: !comment().doneAt },
      }),
    onDone: () => props.onChanged(),
  });
  return (
    <li class={styles.comment}>
      <p class={styles.commentHead}>
        <strong>{author()}</strong> <time datetime={comment().createdAt}>{time.format(new Date(comment().createdAt))}</time>
      </p>
      <Show when={props.about}>
        {(href) => (
          <Link class="text-link" href={href()}>
            {comment().question ?? text('goneSubject')}
          </Link>
        )}
      </Show>
      <p class={styles.commentBody}>{comment().body}</p>
      <Task comment={comment()} />
      <ErrorMessage error={turn.error()} />
      <Show when={comment().assignee || comment().removable}>
        <div class={styles.commentButtons}>
          <Show when={comment().assignee}>
            <button type="button" class="quiet" disabled={turn.working()} onClick={() => turn.start()}>
              {text(comment().doneAt ? 'openAgain' : 'markDone')}
            </button>
          </Show>
          <Show when={comment().removable}>
            <button type="button" class="quiet" onClick={() => setRemoving(true)}>
              {text('removeComment')}
            </button>
          </Show>
        </div>
      </Show>
      <Show when={removing()}>
        <RemoveComment
          project={props.project}
          comment={comment()}
          onClose={() => setRemoving(false)}
          onDone={() => {
            setRemoving(false);
            props.onChanged();
          }}
        />
      </Show>
    </li>
  );
}

/** A new comment. Where nobody else works in the workspace, it is a note and asks for nobody. */
function Write(props: { project: string; subject: Subject; members: readonly CommentPersonView[]; onDone: () => void }) {
  const [assignee, setAssignee] = createSignal(nobody);
  const people = () => (props.members.length > 1 ? props.members : []);
  const add = mutation({
    run: (form: HTMLFormElement) => {
      const written = new FormData(form);
      return addVisibilityComment({
        path: { id: props.project },
        body: {
          subjectKind: props.subject.kind,
          subjectId: props.subject.id,
          body: String(written.get('body') ?? ''),
          mentions: written.getAll('tell').map(String),
          assigneeId: assignee() || null,
          dueOn: String(written.get('due') ?? '') || null,
        },
      }).then(() => form.reset());
    },
    onDone: () => {
      setAssignee(nobody);
      props.onDone();
    },
  });
  return (
    <form
      class={styles.commentForm}
      onSubmit={(event) => {
        event.preventDefault();
        add.start(event.currentTarget);
      }}
    >
      <Field label={text('newComment')}>{(control) => <textarea id={control.id} name="body" rows="3" required maxlength="10000" />}</Field>
      <Show when={people().length > 0}>
        <div class={styles.commentAsk}>
          <Field label={text('commentAssignee')}>
            {(control) => (
              <NativeSelect
                id={control.id}
                value={assignee()}
                choices={[{ value: nobody, label: text('commentNobody') }, ...people().map((one) => ({ value: one.id, label: one.name ?? one.id }))]}
                onPick={setAssignee}
              />
            )}
          </Field>
          <Show when={assignee()}>
            <Field label={text('commentDue')}>{(control) => <input id={control.id} name="due" type="date" />}</Field>
          </Show>
        </div>
        <fieldset class={styles.commentTell}>
          <legend>{text('commentTell')}</legend>
          <For each={people().filter((one) => one.id !== assignee())}>
            {(one) => (
              <label>
                <input type="checkbox" name="tell" value={one.id} />
                {one.name}
              </label>
            )}
          </For>
        </fieldset>
        <p class={styles.hint}>{text('commentTellNote')}</p>
      </Show>
      <ErrorMessage error={add.error()} />
      <div class={styles.buttons}>
        <button type="submit" class="primary" disabled={add.working()}>
          {add.working() ? text('saving') : text('addComment')}
        </button>
      </div>
    </form>
  );
}

function createComments(project: () => string, asked: () => { subjectKind?: CommentSubject; subjectId?: string; open?: boolean }) {
  const cache = useCache();
  const [shown, setShown] = createSignal(step);
  const list = query(() => ({
    key: ['visibility', 'comments', project(), asked(), shown()],
    read: (signal) => listVisibilityComments({ path: { id: project() }, query: { ...asked(), limit: shown() }, signal }),
    keepPrevious: true,
  }));
  const changed = () => void cache.invalidate(['visibility', 'comments', project()]);
  const More = () => (
    <Show when={list.data()?.next}>
      <Show when={shown() < most} fallback={<p class={styles.hint}>{text('newestComments', { most })}</p>}>
        <button type="button" class="quiet" onClick={() => setShown((now) => Math.min(now + 4 * step, most))}>
          {text('moreComments')}
        </button>
      </Show>
    </Show>
  );
  return { list, changed, More };
}

/** What the people of the workspace wrote about one prompt or answer, and a place to write more. */
export function Comments(props: { project: string; subject: Subject }) {
  const { list, changed, More } = createComments(() => props.project, () => ({ subjectKind: props.subject.kind, subjectId: props.subject.id }));
  return (
    <section class="panel" aria-labelledby="visibility-comments">
      <h2 id="visibility-comments" class={styles.heading}>{text('commentsTitle')}</h2>
      <ErrorMessage error={list.error()} />
      <Show when={list.data()} fallback={<Show when={!list.error()}><LoadingRows label={text('commentsLoading')} rows={2} /></Show>}>
        {(found) => (
          <Show when={found().comments.length > 0} fallback={<p class={styles.muted}>{text(props.subject.kind === 'answer' ? 'noCommentsOnAnswer' : 'noCommentsOnPrompt')}</p>}>
            <ul class={styles.comments}>
              <For each={found().comments}>{(comment) => <Comment project={props.project} comment={comment} onChanged={changed} />}</For>
            </ul>
            <More />
          </Show>
        )}
      </Show>
      <Write project={props.project} subject={props.subject} members={list.data()?.members ?? []} onDone={changed} />
    </section>
  );
}

/** What the people of the workspace wrote lately anywhere in the project. Nothing shows until somebody wrote. */
export function LatestComments(props: { project: string; base: string }) {
  const [open, setOpen] = createSignal(false);
  const { list, changed, More } = createComments(() => props.project, () => ({ open: open() || undefined }));
  const about = (comment: CommentView) => (comment.subjectKind === 'answer' ? `${props.base}/visibility/answers/${comment.subjectId}` : `${props.base}/visibility?prompt=${comment.subjectId}`);
  const any = () => open() || (list.data()?.comments.length ?? 0) > 0;
  return (
    <>
      <ErrorMessage error={list.error()} />
      <Show when={any()}>
        <section class="panel" aria-labelledby="visibility-latest-comments">
          <h2 id="visibility-latest-comments" class={styles.heading}>{text('latestComments')}</h2>
          <label class={styles.onlyOpen}>
            <input type="checkbox" checked={open()} onChange={(event) => setOpen(event.currentTarget.checked)} />
            {text('onlyOpen')}
          </label>
          <Show when={(list.data()?.comments.length ?? 0) > 0} fallback={<p class={styles.muted}>{text('nothingOpen')}</p>}>
            <ul class={styles.comments}>
              <For each={list.data()?.comments ?? []}>{(comment) => <Comment project={props.project} comment={comment} about={about(comment)} onChanged={changed} />}</For>
            </ul>
            <More />
          </Show>
        </section>
      </Show>
    </>
  );
}

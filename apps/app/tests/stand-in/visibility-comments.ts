// SPDX-License-Identifier: Apache-2.0
// The comments on the prompts and answers of answer-engine visibility. Made-up people; whoever is signed in is the first.
import type { CommentChange, CommentInput, CommentPersonView, CommentsView, CommentView } from '@ever-pinler/runtime-api-client/api';

type Answer = { status: number; value: unknown };

const minute = 60_000;

export const team: readonly CommentPersonView[] = [
  { id: '01950000-0000-7000-8000-00000000c001', name: 'Mara Lind' },
  { id: '01950000-0000-7000-8000-00000000c002', name: 'Noah Berg' },
  { id: '01950000-0000-7000-8000-00000000c003', name: 'Ines Costa' },
];

export interface CommentState {
  members: readonly CommentPersonView[];
  comments: CommentView[];
}

/** Nobody wrote yet, and nobody else works here. */
export const noComments = (): CommentState => ({ members: [], comments: [] });

/** Three people, and one comment of Noah that waits for Mara. */
export function teamComments(prompt: { id: string; text: string }, now: number): CommentState {
  const [mara, noah] = team;
  return {
    members: team,
    comments: [
      {
        id: '01950000-0000-7000-8000-00000000c101',
        subjectKind: 'prompt',
        subjectId: prompt.id,
        question: prompt.text,
        author: noah ?? null,
        byKey: false,
        yours: false,
        // The team is seen by an owner, who may take any comment away.
        removable: true,
        body: 'Two engines name the terrace of Tide Kitchen here. Should our page say that we have one too?',
        assignee: mara ?? null,
        dueOn: '2026-11-24',
        doneAt: null,
        createdAt: new Date(now - 90 * minute).toISOString(),
      },
    ],
  };
}

function listed(state: CommentState, query: URLSearchParams): CommentsView {
  const id = query.get('subjectId');
  const limit = Number(query.get('limit') ?? 25);
  const wanted = state.comments.filter((one) => (!id || one.subjectId === id) && (query.get('open') !== 'true' || (one.assignee && !one.doneAt)));
  const comments = [...wanted].reverse();
  return { comments: comments.slice(0, limit), members: [...state.members], next: comments.length > limit ? 'more' : null };
}

const person = (state: CommentState, id: string | null | undefined) => state.members.find((one) => one.id === id) ?? null;

export function answerComments(state: CommentState, method: string, id: string | undefined, query: URLSearchParams, body: unknown, question: (input: CommentInput) => string | null, now: number): Answer {
  if (method === 'GET') return { status: 200, value: listed(state, query) };
  if (method === 'POST') {
    const input = body as CommentInput;
    const added: CommentView = {
      id: crypto.randomUUID(),
      subjectKind: input.subjectKind,
      subjectId: input.subjectId,
      question: question(input),
      author: state.members[0] ?? null,
      byKey: false,
      yours: true,
      removable: true,
      body: input.body.trim(),
      assignee: person(state, input.assigneeId),
      dueOn: input.dueOn ?? null,
      doneAt: null,
      createdAt: new Date(now).toISOString(),
    };
    state.comments.push(added);
    return { status: 201, value: added };
  }
  const found = state.comments.find((one) => one.id === id);
  if (method === 'DELETE') {
    state.comments = state.comments.filter((one) => one !== found);
    return { status: 204, value: undefined };
  }
  if (!found) return { status: 404, value: { code: 'not_found', message: 'This project has no such comment.' } };
  const input = body as CommentChange;
  Object.assign(found, { body: input.body, assignee: person(state, input.assigneeId), dueOn: input.dueOn ?? null, doneAt: input.done ? (found.doneAt ?? new Date(now).toISOString()) : null });
  return { status: 200, value: found };
}

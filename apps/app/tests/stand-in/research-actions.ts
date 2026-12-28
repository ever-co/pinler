// SPDX-License-Identifier: Apache-2.0
// The action plan of a stand-in project: each advice of its runs as work, one of them dismissed, and what a person
// decides about it, with the refusals of the server.
import type { Action, ActionPatch, Run } from '@ever-pinler/runtime-api-client/api';
import { type Found, idOf, notFound, now, problem, type ResearchState } from './research-state.ts';

const actionPath = /^\/api\/v1\/projects\/[^/]+\/actions(?:\/([^/]+))?$/;
const urgency = ['high', 'medium', 'low'];

export const isActionAddress = (pathname: string) => actionPath.test(pathname);

/** The actions of the runs, the most urgent first, then the newest. */
export function actionsOf(runs: readonly Run[]): Action[] {
  const made = runs.flatMap((run) =>
    run.recommendations.map((advice, ordinal): Omit<Action, 'id'> => ({
      projectId: run.projectId,
      runId: run.id,
      ordinal,
      title: advice.title,
      reason: advice.reason,
      evidence: advice.evidence,
      priority: advice.priority ?? 'medium',
      status: advice.title === 'Describe the six images' ? 'dismissed' : 'open',
      owner: null,
      externalRef: null,
      verificationRunId: null,
      createdAt: run.completedAt ?? run.createdAt,
      updatedAt: run.completedAt ?? run.createdAt,
    })),
  );
  return made.map((action, count) => ({ ...action, id: idOf(0x5d01 + count) }));
}

const inOrder = (actions: readonly Action[]) =>
  actions.toSorted((one, other) => urgency.indexOf(one.priority) - urgency.indexOf(other.priority) || other.createdAt.localeCompare(one.createdAt) || one.ordinal - other.ordinal);

function decide(state: ResearchState, action: Action, patch: ActionPatch): Found {
  const next = { ...action, ...patch, updatedAt: now };
  if (next.status === 'verified' && !next.verificationRunId) {
    return problem(409, 'action_not_verified', 'A later completed measurement is required to verify an action.');
  }
  const [advised, later] = [action.runId, next.verificationRunId].map((id) => state.runs.find((run) => run.id === id));
  const isLater = advised && later && later.status === 'completed' && later.series === advised.series && later.createdAt > advised.createdAt;
  if (next.verificationRunId && !isLater) {
    return problem(409, 'action_not_verified', 'Verification requires a later completed run with the same measurement settings.');
  }
  Object.assign(action, next);
  return { status: 200, value: action };
}

/** Answers a call about the actions of a project. */
export function answerActions(state: ResearchState, project: string, method: string, pathname: string, body: unknown): Found {
  const [, id] = actionPath.exec(pathname) ?? [];
  const actions = state.actions.filter((action) => action.projectId === project);
  if (!id) return { status: 200, value: inOrder(actions) };
  const action = actions.find((one) => one.id === id);
  if (!action || method !== 'PATCH') return notFound('Action was not found.');
  return decide(state, action, body as ActionPatch);
}

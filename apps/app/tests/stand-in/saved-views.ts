// SPDX-License-Identifier: Apache-2.0
// The saved views of the stand-in server. Harbor Cafe keeps one of each report; a test saves, renames and puts away
// more. A change is taken only for the revision it was made on.
import type { SavedView, SavedViewPage } from '@ever-pinler/runtime-api-client/api';
import { selectedAudit } from './audits.ts';
import { type Found, idOf, notFound, now, problem } from './research-state.ts';

const path = /^\/api\/v1\/projects\/([^/]+)\/saved-views(?:\/([^/]+))?$/;

export const isSavedViewAddress = (pathname: string) => path.test(pathname);

type Kept = Omit<SavedView, 'selections'>;

export interface SavedViewsState {
  views: Kept[];
  /** The view each request key saved. */
  saved: Map<string, string>;
}

/** The ids of the views the tests open by address. */
export const viewIds = { winter: idOf(0x5d01), december: idOf(0x5d02) };

export function savedViewsAtStart(): SavedViewsState {
  const kept = { projectId: 'harbor-cafe', revision: 1, archivedAt: null };
  return {
    saved: new Map(),
    views: [
      {
        ...kept,
        id: viewIds.winter,
        name: 'Winter citations',
        report: 'answer-cohorts',
        filters: { baselineFrom: '2025-01-01', baselineTo: '2025-01-31', currentFrom: '2025-02-01', currentTo: '2025-02-28' },
        createdAt: '2026-12-01T09:00:00.000Z',
        updatedAt: '2026-12-18T15:20:00.000Z',
      },
      {
        ...kept,
        id: viewIds.december,
        name: 'December audits',
        report: 'audit-history',
        filters: { from: '2026-12-05', baselineId: '5eed0777-0000-4000-8000-000000000007', currentId: '5eed0ccc-0000-4000-8000-000000000012' },
        createdAt: '2026-12-11T08:00:00.000Z',
        updatedAt: '2026-12-11T08:00:00.000Z',
      },
    ],
  };
}

type Written = Partial<Pick<Kept, 'name' | 'report' | 'filters' | 'revision'>> & { archived?: boolean };

/** Every change is a moment later than the one before, so the last changed view is the first of the list. */
const laterThan = (views: readonly Kept[]) => {
  const newest = Math.max(Date.parse(now), ...views.map((view) => Date.parse(view.updatedAt)));
  return new Date(newest + 1_000).toISOString();
};

/** A view of its own comes with the audits it selects, as far as they are still there. */
function whole(view: Kept): SavedView {
  const { baselineId, currentId } = 'baselineFrom' in view.filters ? {} : view.filters;
  const selections = { baseline: selectedAudit(view.projectId, baselineId), current: selectedAudit(view.projectId, currentId) };
  return { ...structuredClone(view), selections };
}

function save(state: SavedViewsState, project: string, body: Written, key: string | undefined): Found {
  const before = state.views.find((view) => key && view.id === state.saved.get(key));
  if (before) return { status: 201, value: whole(before) };
  const { name = '', report = 'answer-cohorts', filters = {} } = body;
  const at = laterThan(state.views);
  const view: Kept = { id: idOf(0x5d10 + state.views.length), projectId: project, name, report, filters, revision: 1, archivedAt: null, createdAt: at, updatedAt: at };
  state.views.push(view);
  if (key) state.saved.set(key, view.id);
  return { status: 201, value: whole(view) };
}

function change(state: SavedViewsState, view: Kept, { revision, archived, ...written }: Written): Found {
  if (revision !== view.revision) return problem(409, 'view_changed', 'This saved view changed. Reload it before saving.');
  const at = laterThan(state.views);
  Object.assign(view, written, { revision: view.revision + 1, updatedAt: at });
  if (archived !== undefined) view.archivedAt = archived ? at : null;
  return { status: 200, value: whole(view) };
}

function list(views: readonly Kept[], url: URL): Found {
  const isArchived = url.searchParams.get('state') === 'archived';
  const limit = Number(url.searchParams.get('limit') ?? 50);
  const offset = Number(url.searchParams.get('offset') ?? 0);
  const found = views
    .filter((view) => (view.archivedAt !== null) === isArchived)
    .toSorted((one, other) => other.updatedAt.localeCompare(one.updatedAt));
  const value: SavedViewPage = { items: found.slice(offset, offset + limit), hasMore: found.length > offset + limit, limit, offset };
  return { status: 200, value };
}

export function answerSavedViews(state: SavedViewsState, method: string, url: URL, body: unknown, key: string | undefined): Found {
  const [, project = '', id] = path.exec(url.pathname) ?? [];
  const ours = state.views.filter((view) => view.projectId === project);
  if (!id) return method === 'POST' ? save(state, project, body as Written, key) : list(ours, url);
  const view = ours.find((one) => one.id === id);
  if (!view) return notFound('Saved view unavailable.');
  return method === 'PATCH' ? change(state, view, body as Written) : { status: 200, value: whole(view) };
}

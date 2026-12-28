// SPDX-License-Identifier: Apache-2.0
import { labelOf, mayChange, type PanelPlace, sharedKeys } from '@ever-pinler/contract-feature';
import { listProjects, type Project } from '@ever-pinler/runtime-api-client';
import { query } from '@ever-pinler/runtime-data';
import { keepSidePanel } from '@ever-pinler/runtime-web-client';
import { useNavigate } from '@solidjs/router';
import { createMemo, createSignal } from 'solid-js';
import { usePlace } from '../place.ts';
import { useSession } from '../session.tsx';
import { createArrival } from './arrival.ts';

const newProjectId = 'new';
const projectsModule = 'projects';

/** What the frame shows at the open address: which project, whether one is being made, and where the panel stands. */
export function createWorkspace(focusLauncher: () => void) {
  const session = useSession();
  const navigate = useNavigate();
  const place = usePlace();
  // A build may leave the module out and a workspace may switch it off. Then nothing asks for projects.
  const hasProjects = () => session.boot().modules.includes(projectsModule);
  const isProjectsOff = () => session.boot().modulesOff.includes(projectsModule);
  const projects = query<Project[]>(() => ({ key: [sharedKeys.projects], read: listProjects, when: hasProjects() }));
  const isArriving = createArrival();
  // The first frame stands where this browser keeps the panel, so it does not jump once the panel is there.
  const keptPlace = session.boot().panel?.place ?? 'closed';
  const [chosenPlace, setChosenPlace] = createSignal<PanelPlace>(keptPlace);
  const [lastOpen, setLastOpen] = createSignal<PanelPlace>(keptPlace === 'closed' ? 'left' : keptPlace);

  const project = createMemo(() => {
    if (place.project() === 'none') return undefined;
    const id = place.projectId();
    if (id === undefined) return projects.data()?.[0];
    return projects.data()?.find((other) => other.id === id);
  });
  const base = () => {
    const open = project();
    if (!open) return '';
    return `/projects/${encodeURIComponent(open.id)}`;
  };
  /** The address where a new project starts, whether or not there are others. */
  const isNew = () => place.projectId() === newProjectId;
  // The open project may be among the work that is still on its way.
  const awaiting = createMemo(() => {
    const isMissing = place.project() === 'address' && !isNew() && project() === undefined;
    return isMissing && isArriving();
  });
  const creating = createMemo(() => {
    if (place.project() !== 'address' || awaiting()) return false;
    if (place.projectId() !== undefined) return isNew();
    return projects.succeeded() && projects.data()?.length === 0;
  });
  const panelPlace = createMemo((): PanelPlace => {
    const hasPanel = project() !== undefined && place.project() === 'address' && !creating();
    if (!hasPanel) return 'closed';
    if (chosenPlace() === 'closed' && place.opensPanel()) return 'left';
    return chosenPlace();
  });

  function movePanel(next: PanelPlace) {
    setChosenPlace(next);
    keepSidePanel({ place: next });
    if (next !== 'closed') {
      setLastOpen(next);
      return;
    }
    // Replaced, so "back" does not open the panel again.
    if (place.opensPanel()) navigate(`${base()}/overview`, { replace: true });
    requestAnimationFrame(focusLauncher);
  }
  const title = () => {
    const empty = session.features().emptyWorkspace;
    const viewer = session.viewer();
    const makesOne = creating() && (isNew() || (viewer !== undefined && mayChange(viewer)));
    if (makesOne && empty) return labelOf(empty.feature, empty.entry.title);
    return place.title();
  };
  return {
    place,
    hasProjects,
    isProjectsOff,
    projects,
    project,
    base,
    awaiting,
    creating,
    isNew,
    title,
    panelPlace,
    movePanel,
    /** Opens the panel where it stood last. */
    openPanel: () => movePanel(lastOpen()),
    leavePanel: () => setChosenPlace('closed'),
  };
}

export type Workspace = ReturnType<typeof createWorkspace>;

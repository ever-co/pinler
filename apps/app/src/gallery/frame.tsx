// SPDX-License-Identifier: Apache-2.0
import { Empty, Icon, type IconName } from '@ever-pinler/kit-ui';
import { createSignal, For, Show } from 'solid-js';
import { KitGroups, Specimen } from './groups.tsx';

const base = '/projects/example-shop';

// The areas of the menu, with made-up project data.
const groups: readonly { name?: string; areas: readonly { id: string; label: string; icon: IconName }[] }[] = [
  {
    areas: [
      { id: 'overview', label: 'Home', icon: 'house' },
      { id: 'alerts', label: 'Alerts', icon: 'bell' },
      { id: 'reports', label: 'Reports', icon: 'clipboard-list' },
    ],
  },
  {
    name: 'Research',
    areas: [
      { id: 'research', label: 'Research', icon: 'search' },
      { id: 'visibility', label: 'AI answers', icon: 'message-square-quote' },
      { id: 'site-data', label: 'Search and visits', icon: 'chart-line' },
      { id: 'audit-history', label: 'Site health', icon: 'activity' },
    ],
  },
  {
    name: 'Reach',
    areas: [
      { id: 'content', label: 'Content', icon: 'pen-line' },
      { id: 'mentions', label: 'Mentions', icon: 'book-open' },
      { id: 'submissions', label: 'Submissions', icon: 'files' },
      { id: 'press', label: 'Press', icon: 'megaphone' },
    ],
  },
  {
    name: 'Tools and set-up',
    areas: [
      { id: 'providers', label: 'Connections', icon: 'plug' },
      { id: 'toolbox', label: 'Toolbox', icon: 'wrench' },
    ],
  },
];

function ProjectControl() {
  return (
    <div class="project-control">
      <label for="project">Project</label>
      <select id="project">
        <option value="" disabled>
          Select project
        </option>
        <option value="example-shop" selected>
          Example Shop
        </option>
        <option value="garden-tools">Garden Tools</option>
      </select>
    </div>
  );
}

function FootMenu() {
  return (
    <button class="foot-menu" type="button" aria-expanded="false">
      <Icon name="settings" />
      <span class="spoken">Account and workspace: </span>
      <span>
        <span>Studio Example’s workspace</span> <small>Viewer</small>
      </span>
      <Icon name="chevrons-up-down" />
    </button>
  );
}

function expandedState(open: boolean): 'true' | 'false' {
  if (open) {
    return 'true';
  }
  return 'false';
}

/** A group with a name folds. The last one starts folded, as in a menu with many entries. */
function Group(props: (typeof groups)[number]) {
  const [isOpen, setOpen] = createSignal(props.name !== 'Tools and set-up');
  return (
    <>
      <Show when={props.name}>
        {(name) => (
          <button type="button" class="nav-group" aria-expanded={expandedState(isOpen())} onClick={() => setOpen(!isOpen())}>
            {name()}
            <Icon name="chevron-right" />
            <Show when={!isOpen()}>
              <small>{props.areas.length} entries</small>
            </Show>
          </button>
        )}
      </Show>
      <ul aria-label={props.name}>
        <For each={props.areas}>
          {(area) => (
            <li>
              <a href={`${base}/${area.id}`} aria-current={area.id === 'overview' ? 'page' : undefined}>
                <Icon name={area.icon} />
                {area.label}
              </a>
            </li>
          )}
        </For>
      </ul>
    </>
  );
}

function Navigation(props: { chatOpen: boolean; onChat?: () => void }) {
  return (
    <nav aria-label="Project navigation">
      <button
        class="assistant-entry"
        type="button"
        aria-expanded={expandedState(props.chatOpen)}
        aria-controls="ever-si-panel"
        onClick={() => props.onChat?.()}
      >
        <Icon name="message-square" />
        Ever SI
      </button>
      <For each={groups}>{(group) => <Group name={group.name} areas={group.areas} />}</For>
    </nav>
  );
}

/** The row that stands for the sidebar and the bar of the page on a narrow screen. */
function TopRow() {
  return (
    <header class="top-row">
      <button type="button" class="menu-button" aria-haspopup="dialog" aria-expanded="false">
        <Icon name="menu" />
        <span class="spoken">Menu: </span>
        <span>Home</span>
      </button>
      <button type="button" class="assistant-entry" aria-expanded="false" aria-controls="ever-si-panel">
        <Icon name="message-square" />
        <span class="frame-label">Ever SI</span>
      </button>
    </header>
  );
}

function TopBar() {
  return (
    <header class="topbar">
      <nav class="crumb" aria-label="Where you are">
        <ol>
          <li class="crumb-start">
            <a href="/" class="crumb-home" aria-label="Open your workspace" title="Open your workspace">
              <Icon name="layers" />
            </a>
          </li>
          <li class="crumb-start">
            <Icon name="chevron-right" />
            <a href={`${base}/overview`}>Example Shop</a>
          </li>
          <li class="crumb-area">
            <Icon name="chevron-right" />
            <a href={`${base}/overview`} aria-current="page">
              Home
            </a>
          </li>
        </ol>
      </nav>
      <div class="topbar-tools">
      </div>
    </header>
  );
}

function Heading() {
  return (
    <header class="page-heading">
      <div>
        <h1>Overview</h1>
        <p>
          example.com <span aria-hidden="true">·</span> US <span aria-hidden="true">·</span> en
        </p>
      </div>
      <a href={`${base}/research`} class="primary button-link">
        <Icon name="search" />
        New research
      </a>
    </header>
  );
}

/** The sidebar of the frame; `chatOpen` marks the launcher of the chat as open, `onChat` opens it. */
export function SampleSidebar(props: { chatOpen: boolean; onChat?: () => void }) {
  return (
    <aside class="sidebar">
      <div class="sidebar-head">
        <a href="/" class="wordmark" aria-label="Ever Pinler">
          <img src="/icon.svg" alt="" width="28" height="29" class="ever-mark" />
        </a>
        <ProjectControl />
      </div>
      <a href="/projects/new" class="new-project">
        <Icon name="circle-plus" />
        New project
      </a>
      <Navigation chatOpen={props.chatOpen} onChat={props.onChat} />
      <div class="sidebar-foot">
        <FootMenu />
      </div>
    </aside>
  );
}

/** The frame of every page of a signed-in person, with its classes. */
export default function FrameGroup() {
  return (
    <>
      <a href="#content" class="skip">
        Skip to content
      </a>
      <div class="app-shell chat-closed">
        <SampleSidebar chatOpen={false} />
        <TopRow />
        <div id="ever-si-panel" hidden />
        <main id="content" class="content" data-kit-gallery>
          <TopBar />
          <Heading />
          <div class="notice">The frame of the kit, with made-up data. Every link leaves the kit.</div>
          <div class="section-content">
            <KitGroups current="/kit/frame" />
            <Specimen name="Loading projects" classes="muted">
              <p class="muted" role="status">
                Loading projects…
              </p>
            </Specimen>
            <Specimen name="Project unavailable" classes="empty">
              <Empty title="Project unavailable">
                <a href="/">Return to workspace</a>
              </Empty>
            </Specimen>
          </div>
        </main>
      </div>
    </>
  );
}

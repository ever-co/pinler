// SPDX-License-Identifier: Apache-2.0
// The command palette: Ctrl+K (Command+K on a Mac) on every page of the workspace, or the search button of the top
// bar. One field over the entries the frame already knows (`palette-search.ts`), in groups: the pages of the open
// project, the projects, the pages of the workspace, what can be created. It is the kit's dialog, so the focus stays
// inside, Escape closes and the keyboard goes back to what opened it, around a combobox: the field keeps the keyboard
// while the arrows move through the options and Enter opens the marked one.
// Ported from Ever Platform (`ever-co/platform`, `packages/shell/app-shell/src/CommandPalette.tsx` at 26429b81).
import { mayChange, type Viewer } from '@ever-pinler/contract-feature';
import { Dialog, Icon } from '@ever-pinler/kit-ui';
import { useNavigate } from '@solidjs/router';
import { createMemo, createSignal, createUniqueId, For, onSettled, Show } from 'solid-js';
import { preferencesPath } from '../addresses.ts';
import { useSession } from '../session.tsx';
import { text } from '../texts/texts.ts';
import styles from './command-palette.module.css';
import { projectActions, projectPlaces, workspacePlaces } from './palette-places.ts';
import { filterPalette, type PaletteGroup, type PaletteItem, type PaletteState, paletteGroups } from './palette-search.ts';
import type { Workspace } from './state.ts';

const groupLabels = {
  sections: 'groupThisProject',
  projects: 'groupProjects',
  workspace: 'workspace',
  create: 'groupCreate',
} as const satisfies Record<PaletteGroup, string>;

const stateTexts = {
  offWorkspace: 'stateOffWorkspace',
  onlyOwners: 'stateOnlyOwners',
  onlyEditors: 'stateOnlyEditors',
} as const satisfies Record<PaletteState, string>;

/** What the palette offers: every page of the installation, the projects, and what can be started from anywhere. */
export function usePaletteItems(props: { workspace: Workspace; viewer: Viewer }) {
  const session = useSession();
  return createMemo((): PaletteItem[] => {
    const places = { installed: session.installed(), on: session.features(), viewer: props.viewer };
    const base = props.workspace.project() && props.workspace.base();
    const projects = (props.workspace.projects.data() ?? []).map(
      (project): PaletteItem => ({
        id: `project-${project.id}`,
        group: 'projects',
        label: project.name,
        href: `/projects/${encodeURIComponent(project.id)}/overview`,
        icon: 'layers',
      }),
    );
    const newProject: PaletteItem = {
      id: 'create-project',
      group: 'create',
      label: text('newProject'),
      href: '/projects/new',
      icon: 'circle-plus',
    };
    return [
      ...(base ? projectPlaces(places, base) : []),
      ...projects,
      ...workspacePlaces(places, text('settings')),
      { id: 'page-preferences', group: 'workspace', label: text('preferences'), href: preferencesPath, icon: 'palette' },
      ...(base ? projectActions(places, base) : []),
      ...(props.workspace.hasProjects() && mayChange(props.viewer) ? [newProject] : []),
    ];
  });
}

/** The button of the top bar that opens the palette: "Search" and the shortcut, on a phone the magnifier alone. */
export function SearchButton(props: { shortcut: 'shortcutApple' | 'shortcutOther'; onOpen: () => void }) {
  return (
    <button
      type="button"
      class={styles.opener}
      aria-haspopup="dialog"
      aria-keyshortcuts="Control+K Meta+K"
      onClick={() => props.onOpen()}
    >
      <Icon name="search" />
      <span class="frame-label">{text('search')}</span>
      <kbd class={styles.shortcut} aria-hidden="true">
        {text(props.shortcut)}
      </kbd>
    </button>
  );
}

export function CommandPalette(props: { open: boolean; onOpenChange: (open: boolean) => void; items: readonly PaletteItem[] }) {
  return (
    <Dialog
      open={props.open}
      onOpenChange={props.onOpenChange}
      title={text('searchTitle')}
      closeLabel={text('searchClose')}
      search
    >
      <PaletteBody items={props.items} close={() => props.onOpenChange(false)} />
    </Dialog>
  );
}

/** The field and the options. They are drawn with the dialog, so every opening starts empty. */
function PaletteBody(props: { items: readonly PaletteItem[]; close: () => void }) {
  const navigate = useNavigate();
  const id = createUniqueId();
  let input: HTMLInputElement | undefined;
  // Before the dialog would give the focus to its first control, the close button.
  onSettled(() => input?.focus());
  const listId = `palette-${id}`;
  const optionId = (item: PaletteItem) => `palette-${id}-${item.id.replace(/[^A-Za-z0-9_-]/g, '-')}`;
  const [query, setQuery] = createSignal('');
  const results = createMemo(() => filterPalette(props.items, query()));
  const groups = createMemo(() =>
    paletteGroups
      .map((group) => ({ group, items: results().filter((item) => item.group === group) }))
      .filter((entry) => entry.items.length > 0),
  );
  const [marked, setMarked] = createSignal<string>();
  /** The marked option: the one the keys or the pointer chose, else the first. */
  const active = createMemo(() => {
    const list = results();
    return list.find((item) => item.id === marked()) ?? list[0];
  });
  function move(to: PaletteItem | undefined) {
    if (!to) return;
    setMarked(to.id);
    document.getElementById(optionId(to))?.scrollIntoView({ block: 'nearest' });
  }
  function choose(item: PaletteItem) {
    props.close();
    navigate(item.href);
  }
  function onKeyDown(event: KeyboardEvent) {
    const list = results();
    const at = list.findIndex((item) => item.id === active()?.id);
    const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
    if (step !== undefined && list.length > 0) {
      event.preventDefault();
      move(list[(at + step + list.length) % list.length]);
      return;
    }
    const item = active();
    if (event.key !== 'Enter' || !item || event.isComposing) return;
    event.preventDefault();
    choose(item);
  }
  return (
    <div class={styles.palette}>
      <div class={styles.field}>
        <Icon name="search" />
        <input
          ref={input}
          type="text"
          role="combobox"
          aria-expanded="true"
          aria-controls={listId}
          aria-autocomplete="list"
          aria-activedescendant={active() ? optionId(active() as PaletteItem) : undefined}
          aria-label={text('searchTitle')}
          placeholder={text('searchPlaceholder')}
          autocomplete="off"
          spellcheck={false}
          value={query()}
          onInput={(event) => {
            setQuery(event.currentTarget.value);
            setMarked(undefined);
          }}
          onKeyDown={onKeyDown}
        />
      </div>
      <div id={listId} role="listbox" aria-label={text('searchTitle')} class={styles.list}>
        <For each={groups()} keyed={({ group }) => group}>
          {(entry) => (
            <div role="group" aria-labelledby={`${listId}-${entry().group}`}>
              <div id={`${listId}-${entry().group}`} role="presentation" class={styles.group}>
                {text(groupLabels[entry().group])}
              </div>
              <For each={entry().items} keyed={({ id: key }) => key}>
                {(item) => (
                  <div
                    id={optionId(item())}
                    role="option"
                    tabindex="-1"
                    aria-selected={active()?.id === item().id ? 'true' : 'false'}
                    class={styles.option}
                    onPointerMove={() => setMarked(item().id)}
                    onClick={() => choose(item())}
                  >
                    <Show when={item().icon} fallback={<span class={styles.noIcon} />}>
                      {(name) => <Icon name={name()} />}
                    </Show>
                    <span class={styles.label}>{item().label}</span>
                    <Show when={item().hint}>
                      <span class={styles.hint}>{item().hint}</span>
                    </Show>
                    <Show when={item().state}>
                      {(state) => <span class={styles.state}>{text(stateTexts[state()])}</span>}
                    </Show>
                  </div>
                )}
              </For>
            </div>
          )}
        </For>
        <Show when={results().length === 0}>
          <p role="status" class={styles.empty}>
            {text('searchEmpty', { query: query().trim() })}
          </p>
        </Show>
      </div>
      <p class={styles.keys}>{text('searchHint')}</p>
    </div>
  );
}

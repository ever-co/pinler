// SPDX-License-Identifier: Apache-2.0
import { useFrame } from '@ever-pinler/contract-feature/view';
import { Empty, ErrorMessage, LoadingRows, useFragmentTarget } from '@ever-pinler/kit-ui';
import { type Module, switchModule } from '@ever-pinler/runtime-api-client/platform';
import type { Query } from '@ever-pinler/runtime-data';
import type { JSX } from '@solidjs/web';
import { type Accessor, createUniqueId, For, Show } from 'solid-js';
import { inMenuOrder, type ModuleGroup } from './module-groups.ts';
import { PartRow } from './part-row.tsx';
import { readModules, readPlugins, useParts } from './parts.ts';
import styles from './platform.module.css';
import { PluginRow } from './plugin-row.tsx';
import { text } from './texts/texts.ts';

interface PartGroup<Part> {
  id: string;
  name?: string;
  parts: readonly Part[];
}

interface PartListProps<Part> {
  title: string;
  hint: string;
  loading: string;
  none: string;
  parts: Query<Part[]>;
  /** Without it all parts stand in one list. */
  groups?: (parts: Part[]) => PartGroup<Part>[];
  children: (part: Accessor<Part>) => JSX.Element;
}

function PartGroupList<Part extends { id: string }>(props: { group: PartGroup<Part>; children: (part: Accessor<Part>) => JSX.Element }) {
  const nameId = createUniqueId();
  return (
    <>
      <Show when={props.group.name}>
        {(name) => (
          <p id={nameId} class={styles.group}>
            {name()}
          </p>
        )}
      </Show>
      <ul class={styles.parts} aria-labelledby={props.group.name ? nameId : undefined}>
        <For each={props.group.parts} keyed={(part) => part.id}>
          {(part) => props.children(part)}
        </For>
      </ul>
    </>
  );
}

function PartList<Part extends { id: string }>(props: PartListProps<Part>) {
  const titleId = createUniqueId();
  const groupsOf = (parts: Part[]) => props.groups?.(parts) ?? [{ id: 'all', parts }];
  return (
    <section class="panel form-panel" aria-labelledby={titleId}>
      <h2 id={titleId}>{props.title}</h2>
      <p>{props.hint}</p>
      <ErrorMessage error={props.parts.error()} />
      <Show when={props.parts.pending()}>
        <LoadingRows label={props.loading} />
      </Show>
      <Show when={props.parts.data()}>
        {(list) => (
          <Show when={list().length > 0} fallback={<Empty title={props.none} />}>
            <For each={groupsOf(list())} keyed={(group) => group.id}>
              {(group) => <PartGroupList group={group()}>{props.children}</PartGroupList>}
            </For>
          </Show>
        )}
      </Show>
    </section>
  );
}

function ModuleRow(props: { module: Module }) {
  const parts = useParts();
  async function change(on: boolean) {
    parts.moduleSwitched(await switchModule({ path: { id: props.module.id }, body: { on } }));
  }
  return <PartRow part={props.module} mayChange={parts.mayChange()} onSwitch={change} />;
}

/** Settings, Modules and plugins. */
export default function ModulesAndPlugins() {
  const modules = readModules();
  const plugins = readPlugins();
  const frame = useFrame();
  const nameOf = ({ id }: ModuleGroup) => (id === 'behind' ? text('modulesBehind') : frame.groupName(id));
  const inGroups = (list: Module[]) => inMenuOrder(list).map((group) => ({ id: group.id, name: nameOf(group), parts: group.modules }));
  useFragmentTarget('plugin-', plugins.succeeded);
  return (
    <>
      <PartList
        title={text('modules')}
        hint={text('modulesHint')}
        loading={text('modulesLoading')}
        none={text('modulesNone')}
        parts={modules}
        groups={inGroups}
      >
        {(module) => <ModuleRow module={module()} />}
      </PartList>
      <PartList
        title={text('plugins')}
        hint={text('pluginsHint')}
        loading={text('pluginsLoading')}
        none={text('pluginsNone')}
        parts={plugins}
      >
        {(plugin) => <PluginRow plugin={plugin()} />}
      </PartList>
    </>
  );
}

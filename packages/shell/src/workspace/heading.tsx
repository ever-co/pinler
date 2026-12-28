// SPDX-License-Identifier: Apache-2.0
import { type HeadingAction, homeSection, labelOf, mayChange, type Viewer } from '@ever-pinler/contract-feature';
import { Icon, Link } from '@ever-pinler/kit-ui';
import { useLocation } from '@solidjs/router';
import { createMemo, For, Show } from 'solid-js';
import type { Target } from '../place.ts';
import { useSession } from '../session.tsx';
import { text } from '../texts/texts.ts';
import { areaOf, type OpenPage, stepsTo } from './crumb.ts';
import type { Workspace } from './state.ts';
import { startsHere } from './starts-here.ts';

/** A page of the person's own account, not of the workspace. */
function isAccountPage(target: Target | undefined): boolean {
  if (target?.kind !== 'screen') return false;
  const { entry } = target.placed;
  return entry.frame === 'workspace' && entry.section === undefined && entry.access === 'account';
}

function Dot() {
  return <span aria-hidden="true">·</span>;
}

/** The way to the open page: the project, the area and the page. The mark before them leads to the workspace. */
export function Crumb(props: { workspace: Workspace }) {
  const session = useSession();
  const location = useLocation();
  const page = (): OpenPage => {
    const target = props.workspace.place.target();
    const section = props.workspace.place.section();
    const entry = target?.kind === 'screen' ? target.placed.entry : undefined;
    // A page outside the projects can stand for a section, as the providers of the first project do.
    const isInSection = entry?.section !== undefined;
    const path = isInSection ? entry.path : `/projects/:project/${section ?? homeSection}`;
    return { section, path, title: props.workspace.title(), address: `${location.pathname}${location.search}` };
  };
  const steps = createMemo(() => stepsTo(session.areas(), props.workspace.base(), page()));
  return (
    <nav class="crumb" aria-label={text('whereYouAre')}>
      <Show
        when={props.workspace.project()}
        fallback={
          <ol>
            <li>
              <Icon name="layers" />
              <Link href="/">{text('workspace')}</Link>
            </li>
            <Show when={isAccountPage(props.workspace.place.target())}>
              <li>
                <Icon name="chevron-right" />
                <span>{text('account')}</span>
              </li>
            </Show>
          </ol>
        }
      >
        {(project) => (
          <ol>
            <li class="crumb-start">
              <Link href="/" class="crumb-home" aria-label={text('openWorkspace')} title={text('openWorkspace')}>
                <Icon name="layers" />
              </Link>
            </li>
            <li class="crumb-start">
              <Icon name="chevron-right" />
              {/* It leads to Home. There the router would mark both, and the open page is the last link alone. */}
              <Link href={`${props.workspace.base()}/${homeSection}`} aria-current="false">
                {project().name}
              </Link>
            </li>
            <For each={steps()}>
              {(step, place) => (
                <li class={place() === 0 ? 'crumb-area' : 'crumb-page'}>
                  <Icon name="chevron-right" />
                  <Link href={step.href} aria-current={place() === steps().length - 1 ? 'page' : undefined}>
                    {step.name}
                  </Link>
                </li>
              )}
            </For>
          </ol>
        )}
      </Show>
    </nav>
  );
}

export function PageHeading(props: { workspace: Workspace; viewer: Viewer }) {
  const session = useSession();
  const action = createMemo(() => {
    if (!props.workspace.project()) return undefined;
    const section = props.workspace.place.section();
    const area = areaOf(session.areas(), section);
    const { headingActions, routes } = session.features();
    const isOther = (entry: HeadingAction) => entry.area === area?.id && entry.section !== section;
    return headingActions.find(({ entry }) => isOther(entry) && startsHere(routes, entry, props.viewer));
  });
  const onlyReads = () => {
    const target = props.workspace.place.target();
    return !mayChange(props.viewer) && target?.kind !== 'preferences' && !isAccountPage(target);
  };
  return (
    <header class="page-heading">
      <div>
        <h1>{props.workspace.title()}</h1>
        <Show when={props.workspace.project()}>
          {(project) => (
            <p>
              {project().domain} <Dot /> {project().market} <Dot /> {project().language}
            </p>
          )}
        </Show>
        <Show when={onlyReads()}>
          <p>{text('readOnly')}</p>
        </Show>
      </div>
      {/* A secondary button: the one primary of a page is its own main action, not the way to the research. */}
      <Show when={action()}>
        {(placed) => (
          <Link href={`${props.workspace.base()}/${placed().entry.section}`} class="button-link">
            <Icon name={placed().entry.icon} />
            {labelOf(placed().feature, placed().entry.label)}
          </Link>
        )}
      </Show>
    </header>
  );
}

// SPDX-License-Identifier: Apache-2.0
import type { PlacedTab } from '@ever-pinler/contract-feature';
import { type SectionPage, SectionPages } from '@ever-pinler/kit-ui';
import { useLocation } from '@solidjs/router';
import { createMemo, Show } from 'solid-js';
import { type Place, sectionOf } from '../place.ts';
import { useSession } from '../session.tsx';
import { areaTexts, tabName } from '../texts/areas.ts';
import { text } from '../texts/texts.ts';
import { tabAddress, tabRowOf } from './tab-row.ts';
import styles from './tabs.module.css';

/** What the row reads of the workspace. */
interface TabsWorkspace {
  place: Pick<Place, 'target'>;
  project(): unknown;
  base(): string;
}

/** The tabs of the open area. One row for all its pages, so it stays where it is when a person goes from one to the next. */
export function AreaTabs(props: { workspace: TabsWorkspace }) {
  const session = useSession();
  const location = useLocation();
  const row = createMemo(() => {
    const target = props.workspace.place.target();
    const entry = target?.kind === 'screen' || target?.kind === 'home' ? target.placed?.entry : undefined;
    if (!entry || !sectionOf(entry) || !props.workspace.project()) return undefined;
    return tabRowOf(session.areas(), entry, session.built.areas);
  });
  const pageOf = (tab: PlacedTab): SectionPage => ({
    href: tabAddress(props.workspace.base(), tab, location.search),
    label: tabName(tab.entry.area, tab.entry.tab),
  });
  return (
    <Show when={row()}>
      {(shown) => (
        <div class={styles.row}>
          <SectionPages
            label={text('areaPages', { area: areaTexts[shown().area].name })}
            pages={shown().tabs.map(pageOf)}
            more={{ label: text('moreTabs'), pages: shown().more.map(pageOf) }}
            open={pageOf(shown().open).href}
          />
        </div>
      )}
    </Show>
  );
}

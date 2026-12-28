// SPDX-License-Identifier: Apache-2.0
import type { AreaId, TabId } from '@ever-pinler/contract-feature';
import type { IconName } from '@ever-pinler/kit-ui';

/** The areas with pages. One that waits for its pages gets its icon together with them: the types ask for it. */
type AreaWithPages = { [Area in AreaId]: [TabId<Area>] extends [never] ? never : Area }[AreaId];

const icons: Readonly<Record<AreaWithPages, IconName>> = {
  home: 'house',
  alerts: 'bell',
  reports: 'clipboard-list',
  research: 'search',
  answers: 'message-square-quote',
  visits: 'chart-line',
  health: 'activity',
  content: 'pen-line',
  automation: 'workflow',
  mentions: 'book-open',
  submissions: 'files',
  press: 'megaphone',
  connections: 'plug',
  toolbox: 'wrench',
  'project-settings': 'settings',
};

export function iconOf(area: AreaId): IconName {
  return (icons as Readonly<Partial<Record<AreaId, IconName>>>)[area] ?? 'layers';
}

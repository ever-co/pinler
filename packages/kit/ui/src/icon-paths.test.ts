// SPDX-License-Identifier: Apache-2.0
import { expect, test } from 'vitest';
import { iconPaths } from './icon-paths.ts';

// The 33 drawings of the old app, `settings` for the Settings link of the new frame, `chart-line` for the search
// figures of the site, `wrench` for the toolbox, `sun`, `moon` and `monitor` for the light, dark and system themes, and
// `check` and `layout-grid` for the App Launcher, `palette` for Preferences,
// `house` and `activity` for Home and Site health in the menu, and `workflow` for Automation beside them,
// `chevrons-up-down` for the menu at the foot, `menu` for the button of the menu on a narrow screen, and `keyboard` for
// the list of keys.
// A new drawing is a decision: it changes this list in the same commit.
const drawings = [
  'activity',
  'arrow-down-to-line',
  'arrow-right',
  'arrow-up-right',
  'bell',
  'book-open',
  'bookmark',
  'bookmark-check',
  'cable',
  'calendar-clock',
  'chart-line',
  'check',
  'chevron-right',
  'chevrons-up-down',
  'circle-plus',
  'clipboard-list',
  'clock',
  'columns',
  'copy',
  'files',
  'house',
  'key-round',
  'keyboard',
  'layers',
  'layout-dashboard',
  'layout-grid',
  'loader-circle',
  'log-out',
  'maximize',
  'megaphone',
  'menu',
  'message-square',
  'message-square-quote',
  'monitor',
  'moon',
  'palette',
  'panel-left',
  'panel-right',
  'pen-line',
  'plug',
  'search',
  'send',
  'settings',
  'sun',
  'users',
  'workflow',
  'wrench',
  'x',
];

test('the kit draws the icons of the list and no other', () => {
  expect(Object.keys(iconPaths).sort()).toEqual(drawings);
});

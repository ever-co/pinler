// SPDX-License-Identifier: Apache-2.0
import { cleanup, render } from '@solidjs/testing-library';
import { createSignal } from 'solid-js';
import { afterEach, expect, test } from 'vitest';
import { Icon, type IconName } from './icon.tsx';
import { iconPaths } from './icon-paths.ts';

afterEach(cleanup);

test('draws every icon inside its frame and hides it from screen readers', () => {
  const names = Object.keys(iconPaths) as IconName[];
  expect(names).not.toHaveLength(0);
  for (const name of names) {
    const { container, unmount } = render(() => <Icon name={name} />);
    const drawing = container.querySelector('svg');
    const path = container.querySelector('path');
    if (!drawing || !path) throw new Error(`${name} drew nothing`);
    expect(drawing.getAttribute('aria-hidden')).toBe('true');
    const box = path.getBBox();
    expect(box.x, name).toBeGreaterThanOrEqual(0);
    expect(box.y, name).toBeGreaterThanOrEqual(0);
    expect(box.x + box.width, name).toBeLessThanOrEqual(24);
    expect(box.y + box.height, name).toBeLessThanOrEqual(24);
    expect(box.width * box.height, name).toBeGreaterThan(0);
    unmount();
  }
});

test('changes the drawing when its name changes', async () => {
  const [name, setName] = createSignal<IconName>('bell');
  const { container } = render(() => <Icon name={name()} />);
  setName('search');
  await expect.poll(() => container.querySelector('path')?.getAttribute('d')).toBe(iconPaths.search);
});
